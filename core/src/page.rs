//! Rules that change a page instead of a request: element hiding, scriptlets,
//! extended CSS, and the CSS and JavaScript that trusted lists may add.

pub mod csp;
pub mod html;
mod scriptlet;

use crate::hosts::Scoped;
use regex::Regex;
use scriptlet::Syntax;
use std::sync::LazyLock;

const SCRIPTLETS: &str = include_str!("../../internal/asset/scriptlet/bundle.js");
const EXTENDED_CSS: &str = include_str!("../../internal/asset/extendedcss/bundle.js");

#[derive(Clone, Copy)]
enum Kind {
    Scriptlet(Syntax),
    Script,
    Style,
    Extended,
    Hide,
}

const MARKERS: [(&str, Kind, bool); 12] = [
    ("#@%#//scriptlet(", Kind::Scriptlet(Syntax::AdGuard), true),
    ("#%#//scriptlet(", Kind::Scriptlet(Syntax::AdGuard), false),
    ("#@#+js(", Kind::Scriptlet(Syntax::Ublock), true),
    ("##+js(", Kind::Scriptlet(Syntax::Ublock), false),
    ("#@%#", Kind::Script, true),
    ("#%#", Kind::Script, false),
    ("#@$#", Kind::Style, true),
    ("#$#", Kind::Style, false),
    ("#@?#", Kind::Extended, true),
    ("#?#", Kind::Extended, false),
    ("#@#", Kind::Hide, true),
    ("##", Kind::Hide, false),
];

fn classify(line: &str) -> Option<(&str, Kind, bool, &str)> {
    let (hosts, rest) = line.split_at(line.find('#')?);
    if !hosts
        .chars()
        .all(|c| c.is_alphanumeric() || ".-_*~,".contains(c))
    {
        return None;
    }
    let (marker, kind, exception) = MARKERS.into_iter().find(|m| rest.starts_with(m.0))?;
    Some((hosts, kind, exception, &rest[marker.len()..]))
}

fn needs_extended_css(selector: &str) -> bool {
    static PSEUDO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r":(?:has-text|contains|matches-attr|matches-css(?:-before|-after)?|matches-media|matches-path|matches-prop(?:erty)?|min-text-length|others|upward|xpath|nth-ancestor|watch-attr|remove|style|-abp-(?:contains|has))").unwrap()
    });
    PSEUDO.is_match(selector)
}

/// A bare element with banner dimensions can also be a podcast player or a code demo.
fn hides_any_embed(selector: &str) -> bool {
    static EMBED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)^(?:iframe|frame|video|audio|object|embed)(?:\[\s*(?:width|height)\s*=\s*(?:"[0-9]+%?"|'[0-9]+%?'|[0-9]+%?)\s*\])*(?::not\([^()]+\))*$"#).unwrap()
    });
    EMBED.is_match(selector)
}

fn safe_selector(selector: &str) -> bool {
    !selector.is_empty()
        && !selector.starts_with(|c: char| c.is_whitespace() || matches!(c, '+' | '^'))
        && !selector.starts_with("##")
        && !selector.contains(['<', '{', '}', '@', '\\'])
        && !selector.contains("/*")
}

/// What exception rules like `$elemhide` and `$jsinject` switch off for one page.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Exempt {
    pub hiding: bool,
    pub generic_hiding: bool,
    pub scripts: bool,
}

#[derive(Default, Debug)]
pub struct Additions {
    pub scripts: Vec<String>,
    pub style: String,
    pub generic_hiding: bool,
}

impl Additions {
    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty() && self.style.is_empty() && !self.generic_hiding
    }

    pub fn tags(&self, stylesheet: &str, nonce: &str) -> String {
        let mut out = String::new();
        if self.generic_hiding {
            out += &format!(r#"<link rel="stylesheet" nonce="{nonce}" href="{stylesheet}">"#);
        }
        if !self.style.is_empty() {
            let style = self.style.replace("</", "<\\/");
            out += &format!(r#"<style nonce="{nonce}">{style}</style>"#);
        }
        for script in &self.scripts {
            let script = script.replace("</script", "<\\/script");
            out += &format!(r#"<script nonce="{nonce}">{script}</script>"#);
        }
        out
    }
}

/// The library inserts a `<style>` of its own, which needs this script's nonce to
/// get past the page's CSP.
fn extended_script(rules: &str) -> String {
    format!(
        "(()=>{{{EXTENDED_CSS}
const nonce = document.currentScript.nonce, create = document.createElement;
document.createElement = function (tag, options) {{
    const element = create.call(this, tag, options);
    if (tag === 'style') element.nonce = nonce;
    return element;
}};
try {{ extendedCSS({rules}) }} finally {{ document.createElement = create }}
}})();"
    )
}

fn hide(selectors: &[&str]) -> String {
    selectors
        .iter()
        .map(|s| format!("{s}{{display:none!important}}\n"))
        .collect()
}

#[derive(Default)]
pub struct Rules {
    hiding: Scoped,
    extended: Scoped,
    styles: Scoped,
    scriptlets: Scoped,
    scripts: Scoped,
}

impl Rules {
    /// Takes the line if it is a page rule, including one this list isn't allowed
    /// to add. Returns false for network rules.
    pub fn add(&mut self, line: &str, trusted: bool) -> bool {
        let Some((hosts, kind, exception, body)) = classify(line) else {
            return false;
        };
        let store = match kind {
            Kind::Scriptlet(syntax) => {
                let arguments = body
                    .strip_suffix(')')
                    .and_then(|b| scriptlet::arguments(b, syntax, trusted || exception));
                if let Some(arguments) = arguments {
                    self.scriptlets.add(hosts, &arguments, exception)
                }
                return true;
            }
            Kind::Script | Kind::Style if !(trusted || exception) => return true,
            Kind::Script => &mut self.scripts,
            Kind::Style => &mut self.styles,
            Kind::Extended => &mut self.extended,
            Kind::Hide if needs_extended_css(body) => &mut self.extended,
            Kind::Hide if !safe_selector(body) => return true,
            Kind::Hide if hosts.is_empty() && !exception && hides_any_embed(body) => return true,
            Kind::Hide => &mut self.hiding,
        };
        let generic_extended = matches!(kind, Kind::Extended) || needs_extended_css(body);
        if hosts.is_empty() && !exception && generic_extended {
            return true;
        }
        if !body.is_empty() {
            store.add(hosts, body, exception);
        }
        true
    }

    pub fn additions(&self, host: &str, exempt: Exempt) -> Additions {
        let mut out = Additions::default();
        if !exempt.scripts {
            let calls: String = self
                .scriptlets
                .all(host)
                .into_iter()
                .map(|args| format!("try{{scriptlet({args})}}catch(e){{console.error(e)}}"))
                .collect();
            if !calls.is_empty() {
                out.scripts
                    .push(format!("(()=>{{{SCRIPTLETS}\n{calls}}})();"));
            }
            for code in self.scripts.all(host) {
                out.scripts.push(format!("(function(){{{code}\n}})();"));
            }
        }
        if !exempt.hiding {
            let extended = self.extended.specific(host);
            if !extended.is_empty() {
                let rules = serde_json::Value::String(extended.join("\n"))
                    .to_string()
                    .replace('<', "\\u003c");
                out.scripts.push(extended_script(&rules));
            }
            let generic = !exempt.generic_hiding;
            out.generic_hiding = generic && self.hiding.has_generic();
            out.style = hide(&self.hiding.specific(host));
            for css in self.styles.all(host) {
                out.style += css;
                out.style.push('\n');
            }
        }
        out
    }

    pub fn generic_css(&self, host: &str) -> String {
        hide(&self.hiding.generic(host))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(trusted: bool, lines: &[&str]) -> Rules {
        let mut rules = Rules::default();
        for line in lines {
            assert!(rules.add(line, trusted), "not taken: {line}");
        }
        rules
    }

    #[test]
    fn network_rules_are_left_alone() {
        let mut rules = Rules::default();
        for line in [
            "||example.com^",
            "||example.com/#section",
            "0.0.0.0 ads.example # comment",
            "@@||example.com^$elemhide",
        ] {
            assert!(!rules.add(line, true), "taken: {line}");
        }
    }

    #[test]
    fn scriptlets_and_their_exceptions() {
        let rules = rules(
            false,
            &[
                "example.com#%#//scriptlet('set-constant', 'ads', 'false')",
                "example.com##+js(aopr, detector)",
                "safe.example.com#@%#//scriptlet('aopr', 'detector')",
            ],
        );
        let page = rules.additions("example.com", Exempt::default());
        assert!(page.scripts[0].contains(r#"scriptlet("set-constant","ads","false")"#));
        assert!(page.scripts[0].contains(r#"scriptlet("aopr","detector")"#));
        let safe = rules.additions("safe.example.com", Exempt::default());
        assert!(!safe.scripts[0].contains(r#"scriptlet("aopr","detector")"#));
        assert!(rules.additions("other.test", Exempt::default()).is_empty());
    }

    #[test]
    fn only_trusted_lists_add_code_and_styles() {
        let lines = [
            "example.com#%#window.marker = 1",
            "example.com#$#.ad { height: 0 !important }",
        ];
        assert!(
            rules(false, &lines)
                .additions("example.com", Exempt::default())
                .is_empty()
        );
        let page = rules(true, &lines).additions("example.com", Exempt::default());
        assert_eq!(page.scripts, ["(function(){window.marker = 1\n})();"]);
        assert_eq!(page.style, ".ad { height: 0 !important }\n");
    }

    #[test]
    fn hiding_splits_into_generic_and_specific() {
        let rules = rules(
            false,
            &[
                "##.sponsor",
                "example.com##.banner",
                "quiet.test#@#.sponsor",
                r#"##iframe[width="300"]"#,
            ],
        );
        let page = rules.additions("example.com", Exempt::default());
        assert!(page.generic_hiding);
        assert_eq!(page.style, ".banner{display:none!important}\n");
        assert_eq!(
            rules.generic_css("example.com"),
            ".sponsor{display:none!important}\n"
        );
        assert_eq!(rules.generic_css("quiet.test"), "");
    }

    #[test]
    fn extended_selectors_load_the_library() {
        let rules = rules(
            false,
            &[
                "example.com#?#.card:has(.ad)",
                "example.com##.row:has-text(Sponsored)",
            ],
        );
        let page = rules.additions("example.com", Exempt::default());
        assert!(
            page.scripts[0].contains(r#"extendedCSS(".card:has(.ad)\n.row:has-text(Sponsored)")"#)
        );
        assert!(page.style.is_empty());
    }

    #[test]
    fn exemptions() {
        let rules = rules(
            true,
            &["##.sponsor", "example.com##.banner", "example.com#%#go()"],
        );
        let exempt = |e| rules.additions("example.com", e);
        let no_scripts = exempt(Exempt {
            scripts: true,
            ..Default::default()
        });
        assert!(no_scripts.scripts.is_empty() && !no_scripts.style.is_empty());
        let no_hiding = exempt(Exempt {
            hiding: true,
            ..Default::default()
        });
        assert!(no_hiding.style.is_empty() && !no_hiding.generic_hiding);
        let no_generic = exempt(Exempt {
            generic_hiding: true,
            ..Default::default()
        });
        assert!(!no_generic.style.is_empty() && !no_generic.generic_hiding);
    }

    #[test]
    fn injected_code_stays_inside_its_element() {
        let rules = rules(true, &[r#"example.com#%#x = "</script><b>""#]);
        let tags = rules
            .additions("example.com", Exempt::default())
            .tags("/hide.css", "n");
        assert_eq!(tags.matches("</script").count(), 1);
    }
}
