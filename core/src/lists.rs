use anyhow::{Context, Result, ensure};
use futures_util::{StreamExt, stream};
use resa_core::{
    config as cfg,
    engine::{Builder, Engine},
};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use url::Url;

const MAX: usize = 96 * 1024 * 1024;
const FRESH_FOR: Duration = Duration::from_secs(86400);
const MAX_INCLUDE_DEPTH: usize = 20;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    /// Use any cached copy, however old. Only lists never downloaded touch the network.
    Cached,
    /// Download the copies older than a day, falling back to them on failure.
    Refresh,
}

pub struct Loaded {
    pub engine: Engine,
    pub stale: bool,
    pub failed: Vec<String>,
}

/// State of the `!#if` / `!#else` / `!#endif` blocks in one file.
#[derive(Default)]
struct Directives {
    applied: usize,
    skipped: usize,
}

impl Directives {
    fn skip(&mut self, line: &str) -> bool {
        if let Some(expression) = directive(line, "!#if") {
            if self.skipped > 0 || !condition(expression) {
                self.skipped += 1
            } else {
                self.applied += 1
            }
        } else if directive(line, "!#else").is_some() {
            if self.skipped == 1 {
                self.skipped = 0;
                self.applied += 1
            } else if self.skipped == 0 && self.applied > 0 {
                self.applied -= 1;
                self.skipped = 1
            }
        } else if directive(line, "!#endif").is_some() {
            if self.skipped > 0 {
                self.skipped -= 1
            } else {
                self.applied = self.applied.saturating_sub(1)
            }
        } else {
            return self.skipped > 0;
        }
        true
    }
}

fn directive<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.strip_prefix(name)
        .filter(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
}

fn condition(expression: &str) -> bool {
    let mut parser = Condition {
        rest: expression,
        depth: 0,
    };
    matches!(parser.or(), Some(true)) && parser.rest.trim().is_empty()
}

struct Condition<'a> {
    rest: &'a str,
    depth: usize,
}

impl Condition<'_> {
    fn eat(&mut self, token: &str) -> bool {
        let trimmed = self.rest.trim_start();
        match trimmed.strip_prefix(token) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn or(&mut self) -> Option<bool> {
        let mut value = self.and()?;
        while self.eat("||") {
            value |= self.and()?
        }
        Some(value)
    }

    fn and(&mut self) -> Option<bool> {
        let mut value = self.unary()?;
        while self.eat("&&") {
            value &= self.unary()?
        }
        Some(value)
    }

    fn unary(&mut self) -> Option<bool> {
        self.depth += 1;
        if self.depth > 32 {
            return None;
        }
        let value = if self.eat("!") {
            !self.unary()?
        } else if self.eat("(") {
            let value = self.or()?;
            if !self.eat(")") {
                return None;
            }
            value
        } else {
            let text = self.rest.trim_start();
            let end = text
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(text.len());
            if end == 0 {
                return None;
            }
            self.rest = &text[end..];
            // AdGuard syntax is what the parser understands. No platform is claimed.
            &text[..end] == "adguard"
        };
        self.depth -= 1;
        Some(value)
    }
}

fn cache_path(url: &str) -> PathBuf {
    cfg::cache().join(format!("{:x}.cache.txt", md5::compute(url.as_bytes())))
}

fn looks_like_html(data: &[u8]) -> bool {
    let data = data
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(data)
        .trim_ascii_start();
    [&b"<!doctype"[..], b"<html", b"<head"].iter().any(|tag| {
        data.get(..tag.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(tag))
    })
}

async fn download(client: &reqwest::Client, url: &str, path: &Path) -> Result<()> {
    let mut response = client.get(url).send().await?.error_for_status()?;
    ensure!(response.status().is_success(), "unexpected list response");
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            data.len() + chunk.len() <= MAX,
            "filter list exceeds size limit"
        );
        data.extend_from_slice(&chunk)
    }
    ensure!(
        !data.is_empty() && !looks_like_html(&data),
        "{url} did not return a filter list"
    );
    cfg::save(path, &data)
}

fn includes(base: &Url, text: &str) -> Vec<String> {
    let mut directives = Directives::default();
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        if directives.skip(line) {
            continue;
        }
        let Some(target) = line.strip_prefix("!#include") else {
            continue;
        };
        if let Ok(url) = base.join(target.trim())
            && url.scheme() == base.scheme()
            && url.host_str() == base.host_str()
            && url.port_or_known_default() == base.port_or_known_default()
        {
            found.push(url.into())
        }
    }
    found
}

#[test]
fn includes_cannot_downgrade_https_on_the_same_port() {
    let base = Url::parse("https://list.test/root").unwrap();
    let text = "!#include ok\n!#include http://list.test:443/unsafe";
    assert_eq!(includes(&base, text), ["https://list.test/ok"]);
}

struct Subscription {
    name: String,
    url: String,
    trusted: bool,
}

#[derive(Default)]
struct Source {
    files: Vec<PathBuf>,
    stale: bool,
    error: Option<anyhow::Error>,
}

async fn gather(client: reqwest::Client, root: String, mode: Mode) -> Source {
    let mut source = Source::default();
    let mut queue = vec![(root, 0)];
    let mut visited = HashSet::new();
    while let Some((url, depth)) = queue.pop() {
        if depth > MAX_INCLUDE_DEPTH || !visited.insert(url.clone()) {
            continue;
        }
        let path = cache_path(&url);
        let age = fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .map(|m| m.elapsed().unwrap_or_default());
        match age {
            None => {
                if let Err(e) = download(&client, &url, &path).await {
                    source.error = Some(e);
                    continue;
                }
            }
            Some(age) if age >= FRESH_FOR && mode == Mode::Refresh => {
                if let Err(e) = download(&client, &url, &path).await {
                    source.error = Some(e)
                }
            }
            Some(age) => source.stale |= age >= FRESH_FOR && mode == Mode::Cached,
        }
        match fs::read(&path).with_context(|| path.display().to_string()) {
            Ok(data) => {
                if let Ok(base) = Url::parse(&url) {
                    let children = includes(&base, &String::from_utf8_lossy(&data));
                    queue.extend(children.into_iter().map(|child| (child, depth + 1)))
                }
                source.files.push(path)
            }
            Err(e) => source.error = Some(e),
        }
    }
    source
}

pub async fn load(c: Value, mode: Mode) -> Result<Loaded> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt
                .previous()
                .last()
                .is_some_and(|u| u.scheme() == "https")
                && attempt.url().scheme() != "https"
            {
                return attempt.error("insecure filter list redirect");
            }
            reqwest::redirect::Policy::limited(10).redirect(attempt)
        }))
        .timeout(Duration::from_secs(30))
        .build()?;
    let items = c["filter"]["filterLists"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["enabled"] == true)
        .map(|l| Subscription {
            name: l["name"].as_str().unwrap_or("").to_owned(),
            url: l["url"].as_str().unwrap_or("").to_owned(),
            trusted: l["trusted"] == true
                && l["url"]
                    .as_str()
                    .is_some_and(|s| cfg::list_url(s).is_ok_and(|u| u.scheme() == "https")),
        })
        .collect::<Vec<_>>();
    let gathered = stream::iter(items)
        .map(|list| {
            let client = client.clone();
            async move {
                let source = gather(client, list.url.clone(), mode).await;
                (list, source)
            }
        })
        .buffered(6)
        .collect::<Vec<_>>()
        .await;
    let mut stale = false;
    let mut failed = Vec::new();
    for (list, source) in &gathered {
        stale |= source.stale;
        if let Some(e) = &source.error {
            eprintln!("filter list {}: {e:#}", list.name);
            failed.push(list.name.clone())
        }
    }
    let engine = tokio::task::spawn_blocking(move || -> Result<Engine> {
        let mut b = Builder::new();
        let id = b.source("My rules", true);
        for rule in cfg::strings(&c["filter"]["rules"]) {
            b.add(rule, id);
        }
        for (list, source) in gathered {
            let id = b.source(&list.name, list.trusted);
            for path in source.files {
                let data = fs::read(&path)?;
                ensure!(data.len() <= MAX, "oversize list");
                let mut directives = Directives::default();
                for line in String::from_utf8_lossy(&data).lines() {
                    if !directives.skip(line.trim()) {
                        b.add(line, id);
                    }
                }
            }
        }
        Ok(b.finish())
    })
    .await??;
    Ok(Loaded {
        engine,
        stale,
        failed,
    })
}
