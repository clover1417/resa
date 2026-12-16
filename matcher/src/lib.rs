//! Frozen network filters. The index holds offsets into one text arena and no
//! pointers, so it works over buffers owned by the core or, through the C ABI,
//! by the Go benchmark build.
mod literals;
use std::slice;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Entry {
    offset: u32,
    length: u32,
    id: u32,
    seed: u32,
}

impl Entry {
    fn pattern(self, text: &[u8]) -> &[u8] {
        let start = self.offset as usize;
        &text[start..start + self.length as usize]
    }
}

fn separator(c: u8) -> bool {
    matches!(
        c,
        b'~' | b':'
            | b'/'
            | b'?'
            | b'#'
            | b'['
            | b']'
            | b'@'
            | b'!'
            | b'$'
            | b'&'
            | b'\''
            | b'('
            | b')'
            | b'*'
            | b'+'
            | b','
            | b';'
            | b'='
    )
}

fn marker(c: u8) -> bool {
    separator(c) || matches!(c, b'-' | b'.' | b'_' | b'%')
}

struct Url<'a> {
    bytes: &'a [u8],
    host: usize,
    end: usize,
}

impl<'a> Url<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        let host = bytes
            .windows(3)
            .position(|s| s == b"://")
            .map_or(2, |i| i + 3);
        let end = bytes
            .get(host..)
            .and_then(|s| s.iter().position(|&b| b == b'/' || b == b'?'))
            .map_or(bytes.len(), |n| host + n);
        Self { bytes, host, end }
    }

    fn matches(&self, pattern: &[u8]) -> Option<usize> {
        let s = self.bytes;
        if let Some(body) = pattern.strip_prefix(b"||") {
            for i in self.host..=self.end.min(s.len().saturating_sub(1)) {
                if (i == self.host || (i > self.host + 1 && s[i - 1] == b'.'))
                    && prefix(body, &s[i..])
                {
                    return Some(i);
                }
            }
        } else if let Some(body) = pattern.strip_prefix(b"|") {
            if prefix(body, s) {
                return Some(0);
            }
        } else if pattern.starts_with(b"*") {
            return prefix(pattern, s).then_some(0);
        } else {
            for i in 0..s.len() {
                if (i == 0 || marker(s[i]) || (i > 1 && marker(s[i - 1])))
                    && prefix(pattern, &s[i..])
                {
                    return Some(i);
                }
            }
        }
        None
    }
}

// A star remembers one retry position. When the next atom fails it consumes
// one more byte, without recursion or allocating a backtracking stack.
fn prefix(p: &[u8], s: &[u8]) -> bool {
    let (mut i, mut j) = (0, 0);
    let mut star = None;
    loop {
        if i == p.len() {
            return true;
        }
        match p[i] {
            b'*' => {
                i += 1;
                star = Some((i, j));
                continue;
            }
            b'|' if j == s.len() => return i + 1 == p.len(),
            b'|' => {}
            b'^' if j == s.len() => return i + 1 == p.len(),
            b'^' if separator(s[j]) => {
                j += 1;
                i += 1;
                // Another separator atom or a literal separator immediately
                // after ^ is handled by the reference trie at ingestion.
                if i < p.len() {
                    while j < s.len() && separator(s[j]) {
                        j += 1
                    }
                }
                continue;
            }
            b'^' => {}
            c if s.get(j) == Some(&c) => {
                i += 1;
                j += 1;
                continue;
            }
            _ => {}
        }
        match star {
            Some((resume, k)) if k < s.len() => {
                i = resume;
                j = k + 1;
                star = Some((i, j))
            }
            _ => return false,
        }
    }
}

#[inline]
fn hash(v: u32) -> usize {
    let v = v.wrapping_mul(0x9e3779b1);
    (v ^ (v >> 16)) as usize
}
#[inline]
fn key(s: &[u8]) -> u32 {
    u32::from_le_bytes([s[0], s[1], s[2], s[3]])
}

fn seeds(p: &[u8]) -> impl Iterator<Item = u32> + '_ {
    p.split(|c| matches!(c, b'^' | b'*' | b'|'))
        .flat_map(|run| run.windows(4).map(key))
}

fn compile(text: &[u8], rules: &mut [Entry], starts: &mut [u32]) {
    // Pick a rare mandatory four-byte sequence, rather than making each
    // occurrence of ".com" or "http" visit thousands of unrelated rules.
    let mut freq = vec![0u32; 1 << 16];
    for rule in rules.iter() {
        for k in seeds(rule.pattern(text)) {
            let n = &mut freq[hash(k) & 65535];
            *n = n.saturating_add(1);
        }
    }
    let mask = starts.len() - 2;
    for r in rules.iter_mut() {
        r.seed = seeds(r.pattern(text))
            .min_by_key(|&k| freq[hash(k) & 65535])
            .expect("validated mask");
        starts[(hash(r.seed) & mask) + 1] += 1;
    }
    partition(rules, starts, |r| hash(r.seed) & mask);
}

fn partition<T: Copy>(rules: &mut [T], starts: &mut [u32], bucket_of: impl Fn(T) -> usize) {
    let mask = starts.len() - 2;
    for i in 1..starts.len() {
        starts[i] += starts[i - 1]
    }
    // Partition in place. Keep the original ID for resolving the rule and list.
    let mut next = starts.to_vec();
    for bucket in 0..=mask {
        while next[bucket] < starts[bucket + 1] {
            let i = next[bucket] as usize;
            let dest = bucket_of(rules[i]);
            rules.swap(i, next[dest] as usize);
            next[dest] += 1;
        }
    }
}

fn lookup(text: &[u8], rules: &[Entry], starts: &[u32], url: &[u8], out: &mut [u32]) -> usize {
    let u = Url::new(url);
    let mask = starts.len() - 2;
    let mut count = 0;
    // Each candidate is verified against the entire URL. A repeated seed
    // in a long query cannot produce a different outcome on the next visit.
    let mut visited = std::collections::HashSet::new();
    for bytes in url.windows(4) {
        let k = key(bytes);
        let b = hash(k) & mask;
        let batch = &rules[starts[b] as usize..starts[b + 1] as usize];
        if batch.is_empty() || (url.len() > 256 && !visited.insert(k)) {
            continue;
        }
        for r in batch {
            if r.seed != k || out[..count.min(out.len())].contains(&r.id) {
                continue;
            }
            if u.matches(r.pattern(text)).is_some() {
                if count < out.len() {
                    out[count] = r.id
                }
                count += 1;
            }
        }
    }
    count
}

/// # Safety
/// The caller supplies a valid byte arena, nonoverlapping writable buffers,
/// and a zeroed directory of 2^k + 1 entries. All offsets are into this arena.
#[no_mangle]
pub unsafe extern "C" fn resa_compile(
    text: *const u8,
    len: usize,
    rules: *mut Entry,
    n: usize,
    starts: *mut u32,
    buckets: usize,
) {
    compile(
        slice::from_raw_parts(text, len),
        slice::from_raw_parts_mut(rules, n),
        slice::from_raw_parts_mut(starts, buckets),
    );
}

/// # Safety
/// The first three buffers must come from the same call to resa_compile and
/// stay immutable. The URL is nonempty and output has room for cap IDs.
/// An undersized output returns an upper bound for a retry.
#[no_mangle]
pub unsafe extern "C" fn resa_match(
    text: *const u8,
    len: usize,
    rules: *const Entry,
    n: usize,
    starts: *const u32,
    buckets: usize,
    url: *const u8,
    size: usize,
    out: *mut u32,
    cap: usize,
) -> usize {
    lookup(
        slice::from_raw_parts(text, len),
        slice::from_raw_parts(rules, n),
        slice::from_raw_parts(starts, buckets),
        slice::from_raw_parts(url, size),
        slice::from_raw_parts_mut(out, cap),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries() {
        let u = Url::new(b"https://cdn.example.org/ads/file.js?host=other.org");
        for p in [
            "||example.org^",
            "|https://*file.js*",
            "/ads/*?host=*",
            "other.org|",
            "*example.org/ads/",
        ] {
            assert!(u.matches(p.as_bytes()).is_some(), "{p}");
        }
        for p in [
            "||other.org^",
            "||example.org.uk^",
            "||example^",
            "|example.org",
            "ads/file.js|",
            "xample.org",
            "||cdn.example.org^news",
        ] {
            assert!(u.matches(p.as_bytes()).is_none(), "{p}");
        }
    }

    #[test]
    fn collisions_duplicates_and_retries() {
        let text = b"example.org/missing*example.org";
        let mut entries = [
            Entry {
                offset: 0,
                length: 11,
                id: 1,
                seed: 0,
            },
            Entry {
                offset: 11,
                length: 9,
                id: 2,
                seed: 0,
            },
            Entry {
                offset: 20,
                length: 11,
                id: 3,
                seed: 0,
            },
        ];
        let mut starts = [0; 2];
        compile(text, &mut entries, &mut starts);
        let url = b"https://example.org/example.org";
        let mut out = [0; 1];
        assert!(lookup(text, &entries, &starts, url, &mut out) > out.len());
        let mut out = [0; 3];
        assert_eq!(lookup(text, &entries, &starts, url, &mut out), 2);
        assert_eq!(&out[..2], &[1, 3]);
    }
}

/// A single owner holds the pattern bytes and the frozen directory. Offsets
/// survive reallocations while a list is loading.
#[derive(Default)]
pub struct Index {
    literals: literals::Table,
    text: String,
    entries: Vec<Entry>,
    short: Vec<Entry>,
    starts: Vec<u32>,
}
impl Index {
    pub fn store(&mut self, line: &str) -> u32 {
        let offset = self.text.len();
        assert!(offset + line.len() < u32::MAX as usize);
        self.text.push_str(line);
        offset as u32
    }
    pub fn line(&self, off: u32, n: u32) -> &str {
        &self.text[off as usize..(off + n) as usize]
    }
    pub fn add(&mut self, offset: u32, length: u32, id: u32) {
        assert!(self.starts.is_empty());
        if self.literals.insert(
            id,
            offset,
            &self.text[offset as usize..(offset + length) as usize],
        ) {
            return;
        }
        let row = Entry {
            offset,
            length,
            id,
            seed: 0,
        };
        if seeds(row.pattern(self.text.as_bytes())).next().is_some() {
            self.entries.push(row)
        } else {
            self.short.push(row)
        }
    }
    pub fn freeze(&mut self) {
        self.literals.freeze(self.text.as_bytes());
        self.entries.shrink_to_fit();
        self.text.shrink_to_fit();
        self.starts = vec![0; self.entries.len().next_power_of_two() + 1];
        compile(self.text.as_bytes(), &mut self.entries, &mut self.starts)
    }
    pub fn find(&self, url: &str, out: &mut Vec<u32>) {
        let (s, text) = (url.as_bytes(), self.text.as_bytes());
        self.literals.find(text, s, out);
        if !self.entries.is_empty() {
            let mut local = [0; 16];
            let n = lookup(text, &self.entries, &self.starts, s, &mut local);
            if n <= local.len() {
                out.extend_from_slice(&local[..n])
            } else {
                let at = out.len();
                out.resize(at + n.min(self.entries.len()), 0);
                let actual = lookup(text, &self.entries, &self.starts, s, &mut out[at..]);
                out.truncate(at + actual)
            }
        }
        let u = Url::new(s);
        for row in &self.short {
            if u.matches(row.pattern(text)).is_some() {
                out.push(row.id)
            }
        }
    }
}
