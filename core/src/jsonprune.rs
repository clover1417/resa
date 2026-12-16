//! `$jsonprune`: deletes the nodes a JSONPath expression selects from a response body.
//! Supports the subset filter lists use, including AdGuard's `has`, `key-eq` and
//! `key-substr` filters.

use serde_json::Value;

#[derive(Debug)]
enum Step {
    Keys(Vec<String>),
    Children,
    Descendants,
    Filter(Predicate),
}

#[derive(Debug)]
enum Predicate {
    Exists(Vec<Step>),
    Equals(Vec<Step>, Value),
    Contains(Vec<Step>, String),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Index(usize),
    Key(String),
}

type Path = Vec<Part>;

/// The body without the selected nodes, or `None` if nothing changed.
pub fn prune(expression: &str, body: &[u8]) -> Option<Vec<u8>> {
    let steps = parse(expression)?;
    let mut root: Value = serde_json::from_slice(body).ok()?;
    let mut found = select(&root, &steps);
    found.retain(|path| !path.is_empty());
    if found.is_empty() {
        return None;
    }
    // Children before parents and later elements before earlier ones, so every
    // remaining path still points at the same node.
    found.sort_unstable();
    found.dedup();
    for path in found.iter().rev() {
        remove(&mut root, path);
    }
    serde_json::to_vec(&root).ok()
}

fn remove(root: &mut Value, path: &[Part]) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let parent = parents.iter().try_fold(root, |node, part| match part {
        Part::Index(i) => node.get_mut(*i),
        Part::Key(k) => node.get_mut(k.as_str()),
    });
    match (parent, last) {
        (Some(Value::Array(items)), Part::Index(i)) if *i < items.len() => {
            items.remove(*i);
        }
        (Some(Value::Object(fields)), Part::Key(k)) => {
            fields.shift_remove(k);
        }
        _ => {}
    }
}

fn children(node: &Value) -> Vec<(Part, &Value)> {
    match node {
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(i, v)| (Part::Index(i), v))
            .collect(),
        Value::Object(fields) => fields
            .iter()
            .map(|(k, v)| (Part::Key(k.clone()), v))
            .collect(),
        _ => Vec::new(),
    }
}

fn child<'a>(node: &'a Value, key: &str) -> Option<(Part, &'a Value)> {
    match node {
        Value::Array(items) => {
            let i: usize = key.parse().ok()?;
            Some((Part::Index(i), items.get(i)?))
        }
        Value::Object(fields) => Some((Part::Key(key.to_owned()), fields.get(key)?)),
        _ => None,
    }
}

fn select(root: &Value, steps: &[Step]) -> Vec<Path> {
    let mut current: Vec<(Path, &Value)> = vec![(Path::new(), root)];
    for step in steps {
        let mut next = Vec::new();
        for (path, node) in current {
            let mut take = |part: Part, value| {
                let mut extended = path.clone();
                extended.push(part);
                next.push((extended, value))
            };
            match step {
                Step::Keys(keys) => {
                    for (part, value) in keys.iter().filter_map(|k| child(node, k)) {
                        take(part, value)
                    }
                }
                Step::Children => {
                    for (part, value) in children(node) {
                        take(part, value)
                    }
                }
                Step::Filter(predicate) => {
                    for (part, value) in children(node) {
                        if holds(predicate, value) {
                            take(part, value)
                        }
                    }
                }
                Step::Descendants => descend(path, node, &mut next),
            }
        }
        current = next;
    }
    current.into_iter().map(|(path, _)| path).collect()
}

fn descend<'a>(path: Path, node: &'a Value, out: &mut Vec<(Path, &'a Value)>) {
    for (part, value) in children(node) {
        if value.is_object() || value.is_array() {
            let mut inner = path.clone();
            inner.push(part);
            descend(inner, value, out);
        }
    }
    out.push((path, node));
}

fn holds(predicate: &Predicate, node: &Value) -> bool {
    let values = |steps: &[Step]| -> Vec<Value> {
        select(node, steps)
            .iter()
            .filter_map(|path| at(node, path).cloned())
            .collect()
    };
    match predicate {
        Predicate::Exists(steps) => !select(node, steps).is_empty(),
        Predicate::Equals(steps, wanted) => values(steps).contains(wanted),
        Predicate::Contains(steps, wanted) => values(steps)
            .iter()
            .any(|v| v.as_str().is_some_and(|s| s.contains(wanted.as_str()))),
    }
}

fn at<'a>(node: &'a Value, path: &[Part]) -> Option<&'a Value> {
    path.iter().try_fold(node, |node, part| match part {
        Part::Index(i) => node.get(*i),
        Part::Key(k) => node.get(k.as_str()),
    })
}

fn parse(expression: &str) -> Option<Vec<Step>> {
    let text = expression.replace("\\$", "$").replace("\\,", ",");
    let mut parser = Parser { rest: text.trim() };
    parser.eat("$").then_some(())?;
    let steps = parser.steps()?;
    (parser.rest.is_empty() && !steps.is_empty()).then_some(steps)
}

struct Parser<'a> {
    rest: &'a str,
}

impl<'a> Parser<'a> {
    fn eat(&mut self, token: &str) -> bool {
        match self.rest.strip_prefix(token) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn space(&mut self) {
        self.rest = self.rest.trim_start()
    }

    fn steps(&mut self) -> Option<Vec<Step>> {
        let mut steps = Vec::new();
        loop {
            if self.eat("..") {
                steps.push(Step::Descendants);
            } else if !self.eat(".") && !self.rest.starts_with('[') {
                return Some(steps);
            }
            if self.eat("[") {
                steps.push(self.bracket()?);
            } else if self.eat("*") {
                steps.push(Step::Children);
            } else {
                steps.push(Step::Keys(vec![self.word()?.to_owned()]));
            }
        }
    }

    fn word(&mut self) -> Option<&'a str> {
        let end = self
            .rest
            .find(|c: char| c.is_whitespace() || ".[](),'\"".contains(c))
            .unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        (!word.is_empty()).then_some(word)
    }

    fn quoted(&mut self) -> Option<&'a str> {
        let quote = self
            .rest
            .chars()
            .next()
            .filter(|c| matches!(c, '\'' | '"'))?;
        let inner = &self.rest[1..];
        let end = inner.find(quote)?;
        self.rest = &inner[end + 1..];
        Some(&inner[..end])
    }

    fn atom(&mut self) -> Option<&'a str> {
        self.space();
        match self.rest.chars().next()? {
            '\'' | '"' => self.quoted(),
            _ => self.word(),
        }
    }

    fn bracket(&mut self) -> Option<Step> {
        self.space();
        let step = if self.eat("*") {
            Step::Children
        } else if self.eat("?(") {
            let predicate = self.predicate()?;
            self.space();
            self.eat(")").then_some(())?;
            Step::Filter(predicate)
        } else {
            let mut keys = vec![self.atom()?.to_owned()];
            loop {
                self.space();
                if !self.eat(",") {
                    break Step::Keys(keys);
                }
                keys.push(self.atom()?.to_owned());
            }
        };
        self.space();
        self.eat("]").then_some(step)
    }

    fn predicate(&mut self) -> Option<Predicate> {
        self.space();
        if self.eat("@") {
            return Some(Predicate::Exists(self.steps()?));
        }
        let name = self.word()?;
        let target = relative(self.atom()?)?;
        match name {
            "has" => Some(Predicate::Exists(target)),
            "key-eq" => {
                self.space();
                let quoted = self.rest.starts_with(['\'', '"']);
                let literal = self.atom()?;
                let value = if quoted {
                    Value::String(literal.to_owned())
                } else {
                    serde_json::from_str(literal).ok()?
                };
                Some(Predicate::Equals(target, value))
            }
            "key-substr" => Some(Predicate::Contains(target, self.atom()?.to_owned())),
            _ => None,
        }
    }
}

/// A filter operand: a path from the candidate node, or a bare key of it.
fn relative(operand: &str) -> Option<Vec<Step>> {
    match operand.strip_prefix('$') {
        Some(path) => {
            let mut parser = Parser { rest: path };
            let steps = parser.steps()?;
            parser.rest.is_empty().then_some(steps)
        }
        None => Some(vec![Step::Keys(vec![operand.to_owned()])]),
    }
}

#[cfg(test)]
mod tests {
    use super::prune;
    use serde_json::{Value, json};

    fn run(expression: &str, body: Value) -> Option<Value> {
        let out = prune(expression, body.to_string().as_bytes())?;
        Some(serde_json::from_slice(&out).unwrap())
    }

    #[test]
    fn quoted_and_unquoted_key_lists() {
        let body = json!({"adSlots": [1], "playerAds": 2, "video": 3});
        let want = Some(json!({"video": 3}));
        assert_eq!(run("$['adSlots', 'playerAds']", body.clone()), want);
        assert_eq!(run(r"\$..[adSlots\, playerAds]", body), want);
    }

    #[test]
    fn recursive_descent() {
        let body = json!({"a": {"adSlots": 1, "b": [{"adSlots": 2, "keep": 3}]}});
        assert_eq!(
            run("$..[adSlots]", body),
            Some(json!({"a": {"b": [{"keep": 3}]}}))
        );
    }

    #[test]
    fn existence_filter_removes_array_elements() {
        let body = json!({"data": {"entries": [
            {"id": 1, "content": {"promoted": {}}},
            {"id": 2, "content": {}},
            {"id": 3, "content": {"promoted": {}}},
        ]}});
        assert_eq!(
            run("$.data..entries[?(@.content.promoted)]", body),
            Some(json!({"data": {"entries": [{"id": 2, "content": {}}]}}))
        );
    }

    #[test]
    fn adguard_filters() {
        let body = json!({"cards": [{"type": "nativead-1"}, {"type": "story"}]});
        assert_eq!(
            run(r"\$.cards..[?(key-substr 'type' 'nativead')]", body),
            Some(json!({"cards": [{"type": "story"}]}))
        );
        let body = json!({"feed": [{"isAd": true}, {"isAd": false}]});
        assert_eq!(
            run(r#"$.feed[?(key-eq "$.isAd" true)]"#, body),
            Some(json!({"feed": [{"isAd": false}]}))
        );
        let body = json!({"results": [{"adTitle": "x"}, {"title": "y"}]});
        assert_eq!(
            run("$.results..[?(has adTitle)]", body),
            Some(json!({"results": [{"title": "y"}]}))
        );
        let body = json!({"refs": ["NativeAd/1", "Story/2"]});
        assert_eq!(
            run(r"$.refs[?(key-substr '$' 'NativeAd')]", body),
            Some(json!({"refs": ["Story/2"]}))
        );
    }

    #[test]
    fn keys_keep_their_order() {
        let out = prune("$.drop", br#"{"z":1,"drop":2,"a":3}"#).unwrap();
        assert_eq!(out, br#"{"z":1,"a":3}"#);
    }

    #[test]
    fn unchanged_or_unreadable_bodies_are_left_alone() {
        assert!(prune("$.missing", br#"{"a":1}"#).is_none());
        assert!(prune("$.a", b"not json").is_none());
        assert!(prune("$.a[", br#"{"a":1}"#).is_none());
        assert!(prune("$", br#"{"a":1}"#).is_none());
    }
}
