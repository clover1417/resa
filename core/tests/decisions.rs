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
