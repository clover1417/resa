use resa_core::engine::{Builder, Engine, Request, destination};

fn compile(lines: &[&str]) -> Engine {
    let mut builder = Builder::new();
    let list = builder.source("test", false);
    for line in lines {
        builder.add(line, list);
    }
    builder.finish()
}

fn script(url: &str) -> Request<'_> {
    Request {
        url,
        source: "lesson.example",
        method: "GET",
        kind: destination("script"),
        activated: false,
        third: Some(true),
        response: None,
    }
}

#[test]
fn escaped_path_with_port_and_site_specific_exception() {
    let f = compile(&[
        "||cdn.example/player.js$script",
        "@@||cdn.example/player.js$script,domain=lesson.example",
    ]);
    let mut q = script("https://cdn.example:8443/%70layer.js");
    assert!(!f.decide(&q).blocked);
    q.source = "other.example";
    assert!(f.decide(&q).blocked);
    q.kind = destination("iframe");
    assert!(!f.decide(&q).blocked);
}

#[test]
fn navigation_and_important_rules() {
    let f = compile(&[
        "||demo.example^",
        "||ads.example^$document,important",
        "@@||ads.example^",
    ]);
    let mut q = script("https://demo.example/");
    q.kind = destination("document");
    q.activated = true;
    assert!(!f.decide(&q).blocked);
    q.url = "https://ads.example/";
    assert!(f.decide(&q).blocked);
}

#[test]
fn temporary_allow_skips_only_the_rule_shown_on_the_block_page() {
    for (rule, other) in [
        ("/player.js$document", "/player.js$script"),
        (
            "$document,domain=lesson.example",
            "$script,domain=lesson.example",
        ),
        (r"/player\.js$/$document", r"/player\.js$/$script"),
    ] {
        let f = compile(&[rule, other]);
        let mut q = script("https://cdn.example/player.js");
        q.kind = destination("document");
        let d = f.decide(&q);
        assert!(d.blocked);
        let allowed = [f.raw(d.ids[0]).to_owned()].into();
        assert!(!f.decide_except(&q, &allowed).blocked, "{rule}");
        q.kind = destination("script");
        assert!(f.decide_except(&q, &allowed).blocked, "{other}");
    }
}

#[test]
fn header_rules_wait_for_the_response_and_check_every_value() {
    let rule = r"||cdn.example^$script,match-case,header=Set-Cookie:/^ad=/";
    let f = compile(&[rule, "@@||cdn.example/keep.js$header=x-approved"]);
    let mut q = script("https://cdn.example/player.js");
    assert!(!f.decide(&q).blocked);
    let mut headers = hyper::HeaderMap::new();
    headers.append("set-cookie", "theme=dark".parse().unwrap());
    q.response = Some(&headers);
    assert!(!f.decide(&q).blocked);
    let mut extra = headers.clone();
    extra.append("set-cookie", "ad=1".parse().unwrap());
    extra.append("x-approved", "yes".parse().unwrap());
    q.response = Some(&extra);
    let d = f.decide(&q);
    assert!(d.blocked);
    assert_eq!(f.raw(d.ids[0]), rule);
    assert!(!f.decide_except(&q, &[rule.to_owned()].into()).blocked);
    q.url = "https://cdn.example/keep.js";
    assert!(!f.decide(&q).blocked);
}

#[test]
fn header_blocks_and_header_removals_are_distinct() {
    let f = compile(&[
        "||cdn.example^$header=x-source:ad",
        "||cdn.example^$header=x-source:stats,removeheader=x-id",
    ]);
    let mut q = script("https://cdn.example/player.js");
    let mut headers = hyper::HeaderMap::new();
    headers.insert("x-source", "ad".parse().unwrap());
    q.response = Some(&headers);
    assert!(f.decide(&q).blocked);
    let mut stats = hyper::HeaderMap::new();
    stats.insert("x-source", "stats".parse().unwrap());
    q.response = Some(&stats);
    let d = f.decide(&q);
    assert!(!d.blocked);
    assert_eq!(d.actions, ["removeheader=x-id"]);
}

#[test]
fn query_cleanup_preserves_escaped_values_and_port() {
    let f = compile(&["$removeparam=fbclid"]);
    let q = script("https://media.example:8888/ad?fbclid=42&x=a%2Bb&x=hello+world");
    let d = f.decide(&q);
    assert_eq!(
        d.redirect,
        "https://media.example:8888/ad?x=a%2Bb&x=hello+world"
    );
    assert!(f.decide(&script(&d.redirect)).redirect.is_empty());
}

#[test]
fn query_cleanup_only_changes_the_selected_fields() {
    let f = compile(&["$removeparam=utm_source", "$removeparam=/^id=ad$/"]);
    let q =
        script("https://example.org:8080/?z=%2f&%75tm_source=1&id=keep&flag&a=b%20c&id=ad&z=a+b");
    let d = f.decide(&q);
    assert_eq!(
        d.redirect,
        "https://example.org:8080/?z=%2f&id=keep&flag&a=b%20c&z=a+b"
    );
    assert_eq!(d.ids.len(), 2);
    assert!(f.decide(&script(&d.redirect)).redirect.is_empty());
}

#[test]
fn blanket_parameter_exception_spares_named_and_regex_rules_only() {
    let f = compile(&[
        "$removeparam=utm_source",
        "$removeparam=/^ad_/",
        "$removeparam=forced,important",
        "||example.org/player.js$script",
        "@@||example.org^$removeparam",
    ]);
    assert_eq!(
        f.decide(&script(
            "https://example.org/?utm_source=1&ad_id=2&forced=3"
        ))
        .redirect,
        "https://example.org/?utm_source=1&ad_id=2"
    );
    assert!(f.decide(&script("https://example.org/player.js")).blocked);
}

#[test]
fn domain_rules_allow_specific_exclusions_in_any_order() {
    for domains in ["shop.*|~support.shop.*", "~support.shop.*|shop.*"] {
        let f = compile(&[&format!("||cdn.example^$script,domain={domains}")]);
        let mut q = script("https://cdn.example/player.js");
        for (source, blocked) in [
            ("shop.co.uk", true),
            ("news.shop.co.uk", true),
            ("support.shop.co.uk", false),
            ("de.support.shop.net", false),
            ("shop.example.com", false),
        ] {
            q.source = source;
            assert_eq!(f.decide(&q).blocked, blocked, "{domains} on {source}");
        }
    }
}

#[test]
fn badfilter_applies_across_lists_in_either_order() {
    let mut b = Builder::new();
    let user = b.source("My rules", true);
    let list = b.source("Subscription", false);
    b.add("||cdn.example^$script,badfilter,important", user);
    b.add("||cdn.example^$script,important", list);
    b.add("||cdn.example^$image", list);
    b.add("||ads.example^", list);
    b.add("||ads.example^$badfilter", user);
    b.add("||ads.example^", user);
    b.add("||other.example^", list);
    b.add("@@||other.example^", list);
    b.add("@@||other.example^$badfilter", user);
    let f = b.finish();
    let mut q = script("https://cdn.example/player.js");
    assert!(!f.decide(&q).blocked);
    assert!(!f.decide(&script("https://ads.example/")).blocked);
    assert!(f.decide(&script("https://other.example/")).blocked);
    q.kind = destination("image");
    let d = f.decide(&q);
    assert!(d.blocked);
    assert_eq!(f.raw(d.ids[0]), "||cdn.example^$image");
    assert_eq!(f.describe(&d.ids)[0]["filterName"], "Subscription");
}

#[test]
fn badfilter_covers_page_exceptions_and_parameter_indexes() {
    let f = compile(&[
        "##.banner",
        "@@||example.org^$generichide",
        "@@||example.org^$badfilter,generichide",
        "$removeparam=utm_source",
        "$removeparam=utm_source,badfilter",
        r"$removeparam=/^id=a\,b$/",
        r"$removeparam=/^id=a\,b$/,badfilter",
        r"/player\.js$/$script",
        r"/player\.js$/$script,badfilter",
    ]);
    assert!(
        f.additions("https://example.org/", "example.org")
            .generic_hiding
    );
    assert!(
        f.decide(&script("https://example.org/?utm_source=1&id=a,b"))
            .redirect
            .is_empty()
    );
    assert!(!f.decide(&script("https://example.org/player.js")).blocked);
}

#[test]
fn badfilter_only_disables_shared_positive_domains() {
    let f = compile(&[
        "||cdn.example^$script,domain=shop.co.uk|lesson.example|news.com",
        "||cdn.example^$script,domain=shop.*|news.com,badfilter",
        "||cdn.example^$script,domain=lesson.example|~example.com,badfilter",
        "||ads.example^$script,domain=shop.co.uk|lesson.example|news.com",
    ]);
    let mut q = script("https://cdn.example/file.js");
    assert!(f.decide(&q).blocked);
    for source in ["news.com", "uk.shop.co.uk"] {
        q.source = source;
        assert!(!f.decide(&q).blocked, "{source}");
    }
    q.url = "https://ads.example/file.js";
    assert!(f.decide(&q).blocked);
}

#[test]
fn pattern_types_and_duplicates() {
    let f = compile(&[
        "/ad^",
        "/ad^",
        r"/banner[0-9]+\.js/",
        "||cdn.example/*.mp4$media",
    ]);
    let d = f.decide(&script("https://other.example/ad?id=1"));
    assert!(d.blocked);
    assert_eq!(d.ids.len(), 1);
    assert!(
        f.decide(&script("https://other.example/banner22.js"))
            .blocked
    );
    let mut video = script("https://cdn.example/movie.mp4");
    assert!(!f.decide(&video).blocked);
    video.kind = destination("video");
    assert!(f.decide(&video).blocked);
}

#[test]
fn page_exceptions_do_not_allow_requests() {
    let f = compile(&[
        "||cdn.example/player.js$script",
        "@@||cdn.example^$elemhide",
        "@@||cdn.example^$generichide",
        "@@||cdn.example^$jsinject",
    ]);
    assert!(f.decide(&script("https://cdn.example/player.js")).blocked);
}

#[test]
fn page_exceptions_apply_to_their_documents() {
    let mut builder = Builder::new();
    let list = builder.source("test", true);
    for line in [
        "example.com##.banner",
        "example.com#%#window.marker = 1",
        "@@||example.com/plain^$elemhide",
        "@@||example.com/static^$jsinject",
        "@@||example.com/all^$document",
        "@@||example.com/clean^$document,removeparam=utm_source",
    ] {
        builder.add(line, list);
    }
    let f = builder.finish();
    let at = |path: &str| f.additions(&format!("https://example.com/{path}"), "example.com");
    assert!(!at("").style.is_empty() && !at("").scripts.is_empty());
    assert!(at("plain").style.is_empty() && !at("plain").scripts.is_empty());
    assert!(!at("static").style.is_empty() && at("static").scripts.is_empty());
    assert!(at("all").is_empty());
    assert!(!at("clean").style.is_empty() && !at("clean").scripts.is_empty());
}

#[test]
fn a_trusted_copy_of_a_page_rule_still_applies() {
    let mut builder = Builder::new();
    let line = "example.com#%#window.marker = 1";
    let untrusted = builder.source("untrusted", false);
    builder.add(line, untrusted);
    let trusted = builder.source("trusted", true);
    builder.add(line, trusted);
    let f = builder.finish();
    assert_eq!(
        f.additions("https://example.com/", "example.com")
            .scripts
            .len(),
        1
    );
}
