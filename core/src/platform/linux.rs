use anyhow::{Context, Result, bail, ensure};
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use resa_core::config::{data, save};
use serde_json::{Value as V, json};
use std::{
    env, fs,
    io::Write,
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, RwLock},
    time::Duration,
};
use tokio_rustls::rustls::{ServerConfig, pki_types::PrivatePkcs8KeyDer};

fn run(tool: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(tool)
        .args(args)
        .output()
        .with_context(|| tool.to_owned())?;
    ensure!(
        output.status.success(),
        "{tool}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8_lossy(&output.stdout)
        .trim()
        .trim_matches('\'')
        .to_owned())
}

fn desktop_is(names: &[&str]) -> bool {
    let current = env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    names.iter().any(|name| current.contains(name))
}

fn kde() -> bool {
    desktop_is(&["kde", "plasma"])
}

fn setting(plasma: bool, mode: bool, val: Option<&str>) -> Result<String> {
    if plasma {
        let mut args = vec![
            "--file",
            "kioslaverc",
            "--group",
            "Proxy Settings",
            "--key",
            if mode {
                "ProxyType"
            } else {
                "Proxy Config Script"
            },
        ];
        if let Some(v) = val {
            args.push(v)
        }
        let base = if val.is_some() {
            "kwriteconfig"
        } else {
            "kreadconfig"
        };
        let version = if Path::new(&format!("/usr/bin/{base}5")).exists()
            && !Path::new(&format!("/usr/bin/{base}6")).exists()
        {
            5
        } else {
            6
        };
        run(&format!("{base}{version}"), &args)
    } else {
        let key = if mode { "mode" } else { "autoconfig-url" };
        match val {
            Some("") => run("gsettings", &["reset", "org.gnome.system.proxy", key]),
            Some(v) => run("gsettings", &["set", "org.gnome.system.proxy", key, v]),
            None => run("gsettings", &["get", "org.gnome.system.proxy", key]),
        }
    }
}

fn active(url: &str) -> bool {
    url.strip_prefix("http://127.0.0.1:")
        .and_then(|rest| rest.split_once("/proxy.pac?v="))
        .and_then(|(port, v)| {
            if v.is_empty() || !v.bytes().all(|x| x.is_ascii_digit()) {
                return None;
            }
            port.parse::<u16>().ok()
        })
        .is_some_and(|port| {
            TcpStream::connect_timeout(
                &SocketAddr::from(([127, 0, 0, 1], port)),
                Duration::from_millis(250),
            )
            .is_ok()
        })
}

fn set_and_check(kde: bool, mode: bool, value: &str) -> Result<()> {
    setting(kde, mode, Some(value))?;
    let desktop = if kde { "KDE" } else { "GSettings" };
    ensure!(
        setting(kde, mode, None)? == value,
        "{desktop} did not save the proxy setting"
    );
    Ok(())
}

fn marker() -> PathBuf {
    data().join("proxy-owner.json")
}

pub fn restore() -> Result<()> {
    restore_desktops().map(drop)
}

fn restore_desktops() -> Result<Option<V>> {
    if !marker().exists() {
        return Ok(None);
    }
    let owned: V = serde_json::from_slice(&fs::read(marker())?)?;
    let mut pending = None;
    for prev in owned["desktops"].as_array().context("proxy settings")? {
        let k = prev["kde"] == true;
        let url = prev.get("pending").unwrap_or(&owned["url"]);
        let res = (|| -> Result<()> {
            if setting(k, false, None)? != *url {
                return Ok(());
            }
            // Keep the owned URL until the last write so a partial restore can be retried.
            let mode = prev["mode"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(if k { "0" } else { "none" });
            if setting(k, true, None)? == if k { "2" } else { "auto" } {
                set_and_check(k, true, mode)?;
            }
            set_and_check(k, false, prev["url"].as_str().unwrap_or(""))?;
            Ok(())
        })();
        if let Err(e) = res {
            if k || !kde() {
                return Err(e);
            }
            // KDE can start while GSettings is unavailable. Preserve its original
            // settings across the next session instead of saving our own PAC.
            let mut retry = prev.clone();
            retry["pending"] = url.clone();
            pending = Some(retry);
        }
    }
    if pending.is_none() {
        fs::remove_file(marker())?
    }
    Ok(pending)
}

pub fn preflight() -> Result<V> {
    let mut pending = restore_desktops()?;
    let mut desktops = Vec::new();
    if !desktop_is(&["kde", "plasma", "gnome", "xfce"]) {
        return Ok(json!([]));
    }
    for k in [true, false] {
        if k && !kde() {
            continue;
        }
        let read = || -> Result<_> { Ok((setting(k, true, None)?, setting(k, false, None)?)) };
        let (mode, url) = match read() {
            Err(_) if kde() && !k => {
                desktops.extend(pending.take());
                continue;
            }
            x => x?,
        };
        let auto = if k { "2" } else { "auto" };
        if !k && let Some(prev) = pending.take().filter(|d| d["pending"] == url) {
            let mode = if mode == auto {
                prev["mode"].clone()
            } else {
                json!(mode)
            };
            desktops.push(json!({"kde": k, "mode": mode, "url": prev["url"]}));
            continue;
        }
        if mode == auto && url.starts_with("http://127.0.0.1:") && url.contains("/proxy.pac?v=") {
            if active(&url) {
                bail!("another live Resa is using the system proxy")
            }
            desktops.push(json!({"kde":k,"mode":"","url":""}));
        } else {
            desktops.push(json!({"kde":k,"mode":mode,"url":url}))
        }
    }
    Ok(V::Array(desktops))
}

pub fn apply(desktops: &V, url: &str) -> Result<()> {
    save(
        &marker(),
        &serde_json::to_vec(&json!({"url":url,"desktops":desktops}))?,
    )?;
    for d in desktops.as_array().unwrap() {
        if d.get("pending").is_some() {
            continue;
        }
        let k = d["kde"] == true;
        if let Err(e) = set_and_check(k, false, url)
            .and_then(|_| set_and_check(k, true, if k { "2" } else { "auto" }))
            && (k || !kde())
        {
            let _ = restore();
            return Err(e);
        }
    }
    Ok(())
}

pub struct Authority {
    issuer: Issuer<'static, KeyPair>,
    system: bool,
    der: Vec<u8>,
    nickname: String,
    browsers: RwLock<BrowserTrust>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Trust {
    #[default]
    Absent,
    Bypassed,
    Unreadable,
    Untrusted,
    Trusted,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct BrowserTrust {
    chromium: Trust,
    firefox: Trust,
}

enum Browser {
    Chromium,
    Firefox,
}

fn browser(process: &V) -> Option<Browser> {
    match process["name"].as_str()? {
        "chrome" | "chromium" | "brave" | "msedge" | "vivaldi" => Some(Browser::Chromium),
        "firefox" | "firefox-bin" | "firefox-esr" => Some(Browser::Firefox),
        _ => None,
    }
}

impl Authority {
    pub fn trust_for(&self, process: &V) -> Trust {
        let trust = self.browsers.read().unwrap();
        match browser(process) {
            Some(Browser::Chromium) => trust.chromium,
            Some(Browser::Firefox) => trust.firefox,
            None if !self.system => Trust::Untrusted,
            None if process["name"].as_str().unwrap_or_default().is_empty()
                && [trust.chromium, trust.firefox].contains(&Trust::Untrusted) =>
            {
                Trust::Untrusted
            }
            None => Trust::Trusted,
        }
    }

    pub fn note_bypass(&self, process: &V) -> bool {
        let mut trust = self.browsers.write().unwrap();
        let value = match browser(process) {
            Some(Browser::Chromium) => &mut trust.chromium,
            Some(Browser::Firefox) => &mut trust.firefox,
            None => return false,
        };
        if *value != Trust::Absent {
            return false;
        }
        *value = Trust::Bypassed;
        true
    }

    pub fn recheck(&self, last: &mut Option<BrowserStores>) -> bool {
        let stores = BrowserStores::find();
        if last.as_ref() == Some(&stores) {
            return false;
        }
        let previous = *self.browsers.read().unwrap();
        let next = stores.check(previous, |dir| {
            let db = format!("sql:{}", dir.display());
            let matched = nss_matches(&db, &self.nickname, &self.der).ok()?;
            Some(
                matched
                    && run(
                        "certutil",
                        &["-V", "-d", &db, "-n", &self.nickname, "-u", "L"],
                    )
                    .is_ok(),
            )
        });
        *last = Some(stores);
        self.update_trust(next)
    }

    fn update_trust(&self, mut next: BrowserTrust) -> bool {
        let mut previous = self.browsers.write().unwrap();
        for (old, new) in [
            (previous.chromium, &mut next.chromium),
            (previous.firefox, &mut next.firefox),
        ] {
            if old == Trust::Bypassed && *new == Trust::Absent {
                *new = old;
            }
        }
        if *previous == next {
            return false;
        }
        *previous = next;
        true
    }

    pub fn write_warnings(&self, status: &mut V) {
        let trust = *self.browsers.read().unwrap();
        let mut active = Vec::new();
        let mut missing = Vec::new();
        let mut unknown = Vec::new();
        for (name, value) in [("Chromium", trust.chromium), ("Firefox", trust.firefox)] {
            match value {
                Trust::Trusted => active.push(name),
                Trust::Untrusted => missing.push(name),
                Trust::Bypassed | Trust::Unreadable => unknown.push(name),
                Trust::Absent => {}
            }
        }
        let names = unknown.join(", ");
        let mut warnings = Vec::new();
        if !names.is_empty() {
            warnings.push(format!(
                "HTTPS filtering off for {names}: cannot verify certificate trust."
            ));
        }
        status["unknownBrowsers"] = json!(names);
        status["unknownWarning"] = json!(warnings.first().cloned().unwrap_or_default());
        if !self.system {
            if !active.is_empty() && missing.is_empty() {
                warnings.push(format!(
                    "HTTPS filtering: {} only. Other apps check site certificates directly.",
                    active.join(" and ")
                ));
            } else {
                missing.push("system apps");
            }
        }
        if !missing.is_empty() {
            warnings.push(format!(
                "HTTPS filtering paused for {}: local certificate is untrusted. Reinstall it in Settings.",
                missing.join(", ")
            ));
        }
        status["httpsWarning"] = json!((!warnings.is_empty()).then(|| warnings.join(" ")));
    }
}

#[derive(PartialEq)]
pub struct BrowserStores {
    modified: Vec<Option<std::time::SystemTime>>,
    chromium: Result<Vec<PathBuf>, String>,
    firefox: Result<Vec<PathBuf>, String>,
}

fn entry_is_profile(path: &Path) -> Result<bool> {
    match fs::metadata(path) {
        Ok(meta) => Ok(meta.is_dir() && path.join("cert9.db").try_exists()?),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err.into()),
    }
}

impl BrowserStores {
    fn chromium() -> Result<Vec<PathBuf>> {
        let home = PathBuf::from(env::var("HOME")?);
        // Chromium 146+ still prefers an existing legacy database.
        let legacy = home.join(".pki/nssdb");
        let shared = resa_core::system::root("XDG_DATA_HOME", ".local/share").join("pki/nssdb");
        let chromium = if legacy.try_exists()? { legacy } else { shared };
        Ok(if chromium.join("cert9.db").try_exists()? {
            vec![chromium]
        } else {
            Vec::new()
        })
    }

    fn firefox() -> Result<Vec<PathBuf>> {
        let home = PathBuf::from(env::var("HOME")?);
        let mut firefox = Vec::new();
        for base in [
            home.join(".mozilla/firefox"),
            home.join("snap/firefox/common/.mozilla/firefox"),
            resa_core::system::root("XDG_CONFIG_HOME", ".config").join("mozilla/firefox"),
            home.join(".var/app/org.mozilla.firefox/.mozilla/firefox"),
            home.join(".var/app/org.mozilla.firefox/config/mozilla/firefox"),
        ] {
            if !base.try_exists()? {
                continue;
            }
            for entry in fs::read_dir(base)? {
                let path = entry?.path();
                if entry_is_profile(&path)? {
                    firefox.push(path);
                }
            }
        }
        firefox.sort();
        Ok(firefox)
    }

    fn find() -> Self {
        let chromium = Self::chromium().map_err(|e| e.to_string());
        let firefox = Self::firefox().map_err(|e| e.to_string());
        let modified = chromium
            .iter()
            .chain(&firefox)
            .flatten()
            .flat_map(|p| {
                ["cert9.db", "cert9.db-wal"]
                    .map(|name| fs::metadata(p.join(name)).and_then(|m| m.modified()).ok())
            })
            .collect();
        Self {
            modified,
            chromium,
            firefox,
        }
    }

    fn paths(&self) -> Result<impl Iterator<Item = &PathBuf> + Clone> {
        let chromium = self.chromium.as_ref().map_err(|e| anyhow::anyhow!("{e}"))?;
        let firefox = self.firefox.as_ref().map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(chromium.iter().chain(firefox))
    }

    fn check(
        &self,
        previous: BrowserTrust,
        trusted: impl Fn(&Path) -> Option<bool>,
    ) -> BrowserTrust {
        let check = |paths: &Result<Vec<PathBuf>, String>, old| {
            let Ok(paths) = paths else {
                // A failed scan alone tells us nothing about whether the browser exists.
                return match old {
                    Trust::Absent | Trust::Bypassed => old,
                    _ => Trust::Unreadable,
                };
            };
            if paths.is_empty() {
                return Trust::Absent;
            }
            let mut result = Trust::Trusted;
            for dir in paths {
                match trusted(dir) {
                    None => return Trust::Unreadable,
                    Some(false) => result = Trust::Untrusted,
                    Some(true) => {}
                }
            }
            result
        };
        BrowserTrust {
            chromium: check(&self.chromium, previous.chromium),
            firefox: check(&self.firefox, previous.firefox),
        }
    }
}

fn nss_matches(db: &str, nickname: &str, der: &[u8]) -> Result<bool> {
    let output = Command::new("certutil")
        .args(["-L", "-d", db, "-n", nickname, "-r"])
        .output()?;
    if output.status.success() {
        ensure!(!output.stdout.is_empty(), "empty browser certificate");
        return Ok(output.stdout == der);
    }
    // A lookup failure alone cannot distinguish an absent nickname from an unreadable database.
    let listing = run("certutil", &["-L", "-d", db])?;
    ensure!(
        !listing.is_empty()
            && !listing
                .lines()
                .any(|line| line.trim_start().starts_with(nickname)),
        "cannot read {nickname} in {db}"
    );
    Ok(false)
}

fn system_trusts(der: &[u8]) -> bool {
    rustls_native_certs::load_native_certs()
        .certs
        .iter()
        .any(|c| c.as_ref() == der)
}

fn root_name(der: &[u8]) -> Result<&'static str> {
    let (_, ca) =
        x509_parser::parse_x509_certificate(der).map_err(|_| anyhow::anyhow!("invalid CA file"))?;
    match ca
        .subject()
        .iter_common_name()
        .next()
        .and_then(|n| n.as_str().ok())
    {
        Some("Rei Personal CA") => Ok("Rei"),
        Some("Zen Personal CA") => Ok("Zen"),
        Some("Resa Personal CA") => Ok("Resa"),
        _ => bail!("unrecognized CA name"),
    }
}

fn read_root(path: &Path) -> Result<Vec<u8>> {
    let (_, cert) = x509_parser::pem::parse_x509_pem(&fs::read(path)?)
        .map_err(|_| anyhow::anyhow!("invalid CA file"))?;
    Ok(cert.contents)
}

fn trust(install: bool, legacy: bool) -> Result<()> {
    let crt = data().join("certs/rootCA.pem");
    let der = read_root(&crt)?;
    let name = root_name(&der)?;
    ensure!(legacy || name == "Resa", "unexpected legacy certificate");
    let nickname = format!("{name} Personal CA");
    let stores = BrowserStores::find();
    let paths = stores.paths()?;
    if !install {
        // Fail before removing any anchor if a profile cannot be checked.
        for dir in paths.clone() {
            nss_matches(&format!("sql:{}", dir.display()), &nickname, &der)?;
        }
    }
    let system = [
        (
            "/etc/pki/ca-trust/source/anchors",
            "pem",
            "update-ca-trust",
            "extract",
        ),
        (
            "/usr/local/share/ca-certificates",
            "crt",
            "update-ca-certificates",
            "",
        ),
        (
            "/etc/ca-certificates/trust-source/anchors",
            "crt",
            "trust",
            "extract-compat",
        ),
        (
            "/usr/share/pki/trust/anchors",
            "pem",
            "update-ca-certificates",
            "",
        ),
    ]
    .into_iter()
    .find(|(d, _, _, _)| Path::new(d).is_dir());
    let mut done = false;
    if let Some((dir, ext, tool, arg)) = system {
        let path = format!("{dir}/{}-rootCA.{ext}", name.to_lowercase());
        let anchor = Path::new(&path);
        if anchor.try_exists()? {
            ensure!(
                read_root(anchor)? == der,
                "a different certificate is installed at {path}"
            );
        }
        let update = install || anchor.exists() || system_trusts(&der);
        if install {
            let mut cmd = Command::new("pkexec")
                .args(["tee", &path])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()?;
            cmd.stdin.take().unwrap().write_all(&fs::read(&crt)?)?;
            ensure!(cmd.wait()?.success(), "certificate installation declined")
        } else if update {
            run("pkexec", &["rm", "-f", &path])?;
        }
        if update {
            let mut args = vec![tool];
            if !arg.is_empty() {
                args.push(arg)
            }
            run("pkexec", &args)?;
        }
        done = true;
    }
    for dir in paths {
        let db = format!("sql:{}", dir.display());
        if install {
            run(
                "certutil",
                &[
                    "-A",
                    "-d",
                    &db,
                    "-t",
                    "C,,",
                    "-n",
                    &nickname,
                    "-i",
                    crt.to_str().context("certificate path")?,
                ],
            )?;
        } else if nss_matches(&db, &nickname, &der)? {
            run("certutil", &["-D", "-d", &db, "-n", &nickname])?;
        }
        done = true
    }
    ensure!(done, "no supported certificate store");
    Ok(())
}

pub fn uninstall(legacy: bool, _manager: &V) -> Result<()> {
    let dir = data().join("certs");
    if !dir.exists() {
        return Ok(());
    }
    trust(false, legacy)?;
    for name in ["rootCA.pem", "rootCA-key.pem"] {
        let p = dir.join(name);
        if p.is_file() {
            fs::remove_file(p)?
        }
    }
    if dir.read_dir()?.next().is_none() {
        fs::remove_dir(dir)?
    }
    Ok(())
}

pub fn authority(installed: bool, _storage: &V) -> Result<Arc<Authority>> {
    let dir = data().join("certs");
    let (cert, key) = (dir.join("rootCA.pem"), dir.join("rootCA-key.pem"));
    if !cert.exists() && !key.exists() {
        ensure!(!installed, "missing certificate; reinstall the local CA");
        let pair = KeyPair::generate()?;
        let mut ca = CertificateParams::new(vec![])?;
        ca.distinguished_name
            .push(DnType::CommonName, "Resa Personal CA");
        ca.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        let crt = ca.self_signed(&pair)?;
        save(&key, pair.serialize_pem().as_bytes())?;
        save(&cert, crt.pem().as_bytes())?;
    }
    let der = read_root(&cert)?;
    let pair = KeyPair::from_pem(&fs::read_to_string(key)?)?;
    let (_, ca) = x509_parser::parse_x509_certificate(&der)
        .map_err(|_| anyhow::anyhow!("invalid CA file"))?;
    ensure!(
        ca.is_ca()
            && ca.validity().is_valid()
            && ca.public_key().subject_public_key.data.as_ref() == pair.public_key_raw(),
        "invalid local certificate or key; reinstall the local CA"
    );
    let nickname = format!("{} Personal CA", root_name(&der)?);
    let issuer = Issuer::from_ca_cert_der(&der.as_slice().into(), pair)?;
    if !installed {
        trust(true, false)?
    }
    // An imported profile can outlive the program that installed its root.
    let ca = Arc::new(Authority {
        issuer,
        system: system_trusts(&der),
        nickname,
        der,
        browsers: RwLock::default(),
    });
    ca.recheck(&mut None);
    Ok(ca)
}

pub fn tls(host: &str, ca: &Authority) -> Result<Arc<ServerConfig>> {
    let mut cert = CertificateParams::new(vec![host.into()])?;
    cert.use_authority_key_identifier_extension = true;
    cert.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    cert.not_before = time::OffsetDateTime::now_utc() - time::Duration::hours(1);
    cert.not_after = cert.not_before + time::Duration::days(7);
    cert.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    let pair = KeyPair::generate()?;
    let leaf = cert.signed_by(&pair, &ca.issuer)?;
    let conf = ServerConfig::builder_with_provider(
        tokio_rustls::rustls::crypto::CryptoProvider::get_default()
            .context("missing TLS provider")?
            .clone(),
    )
    .with_safe_default_protocol_versions()?
    .with_no_client_auth()
    .with_single_cert(
        vec![leaf.der().clone()],
        PrivatePkcs8KeyDer::from(pair.serialize_der()).into(),
    )?;
    Ok(Arc::new(conf))
}

pub fn storage(value: &V, _manager: &V) -> Result<()> {
    ensure!(value == "disk", "hardware keys are unavailable");
    Ok(())
}
pub fn network() -> V {
    V::Null
}
pub fn system_dns(_host: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn authority() -> Authority {
        Authority {
            issuer: Issuer::new(CertificateParams::default(), KeyPair::generate().unwrap()),
            system: true,
            der: Vec::new(),
            nickname: String::new(),
            browsers: RwLock::default(),
        }
    }

    fn status(ca: &Authority) -> V {
        let mut status = json!({});
        ca.write_warnings(&mut status);
        status
    }

    #[test]
    fn no_browser_profiles_are_silent() {
        let ca = authority();
        assert_eq!(status(&ca)["httpsWarning"], V::Null);
        assert_eq!(status(&ca)["unknownBrowsers"], "");
    }

    #[test]
    fn chromium_only_does_not_warn_about_firefox() {
        let ca = authority();
        ca.browsers.write().unwrap().chromium = Trust::Trusted;
        assert_eq!(ca.trust_for(&json!({"name":"chrome"})), Trust::Trusted);
        assert_eq!(status(&ca)["httpsWarning"], V::Null);
    }

    #[test]
    fn checking_trust_is_not_a_bypass() {
        let ca = authority();
        for process in ["brave", "firefox-esr"] {
            assert_eq!(ca.trust_for(&json!({"name":process})), Trust::Absent);
            assert_eq!(status(&ca)["unknownBrowsers"], "");
        }
    }

    #[test]
    fn scan_error_does_not_invent_a_profile() {
        let ca = authority();
        let db = BrowserStores {
            chromium: Ok(vec![PathBuf::from("nssdb")]),
            firefox: Err("cannot enumerate profiles".into()),
            modified: vec![],
        };
        assert!(db.paths().is_err());
        let known = BrowserTrust {
            firefox: Trust::Trusted,
            ..Default::default()
        };
        assert_eq!(db.check(known, |_| Some(true)).firefox, Trust::Unreadable);
        ca.update_trust(db.check(BrowserTrust::default(), |_| Some(true)));
        assert_eq!(ca.trust_for(&json!({"name":"chrome"})), Trust::Trusted);
        assert_eq!(status(&ca)["httpsWarning"], V::Null);
        assert!(ca.note_bypass(&json!({"name":"firefox"})));
        assert_eq!(status(&ca)["unknownBrowsers"], "Firefox");
    }

    #[test]
    fn unreadable_database_warns_before_first_connection() {
        let ca = authority();
        let db = BrowserStores {
            chromium: Ok(vec![]),
            firefox: Ok(vec![PathBuf::from("profile")]),
            modified: vec![],
        };
        ca.update_trust(db.check(BrowserTrust::default(), |_| None));
        assert_eq!(status(&ca)["unknownBrowsers"], "Firefox");
        ca.update_trust(db.check(BrowserTrust::default(), |_| Some(true)));
        assert_eq!(status(&ca)["httpsWarning"], V::Null);
    }

    #[test]
    fn bypass_warns_for_one_family_until_trust_is_known() {
        for (process, name) in [("brave", "Chromium"), ("firefox-bin", "Firefox")] {
            let ca = authority();
            let process = json!({"name":process});
            assert!(ca.note_bypass(&process));
            assert!(!ca.note_bypass(&process));
            assert!(!ca.update_trust(BrowserTrust::default()));
            assert_eq!(status(&ca)["unknownBrowsers"], name);
            assert!(status(&ca)["httpsWarning"].as_str().unwrap().contains(name));
            assert!(ca.update_trust(BrowserTrust {
                chromium: Trust::Trusted,
                firefox: Trust::Trusted,
            }));
            assert!(!ca.note_bypass(&process));
            assert_eq!(status(&ca)["httpsWarning"], V::Null);
        }
    }
}
