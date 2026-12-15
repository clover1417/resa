use resa_core::engine::{Builder, Engine, Request, destination};

fn compile(lines: &[&str]) -> Engine {
    let mut builder = Builder::new();
    let list = builder.source("test");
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
