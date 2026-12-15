use hyper::HeaderMap;
use regex::{Regex, RegexSet};
use resa_matcher::Index;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use url::form_urlencoded as form;

fn kind(k: &str) -> u16 {
    match k {
        "document" | "doc" => 1,
        "subdocument" => 2,
        "script" => 4,
        "stylesheet" => 8,
        "image" => 16,
        "font" => 32,
        "media" => 64,
        "object" => 128,
        "xhr" | "xmlhttprequest" => 256,
        "websocket" => 512,
        "ping" => 1024,
        "other" => 2048,
        _ => 0,
    }
}
pub fn destination(s: &str) -> u16 {
    match s {
        "" => 0,
        "iframe" | "frame" => 2,
        "style" => 8,
        "audio" | "video" | "track" => 64,
        "embed" => 128,
        "empty" => 256,
        s if kind(s) > 0 => kind(s),
        _ => 2048,
    }
}
fn regexp(s: &str) -> Option<Result<Regex, regex::Error>> {
    let s = s.strip_prefix('/')?;
    let pattern = if let Some(x) = s.strip_suffix("/i") {
        format!("(?i){x}")
    } else {
        s.strip_suffix('/')?.to_string()
    };
    Some(Regex::new(&pattern))
}
#[derive(Default)]
struct Domains {
    inverted: bool,
    hosts: HashSet<String>,
    labels: Vec<String>,
    regexes: Vec<Regex>,
}
impl Domains {
    fn parse(s: &str) -> Option<Self> {
        let mut d = Self {
            inverted: s.starts_with('~'),
            ..Default::default()
        };
        let mut left = s;
        while !left.is_empty() {
            if left.starts_with('~') != d.inverted {
                return None;
            }
            left = left.trim_start_matches('~');
            let split = if left.starts_with('/') {
                left.find("/|").map(|i| i + 1)
            } else {
                left.find('|')
            };
            let val = &left[..split.unwrap_or(left.len())];
            if val.is_empty() {
                return None;
            }
            if let Some(r) = regexp(val) {
                d.regexes.push(r.ok()?)
            } else if let Some(v) = val.strip_suffix(".*") {
                d.labels.push(v.into())
            } else {
                d.hosts.insert(val.into());
            }
            left = split.map_or("", |i| &left[i + 1..]);
        }
        Some(d)
    }
    fn matches(&self, host: &str) -> bool {
        let mut suffix = host;
        loop {
            if self.hosts.contains(suffix) {
                return !self.inverted;
            }
            match suffix.split_once('.') {
                Some((_, rest)) => suffix = rest,
                None => break,
            }
        }
        let label = !self.labels.is_empty()
            && psl::domain_str(host)
                .and_then(|h| h.split('.').next())
                .is_some_and(|l| self.labels.iter().any(|v| v == l));
        (label || self.regexes.iter().any(|r| r.is_match(host))) != self.inverted
    }
}
#[derive(Default)]
struct Options {
    types: u16,
    nav: bool,
    important: bool,
    third: Option<bool>,
    domain: Option<Domains>,
    method: Option<(bool, Vec<String>)>,
    remove: Vec<Removal>,
    actions: Vec<String>,
    header: Option<(String, String, Option<Regex>)>,
}
struct Removal {
    raw: String,
    negate: bool,
    key: String,
    re: Option<Regex>,
}
impl Removal {
    fn removes(&self, k: &str, v: &str) -> bool {
        let hit = if let Some(re) = &self.re {
            re.is_match(&format!("{k}={v}"))
        } else {
            self.key.is_empty() || k == self.key
        };
        hit != self.negate
    }
}
fn parts(line: &str) -> (&str, &str) {
    if let Some(body) = line.strip_prefix('/') {
        for (i, _) in body.match_indices('/') {
            if body[..i].bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 0
                && let Some(m) = body[i + 1..].strip_prefix('$')
            {
                return (&line[..i + 2], m);
            }
        }
        if body.ends_with('/') {
            return (line, "");
        }
    }
    line.split_once('$').unwrap_or((line, ""))
}
impl Options {
    fn parse(s: &str) -> Option<Self> {
        let mut o = Self::default();
        let (mut exclude, mut all) = (0, false);
        let mut start = 0;
        for end in s
            .match_indices(',')
            .map(|(i, _)| i)
            .chain(std::iter::once(s.len()))
        {
            if end < s.len() && s[..end].bytes().rev().take_while(|b| *b == b'\\').count() % 2 != 0
            {
                continue;
            }
            let m = s[start..end].replace("\\,", ",");
            start = end + 1;
            if m.is_empty() {
                return None;
            }
            if m.bytes().all(|c| c == b'_') {
                continue;
            }
            let k = kind(m.trim_start_matches('~'));
            if k > 0 {
                if m.starts_with('~') {
                    exclude |= k
                } else {
                    o.types |= k;
                    o.nav |= k == 1
                }
                continue;
            }
            let (name, v) = m.split_once('=').unwrap_or((&m, ""));
            match name {
                "all" => {
                    all = true;
                    o.nav = true
                }
                "important" => o.important = true,
                "third-party" | "~third-party" => o.third = Some(!name.starts_with('~')),
                "domain" => o.domain = Some(Domains::parse(v)?),
                "method" => {
                    let neg = v.starts_with('~');
                    let mut methods = vec![];
                    for part in v.split('|') {
                        if part.starts_with('~') != neg || part.is_empty() {
                            return None;
                        }
                        methods.push(part.trim_start_matches('~').to_ascii_uppercase())
                    }
                    o.method = Some((neg, methods))
                }
                "removeparam" => {
                    let key = v.strip_prefix('~').unwrap_or(v);
                    if m.ends_with("param=") {
                        return None;
                    }
                    o.remove.push(Removal {
                        raw: v.into(),
                        negate: v.starts_with('~'),
                        key: key.into(),
                        re: regexp(key).transpose().ok()?,
                    });
                }
                "header" => {
                    let (key, val) = v.split_once(':').unwrap_or((v, ""));
                    o.header = Some((key.into(), val.into(), regexp(val).transpose().ok()?))
                }
                "removeheader" if !v.is_empty() => {
                    let name = v.strip_prefix("request:").unwrap_or(v).to_ascii_lowercase();
                    if !name.starts_with("x-")
                        || matches!(
                            name.as_str(),
                            "x-frame-options"
                                | "x-content-type-options"
                                | "x-xss-protection"
                                | "x-download-options"
                                | "x-permitted-cross-domain-policies"
                                | "x-powered-by"
                        )
                    {
                        return None;
                    }
                    o.actions.push(m);
                }
                "jsonprune" | "remove-js-constant" | "scramblejs" if !v.is_empty() => {
                    o.actions.push(m)
                }
                _ => return None,
            }
        }
        if all {
            o.types = 0
        }
        if exclude != 0 {
            if o.types == 0 {
                o.types = 4095
            }
            o.types &= !exclude;
            if o.types == 0 {
                return None;
            }
        }
        Some(o)
    }
    fn matches(&self, q: &Request<'_>) -> bool {
        if self.types != 0 && self.types & q.kind == 0 {
            return false;
        }
        if self.third.is_some() && self.third != q.third {
            return false;
        }
        if let Some((neg, methods)) = &self.method
            && methods.iter().any(|s| s == q.method) == *neg
        {
            return false;
        }
        if let Some((key, val, re)) = &self.header {
            let Some(v) = q
                .response
                .and_then(|h| h.get(key))
                .and_then(|v| v.to_str().ok())
            else {
                return false;
            };
            if !val.is_empty() && !re.as_ref().map_or(v == val, |r| r.is_match(v)) {
                return false;
            }
        }
        self.domain.as_ref().is_none_or(|d| d.matches(q.source))
    }
    fn cancels(&self, r: &Self) -> bool {
        (!r.important || self.important)
            && self.actions.iter().all(|a| r.actions.contains(a))
            && self
                .remove
                .iter()
                .all(|a| r.remove.iter().any(|b| b.raw == a.raw))
    }
}
pub struct Request<'a> {
    pub url: &'a str,
    pub source: &'a str,
    pub method: &'a str,
    pub kind: u16,
    pub activated: bool,
    pub third: Option<bool>,
    pub response: Option<&'a HeaderMap>,
}
#[derive(Default, Debug)]
pub struct Decision {
    pub blocked: bool,
    pub redirect: String,
    pub ids: Vec<u32>,
    pub actions: Vec<String>,
}
struct Row {
    off: u32,
    n: u32,
    mods: u32,
    list: u32,
}
#[derive(Default)]
pub struct Engine {
    index: Index,
    rows: Vec<Row>,
    options: Vec<Options>,
    names: Vec<String>,
    generic: Vec<u32>,
    keyed: HashMap<String, Vec<u32>>,
    expressions: Expressions,
    params: Vec<(RegexSet, Vec<u32>)>,
    styles: HashMap<String, Vec<(bool, String)>>,
}
#[derive(Default)]
pub struct Builder {
    engine: Engine,
    options: HashMap<String, Option<u32>>,
    regex: Vec<(String, u32)>,
    params: Vec<(String, u32)>,
    seen: HashSet<u64>,
}
fn sets(items: Vec<(String, u32)>) -> Vec<(RegexSet, Vec<u32>)> {
    let mut result = Vec::new();
    for batch in items.chunks(32) {
        if let Ok(set) = RegexSet::new(batch.iter().map(|v| &v.0)) {
            result.push((set, batch.iter().map(|v| v.1).collect()))
        } else {
            for (pat, id) in batch {
                if let Ok(set) = RegexSet::new([pat]) {
                    result.push((set, vec![*id]))
                }
            }
        }
    }
    result
}
impl Builder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn source(&mut self, name: &str) -> u32 {
        let n = self.engine.names.len() as u32;
        self.engine.names.push(name.into());
        n
    }
    pub fn add(&mut self, line: &str, list: u32) -> bool {
        use std::hash::{BuildHasher, RandomState};
        static HASH: std::sync::LazyLock<RandomState> = std::sync::LazyLock::new(RandomState::new);
        let line = line.trim();
        if line.is_empty() || line.starts_with(['!', '[']) || !self.seen.insert(HASH.hash_one(line))
        {
            return false;
        }
        if let Some((hosts, selector)) = line.split_once("#@#").or_else(|| line.split_once("##")) {
            if selector.starts_with(['+', '^'])
                || selector.contains(['<', '>', '{', '}', '@', '\\'])
                || selector.is_empty()
            {
                return false;
            }
            for h in hosts
                .split(',')
                .filter(|s| !s.is_empty() && !s.starts_with('~'))
            {
                self.engine
                    .styles
                    .entry(h.into())
                    .or_default()
                    .push((line.contains("#@#"), selector.into()));
            }
            return false;
        }
        if line.starts_with('#')
            || line.contains("#%#")
            || line.contains("#$#")
            || line.contains("#?#")
        {
            return false;
        }
        if let Some((ip, hosts)) = line.split_once(char::is_whitespace)
            && matches!(ip, "0.0.0.0" | "127.0.0.1")
        {
            for h in hosts.split('#').next().unwrap_or("").split_whitespace() {
                if !matches!(
                    h,
                    "localhost" | "localhost.localdomain" | "0.0.0.0" | "local" | "broadcasthost"
                ) && !h.starts_with("ip6-")
                {
                    self.rule(&format!("||{h}^$all"), list);
                }
            }
            return true;
        }
        self.rule(line, list)
    }
    fn rule(&mut self, line: &str, list: u32) -> bool {
        let ex = line.starts_with("@@");
        let (pat, mods) = parts(line.strip_prefix("@@").unwrap_or(line));
        let e = &mut self.engine;
        if e.options.is_empty() {
            e.options.push(Options::default())
        }
        let opt = if mods.is_empty() {
            0
        } else if let Some(id) = self.options.get(mods) {
            match id {
                Some(id) => *id,
                None => return false,
            }
        } else {
            let id = Options::parse(mods).map(|o| {
                e.options.push(o);
                (e.options.len() - 1) as u32
            });
            self.options.insert(mods.into(), id);
            match id {
                Some(id) => id,
                None => return false,
            }
        };
        let id = e.rows.len() as u32;
        let off = e.index.store(line);
        if pat.trim_matches('*').is_empty() {
            let o = &e.options[opt as usize];
            if !ex
                && let [m] = o.remove.as_slice()
                && o.actions.is_empty()
                && !m.negate
                && !m.key.is_empty()
            {
                if let Some(r) = &m.re {
                    self.params.push((r.to_string(), id))
                } else {
                    e.keyed.entry(m.key.clone()).or_default().push(id)
                }
            } else {
                e.generic.push(id)
            }
        } else if pat.len() > 1 && pat.starts_with('/') && pat.ends_with('/') {
            let r = &pat[1..pat.len() - 1];
            if r.is_empty() || Regex::new(r).is_err() {
                return false;
            }
            self.regex.push((r.into(), id))
        } else {
            e.index
                .add(off + if ex { 2 } else { 0 }, pat.len() as u32, id)
        }
        e.rows.push(Row {
            off,
            n: line.len() as u32,
            mods: opt,
            list: list | if ex { 1 << 31 } else { 0 },
        });
        true
    }
    pub fn finish(mut self) -> Engine {
        drop(self.seen);
        drop(self.options);
        let e = &mut self.engine;
        e.rows.shrink_to_fit();
        e.index.freeze();
        e.expressions = Expressions::compile(self.regex);
        e.params = sets(self.params);
        self.engine
    }
}
impl Engine {
    fn opt(&self, id: u32) -> &Options {
        &self.options[self.rows[id as usize].mods as usize]
    }
    fn exception(&self, id: u32) -> bool {
        self.rows[id as usize].list >> 31 != 0
    }
    pub fn raw(&self, id: u32) -> &str {
        let r = &self.rows[id as usize];
        self.index.line(r.off, r.n)
    }
    pub fn describe(&self, ids: &[u32]) -> Value {
        Value::Array(ids.iter().map(|&id|json!({"rawRule":self.raw(id),"filterName":self.names[(self.rows[id as usize].list&0x7fffffff)as usize]})).collect())
    }
    pub fn css(&self, domain: &str) -> String {
        let mut host = domain;
        let mut selectors = Vec::new();
        let mut exceptions = HashSet::new();
        loop {
            if let Some(styles) = self.styles.get(host) {
                for (allow, s) in styles {
                    if *allow {
                        exceptions.insert(s.as_str());
                    } else {
                        selectors.push(s.as_str())
                    }
                }
            }
            if let Some((_, tail)) = host.split_once('.') {
                host = tail
            } else {
                break;
            }
        }
        selectors
            .into_iter()
            .filter(|s| !exceptions.contains(s))
            .map(|s| format!("{s}{{display:none!important}}\n"))
            .collect()
    }
    pub fn decide(&self, q: &Request<'_>) -> Decision {
        let mut out = Decision::default();
        let base = q.url.split_once("://").map_or(0, |(s, _)| s.len() + 3);
        let host_end = base
            + q.url[base..]
                .find(['/', '?', '#'])
                .unwrap_or(q.url.len() - base);
        let mut clean = String::new();
        let url = if let Some((host, port)) = q.url[base..host_end].rsplit_once(':')
            && port.bytes().all(|b| b.is_ascii_digit())
        {
            clean.push_str(&q.url[..base + host.len()]);
            clean.push_str(&q.url[host_end..]);
            &clean
        } else {
            q.url
        };
        let path_start = url[base..].find(['/', '?']).map_or(url.len(), |i| base + i);
        let end = url.find('?').unwrap_or(url.len());
        let path = &url[path_start..end];
        let mut canonical = String::new();
        let url = if path.contains(['%', '[', ']', '!', '*', '(', ')', char::from(39)]) {
            canonical.push_str(&url[..path_start]);
            let b = path.as_bytes();
            let mut i = 0;
            while i < b.len() {
                let mut ch = b[i];
                if ch == b'%'
                    && i + 2 < b.len()
                    && let (Some(hi), Some(lo)) = (
                        (b[i + 1] as char).to_digit(16),
                        (b[i + 2] as char).to_digit(16),
                    )
                {
                    ch = (hi * 16 + lo) as u8;
                    i += 2;
                }
                if ch.is_ascii_alphanumeric() || b"-._~:@&=+$,;/".contains(&ch) {
                    canonical.push(ch as char)
                } else {
                    use std::fmt::Write;
                    write!(canonical, "%{ch:02X}").unwrap();
                }
                i += 1;
            }
            canonical.push_str(&url[end..]);
            canonical.as_str()
        } else {
            url
        };
        let query = url.split_once('?').map_or("", |(_, v)| v);
        let mut pairs = Vec::new();
        let mut candidates = Vec::with_capacity(self.generic.len() + 16);
        if q.response.is_none() && !query.is_empty() {
            for (k, v) in form::parse(query.as_bytes()) {
                if let Some(bucket) = self.keyed.get(k.as_ref()) {
                    candidates.extend_from_slice(bucket)
                }
                if !self.params.is_empty() {
                    let kv = format!("{k}={v}");
                    for (set, ids) in &self.params {
                        for i in set.matches(&kv) {
                            candidates.push(ids[i])
                        }
                    }
                }
                pairs.push((k, v))
            }
        }
        candidates.extend_from_slice(&self.generic);
        self.index.find(url, &mut candidates);
        self.expressions.collect(url, &mut candidates);
        let mut allowed = Vec::new();
        candidates.retain(|&id| {
            let o = self.opt(id);
            let ex = self.exception(id);
            if !ex
                && (q.response.is_some() && o.actions.is_empty()
                    || query.is_empty() && !o.remove.is_empty() && o.actions.is_empty())
            {
                return false;
            }
            if !o.matches(q) {
                return false;
            }
            if ex {
                allowed.push(id)
            }
            !ex
        });
        candidates.sort_unstable();
        candidates.dedup();
        let mut changed = false;
        for id in candidates {
            let o = self.opt(id);
            if allowed.iter().any(|&ex| self.opt(ex).cancels(o)) {
                continue;
            }
            if o.remove.is_empty() && o.actions.is_empty() {
                if q.kind == 1 && q.activated && !o.nav {
                    continue;
                }
                return Decision {
                    blocked: true,
                    ids: vec![id],
                    ..Default::default()
                };
            }
            if !o.actions.is_empty() {
                out.actions.extend_from_slice(&o.actions);
                out.ids.push(id)
            }
            if !o.remove.is_empty() && !pairs.is_empty() {
                let n = pairs.len();
                pairs.retain(|(k, v)| !o.remove.iter().any(|m| m.removes(k, v)));
                if n != pairs.len() {
                    changed = true;
                    out.ids.push(id)
                }
            }
        }
        if changed {
            pairs.sort_by(|a, b| a.0.cmp(&b.0));
            out.redirect = q.url.split('?').next().unwrap().to_owned();
            if !pairs.is_empty() {
                out.redirect.push('?');
                out.redirect.push_str(
                    &form::Serializer::new(String::new())
                        .extend_pairs(pairs)
                        .finish()
                        .replace('*', "%2A")
                        .replace("%7E", "~"),
                )
            }
        }
        out
    }
}

// A required literal is a cheap negative check. Never derive one from
// alternatives or optional groups: only the regex can decide those.
fn mandatory(h: &regex_syntax::hir::Hir) -> &[u8] {
    use regex_syntax::hir::HirKind::*;
    match h.kind() {
        Literal(x) => &x.0,
        Capture(c) => mandatory(&c.sub),
        Repetition(r) if r.min > 0 => mandatory(&r.sub),
        Concat(v) => v
            .iter()
            .map(mandatory)
            .max_by_key(|s| s.len())
            .unwrap_or_default(),
        _ => &[],
    }
}
#[derive(Default)]
struct Expressions {
    scan: Option<aho_corasick::AhoCorasick>,
    groups: Vec<Vec<(Regex, u32)>>,
    fallback: Vec<(Regex, u32)>,
}
impl Expressions {
    fn compile(items: Vec<(String, u32)>) -> Self {
        let mut result = Self::default();
        let mut needles = HashMap::<Vec<u8>, usize>::new();
        for (pat, id) in items {
            let re = Regex::new(&pat).unwrap();
            let bytes = regex_syntax::Parser::new()
                .parse(&pat)
                .map(|h| mandatory(&h).to_vec())
                .unwrap_or_default();
            if bytes.len() < 2 {
                result.fallback.push((re, id));
                continue;
            }
            let group = *needles.entry(bytes).or_insert_with(|| {
                result.groups.push(vec![]);
                result.groups.len() - 1
            });
            result.groups[group].push((re, id))
        }
        let mut ordered = vec![Vec::new(); needles.len()];
        for (v, i) in needles {
            ordered[i] = v
        }
        if !ordered.is_empty() {
            if let Ok(scan) = aho_corasick::AhoCorasick::new(ordered) {
                result.scan = Some(scan)
            } else {
                result.fallback.extend(result.groups.drain(..).flatten())
            }
        }
        result
    }
    fn collect(&self, url: &str, out: &mut Vec<u32>) {
        let mut visit = |rules: &[(Regex, u32)]| {
            for (re, id) in rules {
                if re.is_match(url) {
                    out.push(*id)
                }
            }
        };
        if let Some(scan) = &self.scan {
            let mut seen = Vec::new();
            for m in scan.find_overlapping_iter(url) {
                let i = m.pattern().as_usize();
                if !seen.contains(&i) {
                    seen.push(i);
                    visit(&self.groups[i])
                }
            }
        }
        visit(&self.fallback)
    }
}
