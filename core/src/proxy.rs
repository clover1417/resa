mod exchange;
mod local;
#[cfg(target_os = "linux")]
mod owner;
mod rewrite;
mod tunnel;

use crate::{app::App, platform};
use anyhow::Result;
use http_body_util::{BodyExt, Full, combinators::UnsyncBoxBody};
use hyper::{
    HeaderMap, Request, Response,
    body::{Bytes, Incoming},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use std::{
    collections::HashMap,
    convert::Infallible,
    future::Future,
    io,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpListener, TcpStream},
};
use tokio_rustls::rustls::ServerConfig;
use tokio_util::sync::CancellationToken;

type Body = UnsyncBoxBody<Bytes, Box<dyn std::error::Error + Send + Sync>>;
type Reply = Response<Body>;

fn body(bytes: impl Into<Bytes>) -> Body {
    Full::new(bytes.into())
        .map_err(|never| match never {})
        .boxed_unsync()
}

fn reply(code: u16, text: impl Into<Bytes>) -> Reply {
    Response::builder()
        .status(code)
        .header("cache-control", "no-store")
        .body(body(text))
        .unwrap()
}

fn header<'a>(h: &'a HeaderMap, k: &str) -> &'a str {
    h.get(k).and_then(|s| s.to_str().ok()).unwrap_or("")
}

fn random_hex() -> io::Result<String> {
    let mut bytes = [0; 16];
    tokio_rustls::rustls::crypto::aws_lc_rs::default_provider()
        .secure_random
        .fill(&mut bytes)
        .map_err(|_| io::Error::other("randomness unavailable"))?;
    Ok(format!("{:032x}", u128::from_le_bytes(bytes)))
}

#[derive(Clone)]
struct Session {
    app: Arc<App>,
    ca: Arc<platform::Authority>,
    certs: Arc<Certificates>,
    port: u16,
    pac: u16,
    stop: CancellationToken,
}

#[derive(Default)]
struct Certificates(Mutex<HashMap<String, (Instant, Arc<ServerConfig>)>>);

impl Certificates {
    fn get(&self, host: &str, ca: &platform::Authority) -> Result<Arc<ServerConfig>> {
        if let Some((made, conf)) = self.0.lock().unwrap().get(host)
            && made.elapsed()
                < Duration::from_secs(if cfg!(target_os = "linux") {
                    86400
                } else {
                    300
                })
        {
            return Ok(conf.clone());
        }
        let conf = platform::tls(host, ca)?;
        let mut cache = self.0.lock().unwrap();
        if cache.len() >= 2048 {
            cache.clear()
        }
        cache.insert(host.into(), (Instant::now(), conf.clone()));
        Ok(conf)
    }
}

pub fn serve(
    app: Arc<App>,
    proxy: TcpListener,
    pac: TcpListener,
    ca: Arc<platform::Authority>,
    stop: CancellationToken,
) {
    let session = Session {
        app,
        ca,
        certs: Arc::default(),
        port: proxy.local_addr().unwrap().port(),
        pac: pac.local_addr().unwrap().port(),
        stop: stop.clone(),
    };
    let s = session.clone();
    accept(pac, stop.clone(), move |stream, _| {
        let s = s.clone();
        async move {
            let _ = http(stream, move |req| {
                let s = s.clone();
                async move { local::handle(&s, &req) }
            })
            .await;
        }
    });
    accept(proxy, stop, move |stream, client| {
        let s = session.clone();
        async move {
            #[cfg(target_os = "linux")]
            let process = owner::of(client, s.port).await;
            #[cfg(not(target_os = "linux"))]
            let process = platform::owner(client.port(), s.port).await;
            let _ = http(stream, move |req| {
                tunnel::handle(s.clone(), req, process.clone())
            })
            .await;
        }
    });
}

fn accept<F, Fut>(listener: TcpListener, stop: CancellationToken, serve: F)
where
    F: Fn(TcpStream, SocketAddr) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    tokio::spawn(async move {
        loop {
            let accepted = tokio::select! {
                _ = stop.cancelled() => break,
                c = listener.accept() => c,
            };
            let Ok((stream, remote)) = accepted else {
                // EMFILE and ECONNABORTED pass. Leaving the loop would close the port for good.
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            let _ = stream.set_nodelay(true);
            tokio::spawn(until(stop.clone(), serve(stream, remote)));
        }
    });
}

async fn until(stop: CancellationToken, work: impl Future) {
    tokio::select! {
        _ = stop.cancelled() => {},
        _ = work => {},
    }
}

/// Serves HTTP/1 on `io`. A handler that fails answers with a 502.
async fn http<I, F, Fut>(io: I, handler: F) -> hyper::Result<()>
where
    I: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    F: Fn(Request<Incoming>) -> Fut,
    Fut: Future<Output = Result<Reply>> + Send + 'static,
{
    let service = service_fn(move |req| {
        let work = handler(req);
        async move {
            Ok::<_, Infallible>(
                work.await
                    .unwrap_or_else(|_| reply(502, "Resa could not connect to this server.")),
            )
        }
    });
    http1::Builder::new()
        .serve_connection(TokioIo::new(io), service)
        .with_upgrades()
        .await
}
