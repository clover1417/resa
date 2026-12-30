use super::system::{QUERIES, Service, hardware_unavailable};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use resa_core::{config, hosts};
use serde_json::{Value as V, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio_rustls::rustls::{
    ServerConfig,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
};

// The process that applied the PAC must also restore it if the core dies.
static PROXY: Service = Service::new();

pub fn restore() -> Result<()> {
    PROXY.call("restore", V::Null).map(drop)
}
pub fn preflight() -> Result<V> {
    PROXY.call("preflight", V::Null)
}
pub fn apply(_: &V, url: &str) -> Result<()> {
    PROXY.call("apply", json!(url)).map(drop)
}
pub fn network() -> V {
    QUERIES.call("network", V::Null).unwrap_or(V::Null)
}
pub fn system_dns(host: &str) -> bool {
    let state = network();
    state["VPNHandlesAllDNS"] != false
        || config::strings(&state["Domains"]).any(|domain| hosts::is_within(host, domain))
}
pub fn uninstall(_legacy: bool, manager: &V) -> Result<()> {
    Service::new().call("remove", manager.clone()).map(drop)
}
pub fn storage(value: &V, manager: &V) -> Result<()> {
    ensure!(
        value == "disk" || value == "hardware",
        "invalid key storage"
    );
    if *value != manager["keyStorage"] {
        if value == "hardware" {
            let reason = hardware_unavailable();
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
pub struct Authority {
    signer: Service,
    trusted: AtomicBool,
}
impl Authority {
    pub fn close(&self) {
        self.signer.close();
    }
    pub fn trust_for(&self, _: &V) -> Trust {
        if self.trusted.load(Ordering::Acquire) {
            Trust::Trusted
        } else {
            Trust::Absent
        }
    }
    pub fn note_bypass(&self, _: &V) -> bool {
        false
    }
    pub fn recheck(&self, _: &mut Option<()>) -> bool {
        let next = self
            .signer
            .call("trusted", V::Null)
            .is_ok_and(|v| v == true);
        self.trusted.swap(next, Ordering::AcqRel) != next
    }
    pub fn write_warnings(&self, status: &mut V) {
        let paused = !self.trusted.load(Ordering::Acquire);
        status["systemTrustWarning"] = json!(paused);
        status["httpsWarning"] = json!(paused.then_some(
            "Resa cannot verify trust in its certificate. HTTPS traffic passes through without filtering. Reinstall the certificate in Settings."
        ));
    }
}
pub fn authority(installed: bool, storage: &V) -> Result<Arc<Authority>> {
    let signer = Service::new();
    signer.call(
        "init",
        json!({"caInstalled":installed,"keyStorage":storage}),
    )?;
    let ca = Arc::new(Authority {
        signer,
        trusted: AtomicBool::new(false),
    });
    ca.recheck(&mut None);
    Ok(ca)
}
pub fn tls(host: &str, ca: &Authority) -> Result<Arc<ServerConfig>> {
    let result = ca.signer.call("leaf", json!(host))?;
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
    tokio::task::spawn_blocking(move || QUERIES.call("owner", json!([port, proxy])))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_else(|| json!({"id":0,"name":"","diskPath":""}))
}
