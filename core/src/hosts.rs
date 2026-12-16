use std::collections::{HashMap, HashSet};

pub fn is_within(host: &str, domain: &str) -> bool {
    host.strip_suffix(domain)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// The keys a rule's host list can use to cover `host`: every parent domain, and
/// every `name.*` form once the public suffix is stripped.
fn keys(host: &str) -> Vec<String> {
    fn suffixes(host: &str) -> impl Iterator<Item = &str> {
        std::iter::successors(Some(host), |h| h.split_once('.').map(|(_, rest)| rest))
    }
    let mut keys: Vec<String> = suffixes(host).map(str::to_owned).collect();
    if let Some(name) =
        psl::suffix_str(host).and_then(|tld| host.strip_suffix(tld)?.strip_suffix('.'))
    {
        keys.extend(suffixes(name).map(|s| format!("{s}.*")));
    }
    keys
}

/// Rule bodies scoped by a list such as `example.com,shop.*,~blog.example.com`.
/// A rule without a positive host is generic.
#[derive(Default)]
pub struct Scoped {
    values: Vec<Box<str>>,
    ids: HashMap<Box<str>, u32>,
    generic: Vec<u32>,
    generic_exceptions: Vec<u32>,
    included: HashMap<Box<str>, Vec<u32>>,
    excluded: HashMap<Box<str>, Vec<u32>>,
}

impl Scoped {
    pub fn add(&mut self, hosts: &str, value: &str, exception: bool) {
        let id = self.intern(value);
        let mut scoped = false;
        for host in hosts.split(',').filter(|h| !matches!(*h, "" | "*")) {
            let host = host.to_lowercase();
            let (negated, host) = match host.strip_prefix('~') {
                Some(rest) => (true, rest),
                None => (false, host.as_str()),
            };
            if negated && exception {
                continue;
            }
            scoped |= !negated;
            let map = if negated || exception {
                &mut self.excluded
            } else {
                &mut self.included
            };
            map.entry(host.into()).or_default().push(id);
        }
        if !scoped {
            if exception {
                self.generic_exceptions.push(id)
            } else {
                self.generic.push(id)
            }
        }
    }

    fn intern(&mut self, value: &str) -> u32 {
        if let Some(id) = self.ids.get(value) {
            return *id;
        }
        let id = self.values.len() as u32;
        self.values.push(value.into());
        self.ids.insert(value.into(), id);
        id
    }

    fn exceptions(&self, keys: &[String]) -> HashSet<u32> {
        let scoped = keys.iter().filter_map(|k| self.excluded.get(k.as_str()));
        let mut ids: HashSet<u32> = scoped.flatten().copied().collect();
        ids.extend(&self.generic_exceptions);
        ids
    }

    fn resolve(&self, ids: impl Iterator<Item = u32>, except: &HashSet<u32>) -> Vec<&str> {
        let mut seen = except.clone();
        ids.filter(|id| seen.insert(*id))
            .map(|id| &*self.values[id as usize])
            .collect()
    }

    pub fn specific(&self, host: &str) -> Vec<&str> {
        let keys = keys(host);
        let ids = keys.iter().filter_map(|k| self.included.get(k.as_str()));
        self.resolve(ids.flatten().copied(), &self.exceptions(&keys))
    }

    pub fn generic(&self, host: &str) -> Vec<&str> {
        self.resolve(self.generic.iter().copied(), &self.exceptions(&keys(host)))
    }

    pub fn all(&self, host: &str) -> Vec<&str> {
        let keys = keys(host);
        let ids = keys.iter().filter_map(|k| self.included.get(k.as_str()));
        let ids = self.generic.iter().copied().chain(ids.flatten().copied());
        self.resolve(ids, &self.exceptions(&keys))
    }

    pub fn has_generic(&self) -> bool {
        !self.generic.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_cover_subdomains_at_label_boundaries() {
        assert!(is_within("example.com", "example.com"));
        assert!(is_within("cdn.example.com", "example.com"));
        assert!(!is_within("badexample.com", "example.com"));
    }

    #[test]
    fn keys_include_parents_and_entity_forms() {
        assert_eq!(
            keys("www.shop.co.uk"),
            [
                "www.shop.co.uk",
                "shop.co.uk",
                "co.uk",
                "uk",
                "www.shop.*",
                "shop.*"
            ]
        );
    }

    #[test]
    fn scope_negation_and_exceptions() {
        let mut rules = Scoped::default();
        rules.add("example.com,~blog.example.com", "a", false);
        rules.add("shop.*", "b", false);
        rules.add("", "c", false);
        rules.add("quiet.example.com", "c", true);
        assert_eq!(rules.all("example.com"), ["c", "a"]);
        assert_eq!(rules.all("blog.example.com"), ["c"]);
        assert_eq!(rules.all("quiet.example.com"), ["a"]);
        assert_eq!(rules.specific("shop.de"), ["b"]);
        assert_eq!(rules.generic("elsewhere.test"), ["c"]);
    }
}
