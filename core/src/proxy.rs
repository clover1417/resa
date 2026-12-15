use crate::{app::App, platform};
use anyhow::{Context, Result, ensure};
use futures_util::TryStreamExt;
use http_body_util::{BodyExt, Full, StreamBody, combinators::UnsyncBoxBody};
use hyper::{
    HeaderMap, Request, Response,
    body::{Bytes, Frame, Incoming},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use resa_core::{config, engine};
use serde_json::{Value as V, json};
use std::{convert::Infallible, fs, io::Read, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    time::timeout,
};
use tokio_util::sync::CancellationToken;
use url::Url;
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
#[derive(Clone)]
struct Session {
    app: Arc<App>,
    ca: Arc<platform::Authority>,
    port: u16,
    pac: u16,
    stop: CancellationToken,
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
        port: proxy.local_addr().unwrap().port(),
        pac: pac.local_addr().unwrap().port(),
        stop: stop.clone(),
    };
    for (listener, control) in [(proxy, false), (pac, true)] {
        let s = session.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, remote)) =
                    (tokio::select! {_=s.stop.cancelled()=>break,c=listener.accept()=>c})
                else {
                    break;
                };
                let state = s.clone();
                tokio::spawn(async move {
                    let _ = stream.set_nodelay(true);
                    let process = if control {
                        V::Null
                    } else {
                        tokio::task::spawn_blocking(move || owner(remote))
                            .await
                            .unwrap_or_default()
                    };
                    let stop = state.stop.clone();
                    let service = service_fn(move |req| {
                        let state = state.clone();
                        let process = process.clone();
                        async move {
                            let response = if control {
                                local(&state, req)
                            } else {
                                handle(state, req, process).await
                            };
                            Ok::<_, Infallible>(response.unwrap_or_else(|_| {
                                reply(502, "Resa could not connect to this server.")
                            }))
                        }
                    });
                    let conn = http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service)
                        .with_upgrades();
                    tokio::select! {_=stop.cancelled()=>{},_=conn=>{}}
                });
            }
        });
    }
}
fn local(s: &Session, req: Request<Incoming>) -> Result<Reply> {
    ensure!(
        req.headers()
            .get("host")
            .is_some_and(|h| h == format!("127.0.0.1:{}", s.pac).as_str()),
        "invalid host"
    );
    let url = Url::parse(&format!("http://127.0.0.1:{}{}", s.pac, req.uri()))?;
    let mut st = s.app.state();
    match url.path() {
        "/proxy.pac" => Ok(Response::builder()
            .header("content-type", "application/x-ns-proxy-autoconfig")
            .header("cache-control", "no-store")
            .body(body(platform::pac(s.port, &st.conf)))?),
        "/allow-rule" => {
            let q = url
                .query_pairs()
                .collect::<std::collections::HashMap<_, _>>();
            let token = q.get("token").map(|v| v.as_ref()).unwrap_or_default();
            if req.method() != "GET"
                || !matches!(header(req.headers(), "sec-fetch-mode"), "" | "navigate")
            {
                return Ok(reply(403, "Use the link on the blocked page"));
            }
            let Some((rule, to)) = st.pending.remove(token) else {
                return Ok(reply(403, "No matching blocked page"));
            };
            st.exceptions.insert(rule);
            Ok(Response::builder()
                .status(303)
                .header("location", to)
                .body(body(""))?)
        }
        _ => Ok(reply(404, "Not found")),
    }
}
fn owner(addr: SocketAddr) -> V {
    let find = || -> Option<V> {
        let code = format!("0100007F:{:04X}", addr.port());
        let inode = fs::read_to_string("/proc/net/tcp")
            .ok()?
            .lines()
            .find_map(|line| {
                let mut cols = line.split_whitespace();
                if cols.nth(1)? != code {
                    return None;
                }
                cols.nth(7).map(String::from)
            })?;
        let sock = format!("socket:[{inode}]");
        for p in fs::read_dir("/proc").ok()?.flatten() {
            let Ok(pid) = p.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let Ok(files) = fs::read_dir(p.path().join("fd")) else {
                continue;
            };
            if files
                .flatten()
                .any(|f| fs::read_link(f.path()).is_ok_and(|v| v.as_os_str() == sock.as_str()))
            {
                let path = fs::read_link(p.path().join("exe")).ok()?;
                return Some(
                    json!({"id":pid,"name":path.file_name()?.to_string_lossy(),"diskPath":path}),
                );
            }
        }
        None
    };
    find().unwrap_or_else(|| json!({"id":0,"name":"","diskPath":""}))
}
fn included(s: &Session, process: &V) -> bool {
    let st = s.app.state();
    let r = &st.conf["proxy"]["routing"];
    let listed = config::strings(&r["appPaths"]).any(|v| process["diskPath"] == v);
    (r["mode"] == "allowlist") == listed
}
async fn handle(s: Session, mut req: Request<Incoming>, process: V) -> Result<Reply> {
    if req.method() != "CONNECT" {
        return dispatch(s, req, process, None).await;
    }
    let authority = req.uri().authority().context("missing authority")?.clone();
    let host = authority
        .host()
        .trim_matches(['[', ']'])
        .to_ascii_lowercase();
    let port = authority.port_u16().unwrap_or(443);
    let skip = !included(&s, &process)
        || config::strings(&s.app.state().conf["proxy"]["ignoredHosts"])
            .any(|d| host == d || host.ends_with(&format!(".{d}")));
    let upgrade = hyper::upgrade::on(&mut req);
    let stop = s.stop.clone();
    let tunnel = async move {
        let mut io = TokioIo::new(upgrade.await?);
        if skip {
            let mut upstream = timeout(
                Duration::from_secs(10),
                TcpStream::connect((host.as_str(), port)),
            )
            .await??;
            tokio::io::copy_bidirectional(&mut io, &mut upstream).await?;
        } else {
            let acceptor = tokio_rustls::TlsAcceptor::from(platform::tls(&host, &s.ca)?);
            let tls = timeout(Duration::from_secs(12), acceptor.accept(io)).await??;
            let origin = format!("https://{authority}");
            let svc =
                service_fn(move |req| {
                    let work = dispatch(s.clone(), req, process.clone(), Some(origin.clone()));
                    async move {
                        Ok::<_, Infallible>(work.await.unwrap_or_else(|_| {
                            reply(502, "Resa could not connect to this server.")
                        }))
                    }
                });
            http1::Builder::new()
                .serve_connection(TokioIo::new(tls), svc)
                .with_upgrades()
                .await?;
        }
        Ok::<(), anyhow::Error>(())
    };
    tokio::spawn(async move {
        tokio::select! {_=stop.cancelled()=>{},_=tunnel=>{}}
    });
    Ok(reply(200, ""))
}
fn header<'a>(h: &'a HeaderMap, k: &str) -> &'a str {
    h.get(k).and_then(|s| s.to_str().ok()).unwrap_or("")
}
fn clean(h: &mut HeaderMap) {
    let extra = header(h, "connection").to_owned();
    for key in extra.split(',') {
        h.remove(key.trim());
    }
    for key in [
        "connection",
        "proxy-connection",
        "proxy-authorization",
        "proxy-authenticate",
        "keep-alive",
        "transfer-encoding",
        "upgrade",
        "te",
        "trailer",
    ] {
        h.remove(key);
    }
}
async fn dispatch(
    s: Session,
    req: Request<Incoming>,
    process: V,
    tls: Option<String>,
) -> Result<Reply> {
    let mut req = req;
    let websocket = header(req.headers(), "upgrade").eq_ignore_ascii_case("websocket")
        && header(req.headers(), "connection")
            .split(',')
            .any(|k| k.trim().eq_ignore_ascii_case("upgrade"));
    let upgrade = websocket.then(|| hyper::upgrade::on(&mut req));
    let (mut parts, incoming) = req.into_parts();
    let url = if let Some(origin) = tls {
        Url::parse(&format!(
            "{origin}{}",
            parts.uri.path_and_query().map_or("/", |p| p.as_str())
        ))?
    } else {
        let url = Url::parse(&parts.uri.to_string())?;
        ensure!(matches!(url.scheme(), "http" | "https"), "invalid scheme");
        url
    };
    let host = url.host_str().context("missing hostname")?;
    ensure!(
        !(matches!(host, "localhost" | "127.0.0.1") && url.port() == Some(s.port)),
        "proxy loop"
    );
    let filter = included(&s, &process);
    let (client, engine) = {
        let st = s.app.state();
        (st.client.clone(), st.engine.clone().context("no engine")?)
    };
    let referer = header(&parts.headers, "referer").to_string();
    let source = Url::parse(&referer).ok();
    let dest = header(&parts.headers, "sec-fetch-dest");
    let kind = engine::destination(if websocket { "websocket" } else { dest });
    let method = parts.method.as_str().to_owned();
    let mut q = engine::Request {
        url: url.as_str(),
        method: &method,
        source: source.as_ref().and_then(|v| v.host_str()).unwrap_or(host),
        kind,
        activated: header(&parts.headers, "sec-fetch-user") == "?1",
        third: match header(&parts.headers, "sec-fetch-site") {
            "same-origin" | "same-site" => Some(false),
            "cross-site" => Some(true),
            _ => None,
        },
        response: None,
    };
    let mut decision = if filter {
        engine.decide(&q)
    } else {
        Default::default()
    };
    if decision.blocked
        && decision.ids.iter().any(|id| {
            s.app
                .state()
                .exceptions
                .contains(engine.raw(*id).split('$').next().unwrap())
        })
    {
        decision = Default::default()
    }
    let event = |kind: &str, d: &engine::Decision| json!({"kind":kind,"method":method,"url":url.as_str(),"to":d.redirect,"referer":referer,"rules":engine.describe(&d.ids),"process":process});
    if decision.blocked {
        s.app.record(event("block", &decision));
        if kind == 1 && (q.activated || header(&parts.headers, "sec-fetch-mode") == "navigate") {
            let rule = engine.raw(decision.ids[0]).split('$').next().unwrap();
            let mut random = [0; 16];
            fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
            let token = format!("{:032x}", u128::from_le_bytes(random));
            {
                let mut st = s.app.state();
                if st.pending.len() >= 256 {
                    st.pending.clear()
                }
                st.pending
                    .insert(token.clone(), (rule.into(), url.to_string()));
            }
            let query = format!("token={token}");
            let html = format!(
                "<!doctype html><meta charset=utf-8><title>Blocked by Resa</title><style>body{{background:#131528;color:#fff3df;font:18px monospace;margin:16vh 12vw}}a{{color:#79e5ca}}</style><h1>Blocked by Resa</h1><p>{}</p><a href=\"http://127.0.0.1:{}/allow-rule?{}\">Allow</a>",
                rule.replace('&', "&amp;").replace('<', "&lt;"),
                s.pac,
                query
            );
            return Ok(Response::builder()
                .header("content-type", "text/html; charset=utf-8")
                .header("referrer-policy", "no-referrer")
                .header("cache-control", "no-store")
                .body(body(html))?);
        }
        return Ok(reply(403, "Blocked by Resa"));
    }
    if !decision.redirect.is_empty() {
        s.app.record(event("redirect", &decision));
        return Ok(Response::builder()
            .status(307)
            .header("location", &decision.redirect)
            .body(body(""))?);
    }
    let mut modified = false;
    for a in &decision.actions {
        if let Some(name) = a.strip_prefix("removeheader=request:") {
            modified |= parts.headers.remove(name).is_some()
        }
    }
    clean(&mut parts.headers);
    parts.headers.remove("host");
    if websocket {
        parts.headers.insert("connection", "Upgrade".parse()?);
        parts.headers.insert("upgrade", "websocket".parse()?);
    }
    let css = if filter && matches!(kind, 1 | 2) {
        engine.css(host)
    } else {
        String::new()
    };
    if !css.is_empty() {
        parts.headers.insert("accept-encoding", "identity".parse()?);
    }
    let mut upstream = client
        .request(parts.method.clone(), url.clone())
        .headers(parts.headers);
    if !hyper::body::Body::is_end_stream(&incoming) {
        upstream = upstream.body(reqwest::Body::wrap_stream(incoming.into_data_stream()))
    }
    let upstream = match client.send(upstream.build()?, websocket).await {
        Ok(r) => r,
        Err(e) => {
            if filter {
                s.app.record(event("allow", &decision))
            }
            return Err(e.into());
        }
    };
    let mut headers = upstream.headers().clone();
    clean(&mut headers);
    headers.remove("alt-svc");
    if filter {
        q.response = Some(upstream.headers());
        let res = engine.decide(&q);
        for action in &res.actions {
            if let Some(name) = action.strip_prefix("removeheader=")
                && !name.starts_with("request:")
            {
                modified |= headers.remove(name).is_some()
            }
        }
        if modified {
            decision.ids.extend(res.ids)
        }
        s.app
            .record(event(if modified { "modify" } else { "allow" }, &decision));
    }
    let mut response = Response::builder().status(upstream.status());
    if let Some(upgrade) = upgrade
        && upstream.status() == 101
        && header(upstream.headers(), "upgrade").eq_ignore_ascii_case("websocket")
    {
        headers.insert("connection", "Upgrade".parse()?);
        headers.insert("upgrade", "websocket".parse()?);
        *response.headers_mut().unwrap() = headers;
        tokio::spawn(async move {
            let (Ok(down), Ok(mut up)) = tokio::join!(upgrade, upstream.upgrade()) else {
                return;
            };
            let mut down = TokioIo::new(down);
            tokio::select! {_=s.stop.cancelled()=>{},_=tokio::io::copy_bidirectional(&mut down,&mut up)=>{}}
        });
        return Ok(response.body(body(""))?);
    }
    let styled = !css.is_empty()
        && header(&headers, "content-type").starts_with("text/html")
        && !headers.contains_key("content-encoding")
        && upstream
            .content_length()
            .is_some_and(|n| n < 4 * 1024 * 1024);
    let content = if styled {
        let mut data = upstream.bytes().await?.to_vec();
        if let Some(pos) = data
            .windows(7)
            .position(|w| w.eq_ignore_ascii_case(b"</head>"))
        {
            data.splice(pos..pos, format!("<style>{css}</style>").bytes());
            headers.remove("content-length");
            headers.remove("etag");
        }
        body(data)
    } else {
        BodyExt::map_err(
            StreamBody::new(upstream.bytes_stream().map_ok(Frame::data)),
            |e| e.into(),
        )
        .boxed_unsync()
    };
    *response.headers_mut().unwrap() = headers;
    Ok(response.body(content)?)
}
