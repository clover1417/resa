use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use resa_core::{config, hosts, system::native};
use serde_json::{Value as V, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio_rustls::rustls::{
    ServerConfig,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
};

pub fn restore() -> Result<()> {
    native("restore", V::Null).map(drop)
}
pub fn preflight() -> Result<V> {
    native("preflight", V::Null)
}
pub fn apply(_: &V, url: &str) -> Result<()> {
    native("apply", json!(url)).map(drop)
}
pub fn network() -> V {
    native("network", V::Null).unwrap_or(V::Null)
}
pub fn system_dns(host: &str) -> bool {
    let state = network();
    state["VPNHandlesAllDNS"] != false
        || config::strings(&state["Domains"]).any(|domain| hosts::is_within(host, domain))
}
pub fn uninstall(_legacy: bool, manager: &V) -> Result<()> {
    native("remove", manager.clone()).map(drop)
}
pub fn storage(value: &V, manager: &V) -> Result<()> {
    ensure!(
        value == "disk" || value == "hardware",
        "invalid key storage"
    );
    if *value != manager["keyStorage"] {
        if value == "hardware" {
            let reason = resa_core::system::hardware_unavailable();
            ensure!(reason.is_empty(), "{reason}");
        }
        uninstall(false, manager)?;
    }
    Ok(())
}
#[derive(PartialEq, Eq)]
pub enum Trust {
    Absent,
    Trusted,
}
pub struct Authority(AtomicBool);
fn trusted() -> bool {
    native("trusted", V::Null).is_ok_and(|v| v == true)
}
impl Authority {
    pub fn trust_for(&self, _: &V) -> Trust {
        if self.0.load(Ordering::Acquire) {
            Trust::Trusted
        } else {
            Trust::Absent
        }
    }
    pub fn note_bypass(&self, _: &V) -> bool {
        false
    }
    pub fn recheck(&self, _: &mut Option<()>) -> bool {
        let next = trusted();
        self.0.swap(next, Ordering::AcqRel) != next
    }
    pub fn write_warnings(&self, status: &mut V) {
        let paused = !self.0.load(Ordering::Acquire);
        status["systemTrustWarning"] = json!(paused);
        status["httpsWarning"] = json!(paused.then_some(
            "Resa cannot verify trust in its certificate. HTTPS traffic passes through without filtering. Reinstall the certificate in Settings."
        ));
    }
}
pub fn authority(installed: bool, storage: &V) -> Result<Arc<Authority>> {
    native(
        "init",
        json!({"caInstalled":installed,"keyStorage":storage}),
    )?;
    Ok(Arc::new(Authority(AtomicBool::new(trusted()))))
}
pub fn tls(host: &str, _: &Authority) -> Result<Arc<ServerConfig>> {
    let result = native("leaf", json!(host))?;
    let decode = |v: &V| -> Result<Vec<u8>> {
        Ok(STANDARD.decode(v.as_str().context("certificate data")?)?)
    };
    let chain = result["chain"]
        .as_array()
        .context("missing chain")?
        .iter()
        .map(|v| decode(v).map(CertificateDer::from))
        .collect::<Result<Vec<_>>>()?;
    let key = PrivatePkcs8KeyDer::from(decode(&result["key"])?);
    Ok(Arc::new(
        ServerConfig::builder_with_provider(
            tokio_rustls::rustls::crypto::CryptoProvider::get_default()
                .context("missing TLS provider")?
                .clone(),
        )
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(chain, key.into())?,
    ))
}
pub async fn owner(port: u16, proxy: u16) -> V {
    tokio::task::spawn_blocking(move || native("owner", json!([port, proxy])))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_else(|| json!({"id":0,"name":"","diskPath":""}))
}
