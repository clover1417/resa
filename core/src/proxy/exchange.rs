//! One request through the filter: decide, forward, and edit the response.

use super::{Body, Reply, Session, body, header, local, reply, rewrite, until};
use crate::{app::App, platform};
use anyhow::{Context, Result, ensure};
use http_body_util::BodyExt;
use hyper::{
    HeaderMap, Method, Request, Response, Uri,
    body::Incoming,
    header::{CONNECTION, HeaderValue, UPGRADE},
    http::request::Parts,
    upgrade::OnUpgrade,
};
use hyper_util::rt::TokioIo;
use resa_core::{
    engine::{self, Decision, Engine},
    page::Additions,
};
use serde_json::{Value as V, json};
use std::{collections::HashSet, error::Error};
use tokio_rustls::rustls::Error as TlsError;
use tokio_util::sync::CancellationToken;
use url::Url;

/// What the rules need to know about a request.
struct Facts {
    method: String,
    referer: String,
    source: String,
    kind: u16,
    activated: bool,
    navigating: bool,
    third: Option<bool>,
}

impl Facts {
    fn read(parts: &Parts, url: &Url, websocket: bool) -> Self {
        let h = &parts.headers;
        let referer = header(h, "referer").to_owned();
        let referring = Url::parse(&referer).ok();
        let source = referring.as_ref().and_then(Url::host_str);
        let mode = header(h, "sec-fetch-mode");
        let dest = header(h, "sec-fetch-dest");
        // Chrome omits Fetch Metadata on plain HTTP. A navigation asks for
        // an HTTPS upgrade as well as HTML, unlike an ordinary HTML fetch.
        let navigation = mode == "navigate"
            || (mode.is_empty()
                && dest.is_empty()
                && header(h, "upgrade-insecure-requests") == "1"
                && renders_page(h, url.scheme()));
        let destination = if websocket {
            "websocket"
        } else if navigation && matches!(dest, "" | "empty") {
            "document"
        } else {
            dest
        };
        Self {
            method: parts.method.as_str().to_owned(),
            source: source.or(url.host_str()).unwrap_or_default().to_owned(),
            kind: engine::destination(destination),
            activated: header(h, "sec-fetch-user") == "?1",
            navigating: navigation,
            third: third_party(header(h, "sec-fetch-site")),
            referer,
        }
    }

    fn query<'a>(&'a self, url: &'a Url, response: Option<&'a HeaderMap>) -> engine::Request<'a> {
        engine::Request {
            url: url.as_str(),
            method: &self.method,
            source: &self.source,
            kind: self.kind,
            activated: self.activated,
            third: self.third,
            response,
        }
    }
}

fn third_party(site: &str) -> Option<bool> {
    match site {
        "same-origin" | "same-site" => Some(false),
        "cross-site" => Some(true),
        _ => None,
    }
}

fn is_websocket(h: &HeaderMap) -> bool {
    header(h, "upgrade").eq_ignore_ascii_case("websocket")
        && header(h, "connection")
            .split(',')
            .any(|k| k.trim().eq_ignore_ascii_case("upgrade"))
}

fn page_load(h: &HeaderMap) -> bool {
    match header(h, "sec-fetch-mode") {
        "navigate" => true,
        "same-origin" => header(h, "sec-fetch-dest") == "empty",
        _ => false,
    }
}

fn renders_page(h: &HeaderMap, scheme: &str) -> bool {
    match header(h, "sec-fetch-dest") {
        "document" | "iframe" | "frame" => true,
        // A service worker passes page loads on with an empty destination.
        "empty" => page_load(h),
        // Browsers leave out Fetch Metadata on plain HTTP.
        "" => scheme == "http" && header(h, "accept").contains("text/html"),
        _ => false,
    }
}

fn request_url(uri: &Uri, origin: Option<&str>) -> Result<Url> {
    if let Some(origin) = origin {
        let path = uri.path_and_query().map_or("/", |p| p.as_str());
        return Ok(Url::parse(&format!("{origin}{path}"))?);
    }
    let url = Url::parse(&uri.to_string())?;
    ensure!(matches!(url.scheme(), "http" | "https"), "invalid scheme");
    Ok(url)
}

fn strip_hop_by_hop(h: &mut HeaderMap) {
    let listed = header(h, "connection").to_owned();
    for key in listed.split(',') {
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

fn mark_websocket(h: &mut HeaderMap) {
    h.insert(CONNECTION, HeaderValue::from_static("Upgrade"));
    h.insert(UPGRADE, HeaderValue::from_static("websocket"));
}

/// Applies `$removeheader` actions with the given prefix. Returns whether a header went.
fn remove_headers(h: &mut HeaderMap, actions: &[String], prefix: &str) -> bool {
    let names = actions.iter().filter_map(|a| a.strip_prefix(prefix));
    let mut removed = false;
    for name in names.filter(|name| !name.contains(':')) {
        removed |= h.remove(name).is_some();
    }
    removed
}

struct Log<'a> {
    app: &'a App,
    engine: &'a Engine,
    process: &'a V,
    facts: &'a Facts,
    url: &'a Url,
}

impl Log<'_> {
    fn blocked(&self, session: &Session, decision: &Decision) -> Result<Reply> {
        self.record("block", decision);
        if self.facts.kind == engine::destination("document")
            && (self.facts.activated || self.facts.navigating)
        {
            return local::block_page(session, self.engine.raw(decision.ids[0]), self.url);
        }
        Ok(reply(403, "Blocked by Resa"))
    }

    fn record(&self, kind: &str, decision: &Decision) {
        self.app.record(json!({
            "kind": kind,
            "method": self.facts.method,
            "url": self.url.as_str(),
            "to": decision.redirect,
            "referer": self.facts.referer,
            "rules": self.engine.describe(&decision.ids),
            "process": self.process,
        }));
    }
}

pub async fn run(
    s: Session,
    mut req: Request<Incoming>,
    process: V,
    origin: Option<String>,
) -> Result<Reply> {
    let upgrade = is_websocket(req.headers()).then(|| hyper::upgrade::on(&mut req));
    let (mut parts, incoming) = req.into_parts();
    let url = request_url(&parts.uri, origin.as_deref())?;
    let host = url.host_str().context("missing hostname")?;
    ensure!(
        !(matches!(host, "localhost" | "127.0.0.1") && url.port() == Some(s.port)),
        "proxy loop"
    );
    let (client, engine, filter, allowed) = {
        let st = s.app.state();
        let engine = st.engine.clone().context("no engine")?;
        let filter = st.filters(&process) && !platform::excluded(&st.conf, host);
        (st.client.clone(), engine, filter, st.exceptions.clone())
    };
    if filter && url.path() == local::STYLESHEET {
        return local::stylesheet(&engine, host);
    }
    let facts = Facts::read(&parts, &url, upgrade.is_some());
    let decision = if filter {
        engine.decide_except(&facts.query(&url, None), &allowed)
    } else {
        Decision::default()
    };
    let log = Log {
        app: &s.app,
        engine: &engine,
        process: &process,
        facts: &facts,
        url: &url,
    };
    if decision.blocked {
        return log.blocked(&s, &decision);
    }
    // Only a page load can follow a redirect we invent. Preflights and CORS
    // requests fail on it, so those go upstream with the cleaned URL.
    if !decision.redirect.is_empty() && (facts.navigating || page_load(&parts.headers)) {
        log.record("redirect", &decision);
        return redirect(&decision.redirect);
    }
    let target = match decision.redirect.as_str() {
        "" => url.clone(),
        cleaned => Url::parse(cleaned)?,
    };
    let stripped = remove_headers(
        &mut parts.headers,
        &decision.actions,
        "removeheader=request:",
    );
    let additions = if filter && renders_page(&parts.headers, url.scheme()) {
        engine.additions(url.as_str(), host)
    } else {
        Additions::default()
    };
    let may_prune = decision.actions.iter().any(|a| a.starts_with("jsonprune="));
    prepare(
        &mut parts.headers,
        upgrade.is_some(),
        !additions.is_empty() || may_prune,
    );
    let pending = Pending {
        modified: stripped || !decision.redirect.is_empty(),
        method: parts.method.clone(),
        log,
        decision,
        additions,
        allowed: filter.then_some(&allowed),
    };
    let mut request = client.request(parts.method, target).headers(parts.headers);
    if !hyper::body::Body::is_end_stream(&incoming) {
        request = request.body(reqwest::Body::wrap_stream(incoming.into_data_stream()))
    }
    match client.send(request.build()?, upgrade.is_some()).await {
        Ok(response) => pending.answer(response, upgrade, &s).await,
        Err(e) => {
            if filter {
                pending.log.record("allow", &pending.decision)
            }
            unreachable(&s, &url, &process, host, e)
        }
    }
}

fn prepare(h: &mut HeaderMap, websocket: bool, editable: bool) {
    strip_hop_by_hop(h);
    h.remove("host");
    if websocket {
        mark_websocket(h);
    }
    if editable {
        rewrite::request_editable(h);
    }
}

/// A request that went upstream, waiting for its response.
struct Pending<'a> {
    log: Log<'a>,
    decision: Decision,
    additions: Additions,
    method: Method,
    allowed: Option<&'a HashSet<String>>,
    modified: bool,
}

impl Pending<'_> {
    async fn answer(
        mut self,
        response: reqwest::Response,
        upgrade: Option<OnUpgrade>,
        session: &Session,
    ) -> Result<Reply> {
        let found = if let Some(allowed) = self.allowed {
            let query = self.log.facts.query(self.log.url, Some(response.headers()));
            self.log.engine.decide_except(&query, allowed)
        } else {
            Decision::default()
        };
        if found.blocked {
            return self.log.blocked(session, &found);
        }
        let status = response.status();
        let mut headers = response.headers().clone();
        strip_hop_by_hop(&mut headers);
        if self.allowed.is_some() {
            headers.remove("alt-svc");
        }
        self.modified |= remove_headers(&mut headers, &found.actions, "removeheader=");
        let content = match upgrade {
            Some(client) if switches_to_websocket(&response) => {
                mark_websocket(&mut headers);
                splice(session.stop.clone(), client, response);
                body("")
            }
            _ => self.body(response, &mut headers, &found.actions).await?,
        };
        if self.allowed.is_some() {
            if self.modified {
                self.decision.ids.extend(found.ids);
                self.decision.ids.sort_unstable();
                self.decision.ids.dedup();
            }
            let kind = if self.modified { "modify" } else { "allow" };
            self.log.record(kind, &self.decision);
        }
        let mut reply = Response::new(content);
        *reply.status_mut() = status;
        *reply.headers_mut() = headers;
        Ok(reply)
    }

    async fn body(
        &mut self,
        response: reqwest::Response,
        headers: &mut HeaderMap,
        actions: &[String],
    ) -> Result<Body> {
        let status = response.status();
        let editable = |media| rewrite::editable(media, &self.method, status, headers);
        if !self.additions.is_empty() && editable("text/html") {
            return rewrite::inject(response, headers, &self.additions).await;
        }
        let expressions: Vec<&str> = actions
            .iter()
            .filter_map(|a| a.strip_prefix("jsonprune="))
            .collect();
        if !expressions.is_empty() && editable("application/json") {
            let (pruned, changed) = rewrite::prune(response, headers, &expressions).await?;
            self.modified |= changed;
            return Ok(pruned);
        }
        Ok(rewrite::untouched(response))
    }
}

fn switches_to_websocket(response: &reqwest::Response) -> bool {
    response.status() == 101
        && header(response.headers(), "upgrade").eq_ignore_ascii_case("websocket")
}

fn splice(stop: CancellationToken, client: OnUpgrade, server: reqwest::Response) {
    tokio::spawn(until(stop, async move {
        let (Ok(client), Ok(mut server)) = tokio::join!(client, server.upgrade()) else {
            return;
        };
        let _ = tokio::io::copy_bidirectional(&mut TokioIo::new(client), &mut server).await;
    }));
}

fn redirect(to: &str) -> Result<Reply> {
    Ok(Response::builder()
        .status(307)
        .header("location", to)
        .body(body(""))?)
}

fn unreachable(
    s: &Session,
    url: &Url,
    process: &V,
    host: &str,
    e: reqwest::Error,
) -> Result<Reply> {
    if url.scheme() != "https" || !origin_certificate_invalid(&e) {
        return Err(e.into());
    }
    // Let the client see the certificate itself on its next connection.
    s.app.state().tunnel_from_now_on(process, host);
    let mut response = reply(
        502,
        "Resa could not verify this server. Reload to let the browser check it.",
    );
    response
        .headers_mut()
        .insert(CONNECTION, HeaderValue::from_static("close"));
    Ok(response)
}

fn origin_certificate_invalid(e: &(dyn Error + 'static)) -> bool {
    let mut current = Some(e);
    while let Some(e) = current {
        if matches!(
            e.downcast_ref::<TlsError>(),
            Some(TlsError::InvalidCertificate(_))
        ) {
            return true;
        }
        current = match e
            .downcast_ref::<std::io::Error>()
            .and_then(|io| io.get_ref())
        {
            Some(inner) => Some(inner),
            None => e.source(),
        };
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(k, v)| (k.parse().unwrap(), HeaderValue::from_static(v)))
            .collect()
    }

    #[test]
    fn which_requests_render_a_page() {
        let page = |pairs, scheme| renders_page(&headers(pairs), scheme);
        assert!(page(&[("sec-fetch-dest", "document")], "https"));
        assert!(page(&[("sec-fetch-dest", "iframe")], "https"));
        assert!(page(
            &[("sec-fetch-dest", "empty"), ("sec-fetch-mode", "navigate")],
            "https"
        ));
        assert!(!page(
            &[("sec-fetch-dest", "empty"), ("sec-fetch-mode", "cors")],
            "https"
        ));
        assert!(page(&[("accept", "text/html,*/*")], "http"));
        assert!(!page(&[("accept", "text/html,*/*")], "https"));
        assert!(!page(&[("sec-fetch-dest", "script")], "https"));
    }

    #[test]
    fn response_actions_leave_request_actions_alone() {
        let actions = [
            "removeheader=request:x-track".into(),
            "removeheader=x-ads".into(),
        ];
        let mut h = headers(&[("x-track", "1"), ("x-ads", "1")]);
        assert!(remove_headers(&mut h, &actions, "removeheader="));
        assert!(h.contains_key("x-track") && !h.contains_key("x-ads"));
        assert!(remove_headers(&mut h, &actions, "removeheader=request:"));
        assert!(h.is_empty());
    }

    #[test]
    fn websocket_needs_both_headers() {
        assert!(is_websocket(&headers(&[
            ("upgrade", "WebSocket"),
            ("connection", "keep-alive, Upgrade")
        ])));
        assert!(!is_websocket(&headers(&[("upgrade", "websocket")])));
    }
}
