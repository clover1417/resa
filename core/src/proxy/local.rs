//! Responses Resa writes itself: the PAC script, the block page and the stylesheet
//! with generic element hiding rules.

use super::{Reply, Session, body, header, random_hex, reply};
use crate::platform;
use anyhow::{Result, ensure};
use hyper::{Method, Request, Response, body::Incoming};
use resa_core::engine::Engine;
use url::Url;

/// Answered on every filtered origin, so a page's CSP sees a same-origin stylesheet.
pub const STYLESHEET: &str = "/.well-known/resa/hide.css";

pub fn handle(s: &Session, req: &Request<Incoming>) -> Result<Reply> {
    ensure!(
        header(req.headers(), "host") == format!("127.0.0.1:{}", s.pac),
        "invalid host"
    );
    let url = Url::parse(&format!("http://127.0.0.1:{}{}", s.pac, req.uri()))?;
    match url.path() {
        "/proxy.pac" => pac(s),
        "/allow-rule" => allow_rule(s, req, &url),
        _ => Ok(reply(404, "Not found")),
    }
}

fn pac(s: &Session) -> Result<Reply> {
    let script = platform::pac(s.port, &s.app.state().conf);
    Ok(Response::builder()
        .header("content-type", "application/x-ns-proxy-autoconfig")
        .header("cache-control", "no-store")
        .body(body(script))?)
}

fn allow_rule(s: &Session, req: &Request<Incoming>, url: &Url) -> Result<Reply> {
    if req.method() != Method::GET
        || !matches!(header(req.headers(), "sec-fetch-mode"), "" | "navigate")
    {
        return Ok(reply(403, "Use the link on the blocked page"));
    }
    let token = url.query_pairs().find(|(key, _)| key == "token");
    let mut st = s.app.state();
    let Some((rule, to)) = token.and_then(|(_, token)| st.pending.remove(token.as_ref())) else {
        return Ok(reply(403, "No matching blocked page"));
    };
    st.exceptions.insert(rule);
    Ok(Response::builder()
        .status(303)
        .header("location", to)
        .body(body(""))?)
}

pub fn block_page(s: &Session, rule: &str, url: &Url) -> Result<Reply> {
    let token = random_hex()?;
    {
        let mut st = s.app.state();
        if st.pending.len() >= 256 {
            st.pending.clear()
        }
        st.pending
            .insert(token.clone(), (rule.into(), url.to_string()));
    }
    Ok(Response::builder()
        .header("content-type", "text/html; charset=utf-8")
        .header("referrer-policy", "no-referrer")
        .header("cache-control", "no-store")
        .body(body(block_html(rule, s.pac, &token)))?)
}

fn block_html(rule: &str, port: u16, token: &str) -> String {
    let rule = rule.replace('&', "&amp;").replace('<', "&lt;");
    let style = "body{background:#131528;color:#fff3df;font:18px monospace;margin:16vh 12vw}\
                 a{color:#79e5ca}";
    format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width, initial-scale=1\">\
         <title>Blocked by Resa</title><style>{style}code{{overflow-wrap:anywhere}}</style>\
         <h1>Blocked by Resa</h1><p><code>{rule}</code></p>\
         <p>Allow turns off this rule everywhere until you restart protection.</p>\
         <a href=\"http://127.0.0.1:{port}/allow-rule?token={token}\">Allow</a>"
    )
}

pub fn stylesheet(engine: &Engine, host: &str) -> Result<Reply> {
    Ok(Response::builder()
        .header("content-type", "text/css; charset=utf-8")
        .header("cache-control", "private, max-age=3600")
        .header("x-content-type-options", "nosniff")
        .body(body(engine.generic_css(host)))?)
}

#[cfg(test)]
mod tests {
    #[test]
    fn block_page_escapes_the_rule() {
        let html = super::block_html("||a.test/<script>&", 1234, "t");
        assert!(html.contains("||a.test/&lt;script>&amp;"));
        assert!(html.contains("http://127.0.0.1:1234/allow-rule?token=t"));
    }
}
