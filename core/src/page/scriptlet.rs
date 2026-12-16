//! Argument lists of `//scriptlet(...)` and `+js(...)` rules.
//!
//! Both syntaxes escape only their own delimiter. Every other backslash is literal,
//! which regex arguments like `/\d+/` depend on.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Syntax {
    AdGuard,
    Ublock,
}

/// The arguments as a JavaScript argument list. Equal calls produce equal text in
/// both syntaxes, which is what exception rules match on.
pub fn arguments(body: &str, syntax: Syntax, trusted: bool) -> Option<String> {
    let args = match syntax {
        Syntax::AdGuard => adguard(body)?,
        Syntax::Ublock => ublock(body),
    };
    if !trusted && args.first()?.starts_with("trusted-") {
        return None;
    }
    let encoded: Vec<String> = args
        .into_iter()
        .map(|arg| serde_json::Value::String(arg).to_string())
        .collect();
    // A literal </script> in an argument would end the injected element.
    (!encoded.is_empty()).then(|| encoded.join(",").replace('<', "\\u003c"))
}

fn find_unescaped(s: &str, delimiter: char) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if c == delimiter && !escaped {
            return Some(i);
        }
        escaped = c == '\\' && !escaped;
    }
    None
}

fn unescape(s: &str, delimiter: char) -> String {
    let mut out = String::with_capacity(s.len());
    let mut escaped = false;
    for c in s.chars() {
        if c == delimiter && escaped {
            out.pop();
        }
        out.push(c);
        escaped = c == '\\' && !escaped;
    }
    out
}

fn blank(c: char) -> bool {
    matches!(c, ' ' | '\t')
}

fn adguard(body: &str) -> Option<Vec<String>> {
    let mut args = Vec::new();
    let mut rest = body.trim_start_matches(blank);
    let style = rest.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    loop {
        let inner = rest.strip_prefix(style)?;
        let end = find_unescaped(inner, style)?;
        args.push(unescape(&inner[..end], style));
        rest = inner[end + 1..].trim_start_matches(blank);
        if rest.is_empty() {
            return Some(args);
        }
        rest = rest.strip_prefix(',')?.trim_start_matches(blank);
    }
}

fn ublock(body: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut rest = body;
    while !rest.is_empty() {
        rest = rest.trim_start_matches(blank);
        if rest.is_empty() {
            if !args.is_empty() {
                args.push(String::new())
            }
            break;
        }
        if let Some((arg, tail)) = quoted(rest) {
            args.push(arg);
            rest = tail;
            continue;
        }
        let (arg, tail) = match find_unescaped(rest, ',') {
            Some(end) => (&rest[..end], &rest[end + 1..]),
            None => (rest, ""),
        };
        args.push(unescape(arg.trim_end_matches(blank), ','));
        rest = tail;
    }
    args
}

/// A leading quote only counts when its closing quote ends the argument.
fn quoted(s: &str) -> Option<(String, &str)> {
    let style = s.chars().next().filter(|c| matches!(c, '\'' | '"' | '`'))?;
    let inner = &s[1..];
    let end = find_unescaped(inner, style)?;
    let after = inner[end + 1..].trim_start_matches(blank);
    let tail = match after.strip_prefix(',') {
        Some(tail) => tail,
        None if after.is_empty() => after,
        None => return None,
    };
    Some((unescape(&inner[..end], style), tail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adguard_arguments() {
        let parse = |s| adguard(s);
        assert_eq!(
            parse("'set-constant', 'a.b', 'true'").unwrap(),
            ["set-constant", "a.b", "true"]
        );
        assert_eq!(
            parse(r#""remove-node-text", "script", "a\"b""#).unwrap(),
            ["remove-node-text", "script", r#"a"b"#]
        );
        assert_eq!(
            parse(r"'abort', '/uniqueId[\s\S]*?Iframe/'").unwrap(),
            ["abort", r"/uniqueId[\s\S]*?Iframe/"]
        );
        assert!(parse("'unclosed").is_none());
        assert!(parse("bare").is_none());
    }

    #[test]
    fn ublock_arguments() {
        assert_eq!(ublock("aopr, ads.enabled"), ["aopr", "ads.enabled"]);
        assert_eq!(ublock(r"nostif, a\,b, 100"), ["nostif", "a,b", "100"]);
        assert_eq!(ublock("rmnt, script, 'x, y'"), ["rmnt", "script", "x, y"]);
        assert_eq!(ublock("a, "), ["a", ""]);
        assert_eq!(ublock("a,"), ["a"]);
        assert_eq!(ublock("'a' b, c"), ["'a' b", "c"]);
    }

    #[test]
    fn both_syntaxes_compare_equal() {
        assert_eq!(
            arguments("'set-constant', 'x', '1'", Syntax::AdGuard, false),
            arguments("set-constant, x, 1", Syntax::Ublock, false)
        );
    }

    #[test]
    fn trusted_scriptlets_need_a_trusted_list() {
        let body = "'trusted-set-constant', 'x', '1'";
        assert!(arguments(body, Syntax::AdGuard, false).is_none());
        assert!(arguments(body, Syntax::AdGuard, true).is_some());
    }

    #[test]
    fn arguments_cannot_close_the_script_element() {
        let out = arguments("x, </script><script>alert(1)", Syntax::Ublock, false).unwrap();
        assert!(!out.contains('<'));
    }
}
