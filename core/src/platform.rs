use resa_core::config as cfg;
#[cfg(not(target_os = "linux"))]
use resa_core::system;
use serde_json::{Value as V, json};
use std::sync::LazyLock;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(not(target_os = "linux"))]
mod native;
#[cfg(not(target_os = "linux"))]
pub use native::*;

fn exclusions(conf: &V) -> impl Iterator<Item = &str> {
    static COMMON: LazyLock<Vec<&str>> = LazyLock::new(|| {
        include_str!("../../internal/sysproxy/exclusions/common.txt")
            .lines()
            .chain(resa_core::system::EXTRA.lines())
            .map(|l| l.split('#').next().unwrap().trim())
            .filter(|l| !l.is_empty())
            .collect()
    });
    COMMON.iter().copied().chain(
        cfg::strings(&conf["proxy"]["ignoredHosts"])
            .map(|s| s.trim().trim_start_matches("*.").trim_matches('.'))
            .filter(|s| !s.is_empty()),
    )
}

pub fn excluded(conf: &V, host: &str) -> bool {
    let host = host.trim_end_matches('.');
    exclusions(conf).any(|domain| {
        host.len().checked_sub(domain.len()).is_some_and(|i| {
            (i == 0 || host.as_bytes()[i - 1] == b'.')
                && host.as_bytes()[i..].eq_ignore_ascii_case(domain.as_bytes())
        })
    })
}

pub fn pac(port: u16, conf: &V) -> String {
    let hosts: Vec<_> = exclusions(conf).map(str::to_ascii_lowercase).collect();
    format!(
        "function FindProxyForURL(url, host) {{
    host = host.toLowerCase().replace(/\\.+$/, '');
    var skip = {};
    for (var i = 0; i < skip.length; i++) {{
        if (host == skip[i] || dnsDomainIs(host, '.' + skip[i])) return 'DIRECT';
    }}
    return 'PROXY 127.0.0.1:{port}; DIRECT';
}}",
        json!(hosts)
    )
}
