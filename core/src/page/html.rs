use super::csp;

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(needle))
}

fn opens(tag: &[u8], name: &[u8]) -> bool {
    tag.len() > name.len()
        && tag[..name.len()].eq_ignore_ascii_case(name)
        && matches!(
            tag[name.len()],
            b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n' | 0x0c
        )
}

/// Where injected tags go: ahead of the first script, so they run before the page's
/// own code, or ahead of `</head>` or `<body>` in a page without one. `None` means
/// that point hasn't arrived yet.
pub fn insertion_point(html: &[u8]) -> Option<usize> {
    let mut at = 0;
    while let Some(offset) = html[at..].iter().position(|&b| b == b'<') {
        at += offset;
        let tag = &html[at + 1..];
        if tag.starts_with(b"!--") {
            at += find(&html[at..], b"-->")? + 3;
        } else if [&b"script"[..], b"/head", b"body"]
            .iter()
            .any(|name| opens(tag, name))
        {
            return Some(at);
        } else {
            at += 1;
        }
    }
    None
}

/// Inserts `tags` at `at`. A `<meta>` policy above that point applies to them, so it
/// gets the nonce too. Policies further down don't.
pub fn inject(html: &[u8], at: usize, tags: &str, nonce: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(html.len() + tags.len() + 64);
    let mut copied = 0;
    let mut cursor = 0;
    while let Some(offset) = find(&html[cursor..at], b"<meta") {
        let start = cursor + offset;
        let end = start + tag_length(&html[start..at]);
        if let Some(content) = policy_range(&html[start..end]) {
            let (from, to) = (start + content.start, start + content.end);
            if let Ok(policy) = std::str::from_utf8(&html[from..to]) {
                out.extend_from_slice(&html[copied..from]);
                out.extend_from_slice(csp::allow(policy, nonce).as_bytes());
                copied = to;
            }
        }
        cursor = end;
    }
    out.extend_from_slice(&html[copied..at]);
    out.extend_from_slice(tags.as_bytes());
    out.extend_from_slice(&html[at..]);
    out
}

fn tag_length(html: &[u8]) -> usize {
    let mut quote = None;
    for (i, &b) in html.iter().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if matches!(b, b'"' | b'\'') => quote = Some(b),
            None if b == b'>' => return i + 1,
            None => {}
        }
    }
    html.len()
}

/// The span of the `content` value, if this tag is a Content-Security-Policy meta.
fn policy_range(tag: &[u8]) -> Option<std::ops::Range<usize>> {
    let mut is_policy = false;
    let mut content = None;
    let mut i = b"<meta".len();
    while i < tag.len() {
        while i < tag.len() && (tag[i].is_ascii_whitespace() || tag[i] == b'/') {
            i += 1
        }
        let name_start = i;
        while i < tag.len() && !tag[i].is_ascii_whitespace() && !b"=>/".contains(&tag[i]) {
            i += 1
        }
        let name = &tag[name_start..i];
        if name.is_empty() {
            break;
        }
        while i < tag.len() && tag[i].is_ascii_whitespace() {
            i += 1
        }
        if tag.get(i) != Some(&b'=') {
            continue;
        }
        i += 1;
        while i < tag.len() && tag[i].is_ascii_whitespace() {
            i += 1
        }
        let value = match tag.get(i) {
            Some(&q @ (b'"' | b'\'')) => {
                let start = i + 1;
                let end = start + tag[start..].iter().position(|&b| b == q)?;
                i = end + 1;
                start..end
            }
            _ => {
                let start = i;
                while i < tag.len() && !tag[i].is_ascii_whitespace() && tag[i] != b'>' {
                    i += 1
                }
                start..i
            }
        };
        if name.eq_ignore_ascii_case(b"http-equiv") {
            is_policy = tag[value].eq_ignore_ascii_case(b"content-security-policy");
        } else if name.eq_ignore_ascii_case(b"content") {
            content = Some(value);
        }
    }
    content.filter(|_| is_policy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(html: &str) -> String {
        let at = insertion_point(html.as_bytes()).unwrap();
        String::from_utf8(inject(html.as_bytes(), at, "[X]", "n")).unwrap()
    }

    #[test]
    fn goes_ahead_of_the_first_script() {
        assert_eq!(
            run("<head><meta charset=utf-8><SCRIPT src=a></SCRIPT></head>"),
            "<head><meta charset=utf-8>[X]<SCRIPT src=a></SCRIPT></head>"
        );
    }

    #[test]
    fn falls_back_to_the_end_of_head_or_the_body() {
        assert_eq!(
            run("<head><title>a</title></head>"),
            "<head><title>a</title>[X]</head>"
        );
        assert_eq!(run("<body class=x>hi"), "[X]<body class=x>hi");
    }

    #[test]
    fn ignores_tags_inside_comments() {
        assert_eq!(
            run("<head><!-- <script> --><script></script>"),
            "<head><!-- <script> -->[X]<script></script>"
        );
    }

    #[test]
    fn waits_for_more_input() {
        assert_eq!(insertion_point(b"<head><title>a</title><scr"), None);
        assert_eq!(insertion_point(b"<head><!-- <script>"), None);
    }

    #[test]
    fn patches_a_meta_policy_above_the_insertion_point() {
        assert_eq!(
            run(
                r#"<head><meta http-equiv="Content-Security-Policy" content="script-src 'self'"><script>"#
            ),
            r#"<head><meta http-equiv="Content-Security-Policy" content="script-src 'self' 'nonce-n'">[X]<script>"#
        );
        assert_eq!(
            run(r#"<meta content="script-src 'self'" name=other><script>"#),
            r#"<meta content="script-src 'self'" name=other>[X]<script>"#
        );
    }
}
