//! `CONNECT`: decides whether a tunnel carries TLS that Resa can read, and relays
//! it untouched otherwise.

use super::{Reply, Session, exchange, http, reply, until};
use anyhow::{Context, Result};
use hyper::{Method, Request, body::Incoming};
use hyper_util::rt::TokioIo;
use serde_json::Value as V;
use std::{io, net::IpAddr, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};
use tokio_rustls::rustls::{AlertDescription, Error as TlsError};

const TLS_HANDSHAKE: u8 = 0x16;

pub async fn handle(s: Session, mut req: Request<Incoming>, process: V) -> Result<Reply> {
    if req.method() != Method::CONNECT {
        return exchange::run(s, req, process, None).await;
    }
    let authority = req.uri().authority().context("missing authority")?;
    let tunnel = Tunnel {
        host: authority
            .host()
            .trim_matches(['[', ']'])
            .to_ascii_lowercase(),
        port: authority.port_u16().unwrap_or(443),
        origin: format!("https://{authority}"),
        process,
        session: s.clone(),
    };
    let upgrade = hyper::upgrade::on(&mut req);
    tokio::spawn(until(s.stop, async move {
        tunnel.run(TokioIo::new(upgrade.await?)).await
    }));
    Ok(reply(200, ""))
}

struct Tunnel {
    session: Session,
    process: V,
    host: String,
    port: u16,
    origin: String,
}

impl Tunnel {
    fn interceptable(&self) -> bool {
        let st = self.session.app.state();
        st.filters(&self.process)
            && self.host.parse::<IpAddr>().is_err()
            && !st.tunneled(&self.process, &self.host)
    }

    async fn run<I>(self, mut io: I) -> Result<()>
    where
        I: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let mut first = Vec::new();
        if self.interceptable() {
            let mut byte = [0];
            // A client that stays silent is waiting for the server to speak, so it isn't TLS.
            if let Ok(read) = timeout(Duration::from_secs(3), io.read(&mut byte)).await {
                if read? == 0 {
                    return Ok(());
                }
                first.push(byte[0]);
            }
        }
        if first.first() == Some(&TLS_HANDSHAKE) {
            self.intercept(first, io).await
        } else {
            self.relay(first, io).await
        }
    }

    async fn relay<I>(&self, first: Vec<u8>, mut io: I) -> Result<()>
    where
        I: AsyncRead + AsyncWrite + Unpin,
    {
        let address = (self.host.as_str(), self.port);
        let mut upstream = timeout(Duration::from_secs(10), TcpStream::connect(address)).await??;
        upstream.write_all(&first).await?;
        tokio::io::copy_bidirectional(&mut io, &mut upstream).await?;
        Ok(())
    }

    async fn intercept<I>(self, first: Vec<u8>, io: I) -> Result<()>
    where
        I: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let (read, write) = tokio::io::split(io);
        let io = tokio::io::join(AsyncReadExt::chain(io::Cursor::new(first), read), write);
        let s = self.session;
        let acceptor = tokio_rustls::TlsAcceptor::from(s.certs.get(&self.host, &s.ca)?);
        let tls = match timeout(Duration::from_secs(12), acceptor.accept(io)).await? {
            Ok(tls) => tls,
            Err(e) => {
                if client_rejected_certificate(&e) {
                    s.app.state().tunnel_from_now_on(&self.process, &self.host);
                }
                return Err(e.into());
            }
        };
        let (process, origin) = (self.process, self.origin);
        http(tls, move |req| {
            exchange::run(s.clone(), req, process.clone(), Some(origin.clone()))
        })
        .await?;
        Ok(())
    }
}

fn client_rejected_certificate(e: &io::Error) -> bool {
    matches!(
        e.get_ref().and_then(|e| e.downcast_ref::<TlsError>()),
        Some(TlsError::AlertReceived(
            AlertDescription::UnknownCA
                | AlertDescription::BadCertificate
                | AlertDescription::CertificateUnknown
                | AlertDescription::UnsupportedCertificate
        ))
    )
}
