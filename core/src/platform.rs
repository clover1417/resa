use anyhow::{Context, Result, bail, ensure};
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use resa_core::config::{self as cfg, data, save};
use serde_json::{Value as V, json};
use std::{
    env, fs,
    io::Write,
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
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

fn marker() -> PathBuf {
    data().join("proxy-owner.json")
}

pub fn restore() -> Result<()> {
    if !marker().exists() {
        return Ok(());
    }
    let owned: V = serde_json::from_slice(&fs::read(marker())?)?;
    let mut failed = false;
    for prev in owned["desktops"].as_array().context("proxy settings")? {
        let k = prev["kde"] == true;
        let res = (|| -> Result<()> {
            if setting(k, false, None)? == owned["url"]
                && setting(k, true, None)? == if k { "2" } else { "auto" }
            {
                setting(k, false, Some(prev["url"].as_str().unwrap_or("")))?;
                let mode = prev["mode"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(if k { "0" } else { "none" });
                setting(k, true, Some(mode))?;
            }
            Ok(())
        })();
        if let Err(e) = res {
            if k || !kde() {
                return Err(e);
            }
            failed = true
        }
    }
    if !failed {
        fs::remove_file(marker())?
    }
    Ok(())
}

pub fn preflight() -> Result<V> {
    restore()?;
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
            Err(_) if kde() && !k => continue,
            x => x?,
        };
        let auto = if k { "2" } else { "auto" };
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
        let k = d["kde"] == true;
        if let Err(e) = setting(k, false, Some(url))
            .and_then(|_| setting(k, true, Some(if k { "2" } else { "auto" })))
            && (k || !kde())
        {
            let _ = restore();
            return Err(e);
        }
    }
    Ok(())
}

pub fn pac(port: u16, conf: &V) -> String {
    let mut hosts = include_str!("../../internal/sysproxy/exclusions/common.txt")
        .lines()
        .map(|l| l.split('#').next().unwrap().trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>();
    hosts.extend(cfg::strings(&conf["proxy"]["ignoredHosts"]));
    format!(
        "function FindProxyForURL(url, host) {{
    var skip = {};
    for (var i = 0; i < skip.length; i++) {{
        if (host == skip[i] || dnsDomainIs(host, '.' + skip[i])) return 'DIRECT';
    }}
    return 'PROXY 127.0.0.1:{port}; DIRECT';
}}",
        json!(hosts)
    )
}

pub type Authority = Issuer<'static, KeyPair>;

fn trust(install: bool, legacy: bool) -> Result<()> {
    let crt = data().join("certs/rootCA.pem");
    let name = if legacy {
        let pem = fs::read_to_string(&crt)?;
        let (_, cert) = x509_parser::pem::parse_x509_pem(pem.as_bytes())
            .map_err(|_| anyhow::anyhow!("invalid CA file"))?;
        let ca = cert.parse_x509()?;
        match ca
            .subject()
            .iter_common_name()
            .next()
            .and_then(|n| n.as_str().ok())
        {
            Some("Rei Personal CA") => "Rei",
            Some("Zen Personal CA") => "Zen",
            Some("Resa Personal CA") => "Resa",
            _ => bail!("unrecognized CA name"),
        }
    } else {
        "Resa"
    };
    let nickname = format!("{name} Personal CA");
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
        if install {
            let mut cmd = Command::new("pkexec")
                .args(["tee", &path])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()?;
            cmd.stdin.take().unwrap().write_all(&fs::read(&crt)?)?;
            ensure!(cmd.wait()?.success(), "certificate installation declined")
        } else {
            run("pkexec", &["rm", "-f", &path])?;
        }
        let mut args = vec![tool];
        if !arg.is_empty() {
            args.push(arg)
        }
        run("pkexec", &args)?;
        done = true;
    }
    let home = PathBuf::from(env::var("HOME")?);
    let mut profiles = vec![home.join(".pki/nssdb")];
    for base in [
        home.join(".mozilla/firefox"),
        cfg::root("XDG_CONFIG_HOME", ".config").join("mozilla/firefox"),
        home.join(".var/app/org.mozilla.firefox/.mozilla/firefox"),
    ] {
        if let Ok(list) = fs::read_dir(base) {
            profiles.extend(list.flatten().map(|e| e.path()))
        }
    }
    for dir in profiles {
        if !dir.join("cert9.db").exists() {
            continue;
        }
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
        } else {
            let _ = run("certutil", &["-D", "-d", &db, "-n", &nickname]);
        }
        done = true
    }
    ensure!(done, "no supported certificate store");
    Ok(())
}

pub fn uninstall(legacy: bool) -> Result<()> {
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

pub fn authority(installed: bool) -> Result<Arc<Authority>> {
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
    let issuer = Issuer::from_ca_cert_pem(
        &fs::read_to_string(cert)?,
        KeyPair::from_pem(&fs::read_to_string(key)?)?,
    )?;
    if !installed {
        trust(true, false)?
    }
    Ok(Arc::new(issuer))
}

pub fn tls(host: &str, issuer: &Authority) -> Result<Arc<ServerConfig>> {
    let mut cert = CertificateParams::new(vec![host.into()])?;
    cert.use_authority_key_identifier_extension = true;
    cert.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    cert.not_before = time::OffsetDateTime::now_utc() - time::Duration::hours(1);
    cert.not_after = cert.not_before + time::Duration::days(7);
    cert.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    let pair = KeyPair::generate()?;
    let leaf = cert.signed_by(&pair, issuer)?;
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
