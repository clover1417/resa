use crate::system;
pub use crate::system::{cache, data, dir, socket};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use url::Url;

pub const EXAMPLE: &str = include_str!("../resa.conf");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULTS: &str = include_str!("../../internal/config/default-config.json");

pub fn file() -> PathBuf {
    dir().join("resa.conf")
}

pub fn save(path: &Path, buf: &[u8]) -> Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = system::private_file()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let res = (|| {
        file.write_all(buf)?;
        file.sync_all()?;
        fs::rename(&temp, path)
    })();
    if res.is_err() {
        let _ = fs::remove_file(temp);
    }
    Ok(res?)
}

pub(crate) fn validate_profile(cfg: &V) -> Result<()> {
    ensure!(
        cfg["filter"]["filterLists"]
            .as_array()
            .is_some_and(|lists| lists.iter().all(|list| list["url"].is_string())),
        "config.json: invalid filter lists"
    );
    for field in ["/proxy", "/proxy/routing", "/dns", "/certmanager"] {
        ensure!(
            cfg.pointer(field)
                .is_none_or(|v| v.is_null() || v.is_object()),
            "config.json: expected an object at {field}"
        );
    }
    for field in [
        "/filter/rules",
        "/proxy/ignoredHosts",
        "/proxy/routing/appPaths",
        "/dns/systemDomains",
    ] {
        ensure!(
            cfg.pointer(field).is_none_or(|v| v.is_null()
                || v.as_array()
                    .is_some_and(|items| items.iter().all(V::is_string))),
            "config.json: expected a list of strings at {field}"
        );
    }
    for key in ["port", "pacPort"] {
        let port = &cfg["proxy"][key];
        ensure!(
            port.is_null() || port.as_u64().is_some_and(|p| p <= 65535),
            "config.json: invalid {key}"
        );
    }
    Ok(())
}

/// Read an idle profile without running migrations or creating a new profile.
pub fn saved_lists() -> Result<V> {
    let base = serde_json::from_slice(&fs::read(dir().join("config.json"))?)?;
    validate_profile(&base)?;
    Ok(effective(&base, &read_conf()?)["filter"]["filterLists"].take())
}

pub fn load() -> Result<(V, bool)> {
    system::migrate()?;
    let path = dir().join("config.json");
    let fresh = !path.exists();
    let mut cfg: V = serde_json::from_str(&if fresh {
        DEFAULTS.into()
    } else {
        fs::read_to_string(&path)?
    })
    .map_err(|e| anyhow::anyhow!("config.json: invalid character or syntax: {e}"))?;
    validate_profile(&cfg)?;
    for (k, v) in [
        ("proxy", json!({})),
        ("dns", json!({})),
        ("certmanager", json!({})),
    ] {
        if cfg[k].is_null() {
            cfg[k] = v
        }
    }
    for (key, v) in [
        ("/filter/rules", json!([])),
        ("/proxy/port", json!(0)),
        ("/proxy/pacPort", json!(0)),
        ("/proxy/ignoredHosts", json!([])),
        ("/proxy/routing", json!({"mode":"blocklist","appPaths":[]})),
        ("/dns/server", json!("system")),
        ("/dns/systemDomains", json!([])),
        ("/dns/customURL", json!("")),
        ("/certmanager/caInstalled", json!(false)),
        ("/certmanager/keyStorage", json!("disk")),
    ] {
        let mut split = key.split('/').skip(1);
        let a = split.next().unwrap();
        let b = split.next().unwrap();
        if cfg[a][b].is_null() {
            cfg[a][b] = v
        }
    }
    if fresh {
        write(&cfg)?
    }
    Ok((cfg, fresh))
}

pub fn write(cfg: &V) -> Result<()> {
    save(&dir().join("config.json"), &serde_json::to_vec_pretty(cfg)?)
}

pub fn strings(v: &V) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(V::as_str)
}

pub fn list_url(text: &str) -> Result<Url> {
    let url = Url::parse(text).context("invalid filter list URL")?;
    ensure!(
        matches!(url.scheme(), "http" | "https") && url.host().is_some(),
        "expected HTTP or HTTPS filter list URL"
    );
    Ok(url)
}

fn normalize(v: &V, hosts: bool) -> Result<V> {
    ensure!(v.is_array(), "expected a list");
    let mut result = Vec::new();
    for item in v.as_array().unwrap() {
        let s = item.as_str().context("expected text")?.trim();
        let s = if hosts {
            s.trim_start_matches("*.").trim_matches('.').to_lowercase()
        } else {
            s.to_owned()
        };
        ensure!(
            !s.contains(['\r', '\n']) && (!hosts || !s.contains([' ', '/', '?', '#'])),
            "invalid value"
        );
        if !s.is_empty() && !result.contains(&s) {
            result.push(s)
        }
    }
    Ok(json!(result))
}

pub fn edit(cfg: &mut V, key: &str, v: &V) -> Result<()> {
    match key {
        "port" | "pac_port" => {
            ensure!(v.as_u64().is_some_and(|p| p <= 65535), "invalid port");
            cfg["proxy"][if key == "port" { "port" } else { "pacPort" }] = v.clone()
        }
        "dns" => {
            ensure!(
                matches!(
                    v.as_str(),
                    Some(
                        "system"
                            | "cloudflare"
                            | "opendns"
                            | "quad9"
                            | "quad9ecs"
                            | "google"
                            | "custom"
                    )
                ),
                "unknown DNS server"
            );
            cfg["dns"]["server"] = v.clone()
        }
        "custom_url" => {
            let s = v
                .as_str()
                .context("expected URL")?
                .trim()
                .trim_end_matches("{?dns}");
            ensure!(
                s.is_empty()
                    || Url::parse(s).is_ok_and(|x| x.scheme() == "https" && x.host().is_some()),
                "expected an HTTPS URL"
            );
            cfg["dns"]["customURL"] = json!(s)
        }
        "system_domains" => cfg["dns"]["systemDomains"] = normalize(v, true)?,
        "ignored_hosts" => cfg["proxy"]["ignoredHosts"] = normalize(v, true)?,
        "routing" => {
            ensure!(v == "allowlist" || v == "blocklist", "invalid routing");
            cfg["proxy"]["routing"]["mode"] = v.clone()
        }
        "apps" => cfg["proxy"]["routing"]["appPaths"] = normalize(v, false)?,
        "lists" => {
            let urls = normalize(v, false)?;
            let mut lists = Vec::new();
            for text in strings(&urls) {
                list_url(text)?;
                let mut entry = cfg["filter"]["filterLists"]
                    .as_array()
                    .and_then(|items| items.iter().find(|l| l["url"] == text))
                    .cloned()
                    .unwrap_or_else(|| json!({"url":text, "name":text, "type":"custom"}));
                entry["enabled"] = json!(true);
                lists.push(entry);
            }
            cfg["filter"]["filterLists"] = V::Array(lists)
        }
        "rules" => {
            ensure!(
                v.is_array() && strings(v).count() == v.as_array().unwrap().len(),
                "expected rules as strings"
            );
            cfg["filter"]["rules"] = v.clone()
        }
        "motion" => ensure!(v.is_boolean(), "expected boolean"),
        _ => bail!("unknown setting: {key}"),
    }
    Ok(())
}

pub fn read_conf() -> Result<V> {
    if !file().exists() {
        return Ok(json!({}));
    }
    let text = fs::read_to_string(file())?;
    let conf: V = toml::from_str(&text).context("invalid TOML in resa.conf")?;
    let mut test = json!({});
    for (key, v) in conf.as_object().context("invalid resa.conf")? {
        edit(&mut test, key, v).map_err(|e| anyhow::anyhow!("{key}: {e}"))?;
    }
    check_ports(&test["proxy"])?;
    Ok(conf)
}

pub fn check_ports(proxy: &V) -> Result<()> {
    ensure!(
        proxy["port"].as_u64().unwrap_or(0) == 0 || proxy["port"] != proxy["pacPort"],
        "port and pac_port must differ"
    );
    Ok(())
}

pub fn effective(base: &V, over: &V) -> V {
    let mut result = base.clone();
    if let Some(obj) = over.as_object() {
        for (k, v) in obj {
            edit(&mut result, k, v).expect("validated settings")
        }
    }
    result
}

pub fn view(c: &V, first: bool, languages: &V) -> V {
    let f = &c["filter"];
    let p = &c["proxy"];
    let ca = &c["certmanager"];
    let enabled = system::login_enabled();
    let regional = f["filterLists"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| {
            strings(&l["locales"]).any(|loc| strings(languages).any(|lang| lang.starts_with(loc)))
        })
        .collect::<Vec<_>>();
    json!({
        "firstLaunch": first,
        "locale": c["locale"],
        "theme": c["theme"],
        "autostart": enabled,
        "version": VERSION,
        "lists": f["filterLists"],
        "regional": regional,
        "rules": f["rules"],
        "dns": c["dns"],
        "routing": p["routing"],
        "ignoredHosts": p["ignoredHosts"],
        "port": p["port"],
        "pacPort": p["pacPort"],
        "caInstalled": ca["caInstalled"],
        "keyStorage": ca["keyStorage"],
        "hardwareUnavailable": system::hardware_unavailable(),
    })
}
