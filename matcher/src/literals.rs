//! The immutable literal index reuses the parser's 12-byte rows. Keys with the
//! same four-byte prefix share a bucket, so every parent is in the same slice.
use super::{hash, key, marker, separator, Url};
use std::slice;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Literal {
    offset: u32,
    len: u16,
    kind: u16,
    parent: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Bounds {
    lead: u16,
    tail: u16,
}

struct Arena<'a> {
    text: &'a [u8],
    bounds: &'a [Bounds],
}
impl<'a> Arena<'a> {
    #[inline]
    fn key(&self, r: Literal) -> &'a [u8] {
        let b = self.bounds[r.kind as usize];
        let start = r.offset as usize;
        &self.text[start + b.lead as usize..start + (r.len - b.tail) as usize]
    }
}

fn build(arena: Arena, rows: &mut [Literal], starts: &mut [u32]) {
    let mask = starts.len() - 2;
    let bucket = |r: Literal| hash(key(arena.key(r))) & mask;
    for &r in rows.iter() {
        starts[bucket(r) + 1] += 1
    }
    super::partition(rows, starts, bucket);
    for range in starts.windows(2) {
        let slice = &mut rows[range[0] as usize..range[1] as usize];
        slice.sort_unstable_by(|&a, &b| {
            arena.key(a).cmp(arena.key(b)).then(a.offset.cmp(&b.offset))
        });
        for i in 0..slice.len() {
            let s = arena.key(slice[i]);
            let mut j = i;
            while j > 0 && !s.starts_with(arena.key(slice[j - 1])) {
                j = slice[j - 1].parent as usize;
            }
            slice[i].parent = j as u32;
        }
    }
}

fn lookup(arena: Arena, rows: &[Literal], starts: &[u32], s: &[u8], out: &mut [u32]) -> usize {
    let url = Url::new(s);
    let mask = starts.len() - 2;
    let mut count = 0;
    for i in 0..s.len().saturating_sub(3) {
        let plain = i == 0 || marker(s[i]) || (i > 1 && marker(s[i - 1]));
        let domain = i == url.host || (i > url.host + 1 && i <= url.end && s[i - 1] == b'.');
        if !domain && !plain {
            continue;
        }
        let rest = &s[i..];
        let b = hash(key(rest)) & mask;
        let first = starts[b] as usize;
        let bucket = &rows[first..starts[b + 1] as usize];
        let mut j = bucket.partition_point(|&r| arena.key(r) <= rest);
        while j > 0 {
            let id = (first + j - 1) as u32;
            let r = bucket[j - 1];
            j = r.parent as usize;
            let anchored = arena.bounds[r.kind as usize].lead != 0;
            if (anchored && !domain) || (!anchored && !plain) {
                continue;
            }
            let pat = arena.key(r);
            if !rest.starts_with(pat)
                || (anchored && rest.len() > pat.len() && !separator(rest[pat.len()]))
            {
                continue;
            }
            if !out[..count.min(out.len())].contains(&id) {
                if let Some(slot) = out.get_mut(count) {
                    *slot = id
                }
                count += 1;
            }
        }
    }
    count
}

/// # Safety
/// The Go caller owns disjoint row and directory storage and supplies a valid
/// kind and a key of at least four bytes for each literal.
#[no_mangle]
pub unsafe extern "C" fn resa_freeze_literals(
    text: *const u8,
    len: usize,
    bounds: *const Bounds,
    kinds: usize,
    rows: *mut Literal,
    n: usize,
    starts: *mut u32,
    buckets: usize,
) {
    build(
        Arena {
            text: slice::from_raw_parts(text, len),
            bounds: slice::from_raw_parts(bounds, kinds),
        },
        slice::from_raw_parts_mut(rows, n),
        slice::from_raw_parts_mut(starts, buckets),
    )
}

/// # Safety
/// All input buffers are immutable and belong to one frozen generation. The
/// caller provides a disjoint output buffer of cap entries.
#[no_mangle]
pub unsafe extern "C" fn resa_literals(
    text: *const u8,
    len: usize,
    bounds: *const Bounds,
    kinds: usize,
    rows: *const Literal,
    n: usize,
    starts: *const u32,
    buckets: usize,
    url: *const u8,
    size: usize,
    out: *mut u32,
    cap: usize,
) -> usize {
    lookup(
        Arena {
            text: slice::from_raw_parts(text, len),
            bounds: slice::from_raw_parts(bounds, kinds),
        },
        slice::from_raw_parts(rows, n),
        slice::from_raw_parts(starts, buckets),
        slice::from_raw_parts(url, size),
        slice::from_raw_parts_mut(out, cap),
    )
}

#[derive(Default)]
pub(super) struct Table {
    rows: Vec<Literal>,
    starts: Vec<u32>,
    ids: Vec<(u32, u32)>,
}
impl Table {
    fn arena(text: &[u8]) -> Arena<'_> {
        Arena {
            text,
            bounds: &[Bounds { lead: 0, tail: 0 }, Bounds { lead: 2, tail: 1 }],
        }
    }
    pub(super) fn insert(&mut self, id: u32, offset: u32, pattern: &str) -> bool {
        let domain = pattern.starts_with("||") && pattern.ends_with('^');
        let key = if domain {
            &pattern[2..pattern.len() - 1]
        } else {
            pattern
        };
        if key.len() < 4 || pattern.len() > u16::MAX as usize || key.contains(['|', '^', '*']) {
            return false;
        }
        self.rows.push(Literal {
            offset,
            len: pattern.len() as u16,
            kind: domain as u16,
            parent: 0,
        });
        self.ids.push((offset, id));
        true
    }
    pub(super) fn freeze(&mut self, text: &[u8]) {
        self.rows.shrink_to_fit();
        self.ids.shrink_to_fit();
        self.starts = vec![0; (self.rows.len() / 2).next_power_of_two() + 1];
        build(Self::arena(text), &mut self.rows, &mut self.starts);
    }
    pub(super) fn find(&self, text: &[u8], s: &[u8], out: &mut Vec<u32>) {
        if self.rows.is_empty() {
            return;
        }
        let mut local = [0; 16];
        let mut heap;
        let mut n = lookup(Self::arena(text), &self.rows, &self.starts, s, &mut local);
        let ids = if n <= local.len() {
            &local[..n]
        } else {
            heap = vec![0; n.min(self.rows.len())];
            n = lookup(Self::arena(text), &self.rows, &self.starts, s, &mut heap);
            &heap[..n]
        };
        for &i in ids {
            let off = self.rows[i as usize].offset;
            let at = self.ids.binary_search_by_key(&off, |r| r.0).unwrap();
            out.push(self.ids[at].1)
        }
    }
}
