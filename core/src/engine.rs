use crate::page;
use hyper::{HeaderMap, header::HeaderName};
use regex::{Regex, RegexSet};
use resa_matcher::Index;
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};
use url::form_urlencoded as form;

const DOCUMENT: u16 = 1;

const HIDING: u8 = 1;
const GENERIC_HIDING: u8 = 2;
const SCRIPTS: u8 = 4;

fn page_exception(option: &str) -> u8 {
    match option {
        "elemhide" | "ehide" => HIDING,
        "generichide" | "ghide" => GENERIC_HIDING,
        "jsinject" => SCRIPTS,
        _ => 0,
    }
}

fn kind(k: &str) -> u16 {
    match k {
        "document" | "doc" => DOCUMENT,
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

#[derive(Default, Clone)]
struct Domains {
    included: HostSet,
    excluded: Option<Box<HostSet>>,
}

#[derive(Default, Clone)]
struct HostSet {
    hosts: HashSet<String>,
    labels: Vec<String>,
    regexes: Vec<Regex>,
}

impl Domains {
    fn parse(s: &str) -> Option<Self> {
        if s.is_empty() || s.ends_with('|') {
            return None;
        }
        let mut d = Self::default();
        let mut left = s;
        while !left.is_empty() {
            let set = if let Some(rest) = left.strip_prefix('~') {
                left = rest;
                d.excluded.get_or_insert_default().as_mut()
            } else {
                &mut d.included
            };
            let split = if left.starts_with('/') {
                left.find("/|").map(|i| i + 1)
            } else {
                left.find('|')
            };
            let val = &left[..split.unwrap_or(left.len())];
            if val.is_empty() || val.starts_with('~') || val == ".*" {
                return None;
            }
            if let Some(r) = regexp(val) {
                set.regexes.push(r.ok()?)
            } else if val.starts_with('/') {
                return None;
            } else if let Some(v) = val.strip_suffix(".*") {
                set.labels.push(v.to_ascii_lowercase())
            } else {
                set.hosts.insert(val.to_ascii_lowercase());
            }
            left = split.map_or("", |i| &left[i + 1..]);
        }
        Some(d)
    }

    fn matches(&self, host: &str) -> bool {
        (self.included.is_empty() || self.included.matches(host))
            && !self.excluded.as_ref().is_some_and(|s| s.matches(host))
    }
}

impl HostSet {
    fn is_empty(&self) -> bool {
        self.hosts.is_empty() && self.labels.is_empty() && self.regexes.is_empty()
    }

    fn matches(&self, host: &str) -> bool {
        let mut suffix = host;
        loop {
            if self.hosts.contains(suffix) {
                return true;
            }
            match suffix.split_once('.') {
                Some((_, rest)) => suffix = rest,
                None => break,
            }
        }
        let label = !self.labels.is_empty()
            && psl::suffix_str(host)
                .and_then(|tld| host.strip_suffix(tld)?.strip_suffix('.'))
                .is_some_and(|name| self.labels.iter().any(|v| crate::hosts::is_within(name, v)));
        label || self.regexes.iter().any(|r| r.is_match(host))
    }
}

#[derive(Default, Clone)]
struct Options {
    types: u16,
    nav: bool,
    /// Parts of a page that an exception with these options leaves alone.
    page: u8,
    important: bool,
    third: Option<bool>,
    domain: Option<Domains>,
    method: Option<(bool, Vec<String>)>,
    remove: Vec<Removal>,
    actions: Vec<String>,
    header: Option<(HeaderName, String, Option<Regex>)>,
}

#[derive(Clone)]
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

fn modifiers(s: &str) -> impl Iterator<Item = &str> {
    let mut start = 0;
    s.match_indices(',')
        .map(|(i, _)| i)
        .filter(|&i| s[..i].bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 0)
        .chain(std::iter::once(s.len()))
        .map(move |end| {
            let m = &s[start..end];
            start = end + 1;
            m
        })
}

impl Options {
    fn parse(s: &str) -> Option<Self> {
        let mut o = Self::default();
        let (mut exclude, mut all) = (0, false);
        for m in modifiers(s) {
            let m = m.replace("\\,", ",");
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
                    o.nav |= k == DOCUMENT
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
                // The URL indexes already compare exact bytes.
                "match-case" if m == "match-case" => {}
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
                    let key = HeaderName::from_bytes(key.as_bytes()).ok()?;
                    let value = val.replace("\\$", "$");
                    let expression = regexp(&value).transpose().ok()?;
                    o.header = Some((key, value, expression))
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
                "jsonprune" if !v.is_empty() => o.actions.push(m),
                _ => match page_exception(&m) {
                    0 => return None,
                    part => o.page |= part,
                },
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

    fn exempts(&self) -> page::Exempt {
        // `$document` alone turns everything off. Next to `$removeparam` and the like,
        // it only says which requests the exception is about.
        let everything =
            self.nav && self.remove.is_empty() && self.actions.is_empty() && self.header.is_none();
        let part = |bit| everything || self.page & bit != 0;
        page::Exempt {
            hiding: part(HIDING),
            generic_hiding: part(GENERIC_HIDING),
            scripts: part(SCRIPTS),
        }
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
            let Some(headers) = q.response else {
                return false;
            };
            if !headers.get_all(key).iter().any(|v| {
                val.is_empty()
                    || re.as_ref().map_or_else(
                        || v.as_bytes() == val.as_bytes(),
                        |r| v.to_str().is_ok_and(|s| r.is_match(s)),
                    )
            }) {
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
                .all(|a| r.remove.iter().any(|b| a.raw.is_empty() || b.raw == a.raw))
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

/// A disabled rule may occur before or after its $badfilter, in any list.
/// Resolve both before assigning IDs to the immutable indexes.
#[derive(Default)]
struct BadFilters {
    exact: HashSet<String>,
    scoped: HashMap<String, HostSet>,
}

fn without_modifier<'a>(line: &'a str, name: &str) -> Option<(String, &'a str)> {
    let (_, mods) = parts(line.strip_prefix("@@").unwrap_or(line));
    if mods.is_empty() {
        return None;
    }
    let mut target = line[..line.len() - mods.len() - 1].to_owned();
    let mut separator = '$';
    let mut removed = None;
    for m in modifiers(mods) {
        if m.is_empty() {
            return None;
        }
        if m.split('=').next() == Some(name) {
            if removed.replace(m).is_some() {
                return None;
            }
        } else {
            target.push(separator);
            target.push_str(m);
            separator = ',';
        }
    }
    Some((target, removed?))
}

impl BadFilters {
    fn add(&mut self, target: String) {
        if let Some((key, modifier)) = without_modifier(&target, "domain")
            && let Some(value) = modifier.strip_prefix("domain=")
            && let Some(domains) = Domains::parse(&value.replace("\\,", ","))
            && domains.excluded.is_none()
        {
            let set = self.scoped.entry(key).or_default();
            set.hosts.extend(domains.included.hosts);
            set.labels.extend(domains.included.labels);
            set.regexes.extend(domains.included.regexes);
        }
        self.exact.insert(target);
    }

    fn apply(self, engine: &mut Engine) {
        if self.exact.is_empty() {
            return;
        }
        engine.rows.retain_mut(|row| {
            let line = engine.index.line(row.off, row.n);
            if self.exact.contains(line) {
                return false;
            }
            let opts = &engine.options[row.mods as usize];
            if !self.scoped.is_empty()
                && let Some(domain) = &opts.domain
                && domain.excluded.is_none()
                && let Some((key, _)) = without_modifier(line, "domain")
                && let Some(excluded) = self.scoped.get(&key)
            {
                // Other patterns can share the original options.
                let mut opts = opts.clone();
                opts.domain.as_mut().unwrap().excluded = Some(Box::new(excluded.clone()));
                row.mods = engine.options.len() as u32;
                engine.options.push(opts);
            }
            true
        });
    }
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
    page: page::Rules,
}

#[derive(Default)]
pub struct Builder {
    engine: Engine,
    trusted: Vec<bool>,
    options: HashMap<String, Option<u32>>,
    disabled: BadFilters,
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

    /// Registers a list. Only a trusted one may add JavaScript or CSS to pages.
    pub fn source(&mut self, name: &str, trusted: bool) -> u32 {
        let n = self.engine.names.len() as u32;
        self.engine.names.push(name.into());
        self.trusted.push(trusted);
        n
    }

    pub fn add(&mut self, line: &str, list: u32) -> bool {
        use std::hash::{BuildHasher, RandomState};
        static HASH: std::sync::LazyLock<RandomState> = std::sync::LazyLock::new(RandomState::new);
        let line = line.trim();
        if line.is_empty() || line.starts_with(['!', '[']) {
            return false;
        }
        if self.engine.page.add(line, self.trusted[list as usize]) || line.starts_with('#') {
            return false;
        }
        // Only network rules are deduplicated. A page rule means more when a trusted
        // list repeats it.
        if !self.seen.insert(HASH.hash_one(line)) {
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
        if mods.contains("badfilter")
            && let Some((target, "badfilter")) = without_modifier(line, "badfilter")
        {
            self.disabled.add(target);
            return true;
        }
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
        if !ex && e.options[opt as usize].page != 0 {
            return false;
        }
        if let Some(r) = pat.strip_prefix('/').and_then(|p| p.strip_suffix('/'))
            && (r.is_empty() || Regex::new(r).is_err())
        {
            return false;
        }
        let off = e.index.store(line);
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
        self.disabled.apply(e);
        e.rows.shrink_to_fit();
        let mut regex = vec![];
        let mut params = vec![];
        for (id, row) in e.rows.iter().enumerate() {
            let id = id as u32;
            let skip = if e.exception(id) { 2 } else { 0 };
            let (pat, _) = parts(&e.raw(id)[skip..]);
            if pat.trim_matches('*').is_empty() {
                let o = e.opt(id);
                if skip == 0
                    && let [m] = o.remove.as_slice()
                    && o.actions.is_empty()
                    && !m.negate
                    && !m.key.is_empty()
                {
                    if let Some(r) = &m.re {
                        params.push((r.to_string(), id))
                    } else {
                        e.keyed.entry(m.key.clone()).or_default().push(id)
                    }
                } else {
                    e.generic.push(id)
                }
            } else if let Some(r) = pat.strip_prefix('/').and_then(|p| p.strip_suffix('/')) {
                regex.push((r.into(), id))
            } else {
                e.index.add(row.off + skip as u32, pat.len() as u32, id)
            }
        }
        e.index.freeze();
        e.expressions = Expressions::compile(regex);
        e.params = sets(params);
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

    pub fn network_rule_count(&self) -> usize {
        self.rows.len()
    }

    pub fn raw(&self, id: u32) -> &str {
        let r = &self.rows[id as usize];
        self.index.line(r.off, r.n)
    }

    pub fn describe(&self, ids: &[u32]) -> Value {
        let describe = |&id: &u32| {
            let list = self.rows[id as usize].list & 0x7fffffff;
            json!({"rawRule": self.raw(id), "filterName": self.names[list as usize]})
        };
        Value::Array(ids.iter().map(describe).collect())
    }

    fn candidates(&self, url: &str, out: &mut Vec<u32>) {
        out.extend_from_slice(&self.generic);
        self.index.find(url, out);
        self.expressions.collect(url, out);
    }

    /// What the page rules add to the document at `url`.
    pub fn additions(&self, url: &str, host: &str) -> page::Additions {
        self.page.additions(host, self.exemptions(url, host))
    }

    pub fn generic_css(&self, host: &str) -> String {
        self.page.generic_css(host)
    }

    fn exemptions(&self, url: &str, host: &str) -> page::Exempt {
        let q = Request {
            url,
            source: host,
            method: "GET",
            kind: DOCUMENT,
            activated: false,
            third: Some(false),
            response: None,
        };
        let mut ids = Vec::new();
        self.candidates(&normalized(url), &mut ids);
        let mut out = page::Exempt::default();
        for id in ids {
            let o = self.opt(id);
            if self.exception(id) && o.matches(&q) {
                let exempt = o.exempts();
                out.hiding |= exempt.hiding;
                out.generic_hiding |= exempt.generic_hiding;
                out.scripts |= exempt.scripts;
            }
        }
        out
    }

    pub fn decide(&self, q: &Request<'_>) -> Decision {
        self.decide_except(q, &HashSet::new())
    }

    fn param_candidates(&self, pairs: &[Parameter<'_>], out: &mut Vec<u32>) {
        for Parameter {
            key: k, value: v, ..
        } in pairs
        {
            if let Some(bucket) = self.keyed.get(k.as_ref()) {
                out.extend_from_slice(bucket)
            }
            if !self.params.is_empty() {
                let kv = format!("{k}={v}");
                for (set, ids) in &self.params {
                    out.extend(set.matches(&kv).into_iter().map(|i| ids[i]))
                }
            }
        }
    }

    /// Splits the rules matching a request into the ones that apply and the
    /// exceptions that may cancel them.
    fn matching(&self, q: &Request<'_>, candidates: &mut Vec<u32>, query: bool) -> Vec<u32> {
        let mut exceptions = Vec::new();
        candidates.retain(|&id| {
            let o = self.opt(id);
            let exception = self.exception(id);
            if exception && o.page != 0 && !o.nav {
                return false;
            }
            if !exception
                && o.actions.is_empty()
                && (q.response.is_some() && o.header.is_none() || !query && !o.remove.is_empty())
            {
                return false;
            }
            if !o.matches(q) {
                return false;
            }
            if exception {
                exceptions.push(id)
            }
            !exception
        });
        candidates.sort_unstable();
        candidates.dedup();
        exceptions
    }

    /// Skip the exact rules temporarily allowed from a block page.
    pub fn decide_except(&self, q: &Request<'_>, allowed: &HashSet<String>) -> Decision {
        let url = normalized(q.url);
        let query = url
            .split_once('?')
            .map_or("", |(_, v)| v.split('#').next().unwrap());
        let mut pairs: Vec<_> = if q.response.is_none() && !query.is_empty() {
            query.split('&').map(Parameter::parse).collect()
        } else {
            Vec::new()
        };
        let mut candidates = Vec::with_capacity(self.generic.len() + 16);
        self.param_candidates(&pairs, &mut candidates);
        self.candidates(&url, &mut candidates);
        let exceptions = self.matching(q, &mut candidates, !query.is_empty());
        let mut out = Decision::default();
        let mut changed = false;
        for id in candidates {
            let o = self.opt(id);
            if exceptions.iter().any(|&ex| self.opt(ex).cancels(o)) {
                continue;
            }
            if o.remove.is_empty() && o.actions.is_empty() {
                let spares_navigation = q.kind == DOCUMENT && q.activated && !o.nav;
                if spares_navigation || allowed.contains(self.raw(id)) {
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
                pairs.retain(|p| !o.remove.iter().any(|m| m.removes(&p.key, &p.value)));
                if n != pairs.len() {
                    changed = true;
                    out.ids.push(id)
                }
            }
        }
        if changed {
            out.redirect = with_query(q.url, &pairs);
        }
        out
    }
}

/// The URL as rules are matched against it: without a port, and with the path
/// percent-encoded one way.
fn normalized(url: &str) -> Cow<'_, str> {
    let base = url.split_once("://").map_or(0, |(s, _)| s.len() + 3);
    let host_end = base
        + url[base..]
            .find(['/', '?', '#'])
            .unwrap_or(url.len() - base);
    let url = match url[base..host_end].rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => {
            Cow::Owned([&url[..base + host.len()], &url[host_end..]].concat())
        }
        _ => Cow::Borrowed(url),
    };
    let path_start = url[base..].find(['/', '?']).map_or(url.len(), |i| base + i);
    let end = url.find('?').unwrap_or(url.len());
    let path = &url[path_start..end];
    if !path.contains(['%', '[', ']', '!', '*', '(', ')', '\'']) {
        return url;
    }
    Cow::Owned([&url[..path_start], &canonical_path(path), &url[end..]].concat())
}

fn canonical_path(path: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(path.len());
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
            out.push(ch as char)
        } else {
            write!(out, "%{ch:02X}").unwrap();
        }
        i += 1;
    }
    out
}

/// Match decoded values, but leave surviving fields byte-for-byte intact.
struct Parameter<'a> {
    raw: &'a str,
    key: Cow<'a, str>,
    value: Cow<'a, str>,
}

impl<'a> Parameter<'a> {
    fn parse(raw: &'a str) -> Self {
        let (key, value) = form::parse(raw.as_bytes()).next().unwrap_or_default();
        Self { raw, key, value }
    }
}

fn with_query(url: &str, pairs: &[Parameter<'_>]) -> String {
    let mut out = String::with_capacity(url.len());
    out.push_str(url.split('?').next().unwrap());
    for (i, p) in pairs.iter().enumerate() {
        out.push(if i == 0 { '?' } else { '&' });
        out.push_str(p.raw);
    }
    if let Some((_, fragment)) = url.split_once('#') {
        out.push('#');
        out.push_str(fragment);
    }
    out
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
