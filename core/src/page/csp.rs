const SCRIPT: [&str; 3] = ["script-src-elem", "script-src", "default-src"];
const STYLE: [&str; 3] = ["style-src-elem", "style-src", "default-src"];

/// Lets inline `<script>` and `<style>` elements carrying `nonce` run under `value`,
/// a header or meta policy, without loosening it for anything else.
pub fn allow(value: &str, nonce: &str) -> String {
    let token = format!("'nonce-{nonce}'");
    let policies: Vec<String> = value
        .split(',')
        .map(|policy| allow_in_policy(policy, &token))
        .collect();
    policies.join(",")
}

fn allow_in_policy(policy: &str, token: &str) -> String {
    let mut directives: Vec<String> = policy.split(';').map(str::to_owned).collect();
    for fallback in [SCRIPT, STYLE] {
        let governing = fallback.iter().find_map(|wanted| {
            directives.iter().position(|d| {
                let name = d.split_ascii_whitespace().next();
                name.is_some_and(|n| n.eq_ignore_ascii_case(wanted))
            })
        });
        if let Some(i) = governing {
            directives[i] = with_token(&directives[i], token);
        }
    }
    directives.join(";")
}

fn with_token(directive: &str, token: &str) -> String {
    let mut words = directive.split_ascii_whitespace();
    let name = words.next().unwrap_or_default();
    let sources: Vec<&str> = words.collect();
    let has = |wanted: &str| sources.iter().any(|s| s.eq_ignore_ascii_case(wanted));
    let restricted = sources.iter().any(|s| {
        let s = s.to_ascii_lowercase();
        ["'nonce-", "'sha256-", "'sha384-", "'sha512-"]
            .iter()
            .any(|p| s.starts_with(p))
    }) || has("'strict-dynamic'");
    // Adding a nonce switches 'unsafe-inline' off, which would break the page's own scripts.
    if sources.contains(&token) || has("'unsafe-inline'") && !restricted {
        return directive.to_owned();
    }
    let kept: Vec<&str> = sources
        .into_iter()
        .filter(|s| !s.eq_ignore_ascii_case("'none'"))
        .chain([token])
        .collect();
    let lead = if directive.starts_with(' ') { " " } else { "" };
    format!("{lead}{name} {}", kept.join(" "))
}

#[cfg(test)]
mod tests {
    use super::allow;

    #[test]
    fn adds_a_nonce_to_the_governing_directives() {
        assert_eq!(
            allow("script-src 'self'; style-src 'self'; img-src *", "n"),
            "script-src 'self' 'nonce-n'; style-src 'self' 'nonce-n'; img-src *"
        );
        assert_eq!(allow("default-src 'none'", "n"), "default-src 'nonce-n'");
        assert_eq!(
            allow("default-src 'self'; script-src-elem https://cdn.test", "n"),
            "default-src 'self' 'nonce-n'; script-src-elem https://cdn.test 'nonce-n'"
        );
    }

    #[test]
    fn leaves_policies_that_already_allow_inline() {
        let policy = "script-src 'self' 'unsafe-inline'; style-src 'unsafe-inline'";
        assert_eq!(allow(policy, "n"), policy);
        assert_eq!(allow("img-src 'self'", "n"), "img-src 'self'");
    }

    #[test]
    fn unsafe_inline_next_to_a_hash_is_already_off() {
        assert_eq!(
            allow("script-src 'unsafe-inline' 'sha256-abc'", "n"),
            "script-src 'unsafe-inline' 'sha256-abc' 'nonce-n'"
        );
    }

    #[test]
    fn patches_every_policy_in_a_combined_header() {
        assert_eq!(
            allow("script-src 'self', script-src https:", "n"),
            "script-src 'self' 'nonce-n', script-src https: 'nonce-n'"
        );
    }
}
