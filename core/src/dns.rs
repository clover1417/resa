use anyhow::{Result, ensure};
use hickory_proto::{
    op::{Message, MessageType, Query, ResponseCode},
    rr::{Name, RData, RecordType},
};
use reqwest::{
    Client,
    dns::{Addrs, Resolve, Resolving},
};
use resa_core::config;
use serde_json::Value;
use std::{net::SocketAddr, sync::Arc, time::Duration};
#[derive(Clone)]
struct Resolver {
    client: Client,
    url: String,
    system: Vec<String>,
}
fn question(host: &str, ty: RecordType) -> Result<Message> {
    let mut name = Name::from_ascii(host)?;
    // Names decoded from a DNS message are absolute, even when the URL omitted the final dot.
    name.set_fqdn(true);
    let mut msg = Message::new();
    msg.set_recursion_desired(true)
        .add_query(Query::query(name, ty));
    Ok(msg)
}
fn matches_question(msg: &Message, response: &Message) -> bool {
    response.message_type() == MessageType::Response
        && response.id() == msg.id()
        && response.response_code() == ResponseCode::NoError
        && response.queries() == msg.queries()
}
impl Resolver {
    async fn lookup(&self, host: &str, ty: RecordType) -> Result<Vec<SocketAddr>> {
        let msg = question(host, ty)?;
        let reply = self
            .client
            .post(&self.url)
            .header("accept", "application/dns-message")
            .header("content-type", "application/dns-message")
            .body(msg.to_vec()?)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let response = Message::from_vec(&reply)?;
        ensure!(matches_question(&msg, &response), "DNS query failed");
        let ips = response
            .answers()
            .iter()
            .filter_map(|record| match record.data() {
                RData::A(ip) => Some(SocketAddr::new(ip.0.into(), 0)),
                RData::AAAA(ip) => Some(SocketAddr::new(ip.0.into(), 0)),
                _ => None,
            })
            .collect();
        Ok(ips)
    }
}
impl Resolve for Resolver {
    fn resolve(&self, name: reqwest::dns::Name) -> Resolving {
        let r = self.clone();
        Box::pin(async move {
            let host = name.as_str();
            if !host.contains('.')
                || host.ends_with(".local")
                || r.system
                    .iter()
                    .any(|s| host == s || host.strip_suffix(s).is_some_and(|p| p.ends_with('.')))
            {
                let addrs = tokio::net::lookup_host((host, 0))
                    .await?
                    .collect::<Vec<_>>();
                return Ok(Box::new(addrs.into_iter()) as Addrs);
            }
            let (a, b) = tokio::join!(
                r.lookup(host, RecordType::A),
                r.lookup(host, RecordType::AAAA)
            );
            let ips = a
                .unwrap_or_default()
                .into_iter()
                .chain(b.unwrap_or_default())
                .collect::<Vec<_>>();
            if ips.is_empty() {
                return Err(std::io::Error::other("encrypted DNS lookup failed").into());
            }
            Ok(Box::new(ips.into_iter()) as Addrs)
        })
    }
}
pub struct Clients {
    normal: Client,
    small_records: Client,
    websocket: Client,
}
pub fn client(dns: &Value) -> Result<Arc<Clients>> {
    Ok(Arc::new(Clients {
        normal: build(dns)?
            .connect_timeout(Duration::from_secs(3))
            .build()?,
        small_records: build(dns)?
            .use_preconfigured_tls(small_records()?)
            .build()?,
        websocket: build(dns)?.http1_only().build()?,
    }))
}
impl Clients {
    pub async fn send(
        &self,
        req: reqwest::Request,
        upgrade: bool,
    ) -> reqwest::Result<reqwest::Response> {
        if upgrade {
            return self.websocket.execute(req).await;
        }
        let backup = if matches!(req.method().as_str(), "GET" | "HEAD")
            && req.url().scheme() == "https"
            && req.body().is_none()
        {
            req.try_clone()
        } else {
            None
        };
        match self.normal.execute(req).await {
            Err(e) if e.is_connect() && e.is_timeout() && backup.is_some() => {
                self.small_records.execute(backup.unwrap()).await
            }
            other => other,
        }
    }
    pub fn request(&self, method: reqwest::Method, url: url::Url) -> reqwest::RequestBuilder {
        self.normal.request(method, url)
    }
}
fn build(dns: &Value) -> Result<reqwest::ClientBuilder> {
    let (endpoint, addr) = match dns["server"].as_str().unwrap_or_default() {
        "quad9" => ("https://dns.quad9.net/dns-query", "9.9.9.9:443"),
        "quad9ecs" => ("https://dns11.quad9.net/dns-query", "9.9.9.11:443"),
        "google" => ("https://dns.google/dns-query", "8.8.8.8:443"),
        "cloudflare" => ("https://cloudflare-dns.com/dns-query", "1.1.1.1:443"),
        "opendns" => ("https://doh.opendns.com/dns-query", "208.67.222.222:443"),
        "custom" => (dns["customURL"].as_str().unwrap_or(""), ""),
        _ => ("", ""),
    };
    let builder = || {
        Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(12))
    };
    let mut out = builder();
    if !endpoint.is_empty() {
        let mut doh = builder().https_only(true).timeout(Duration::from_secs(7));
        if !addr.is_empty() {
            doh = doh.resolve(
                url::Url::parse(endpoint)?.host_str().unwrap(),
                addr.parse()?,
            )
        }
        out = out.dns_resolver(Arc::new(Resolver {
            client: doh.build()?,
            url: endpoint.into(),
            system: config::strings(&dns["systemDomains"])
                .map(String::from)
                .collect(),
        }))
    }
    Ok(out)
}

fn small_records() -> Result<tokio_rustls::rustls::ClientConfig> {
    use tokio_rustls::rustls::{ClientConfig, RootCertStore, crypto::CryptoProvider};
    static ROOTS: std::sync::LazyLock<Arc<RootCertStore>> = std::sync::LazyLock::new(|| {
        let mut roots = RootCertStore::empty();
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        Arc::new(roots)
    });
    ensure!(!ROOTS.is_empty(), "no trusted system roots");
    let provider =
        CryptoProvider::get_default().ok_or_else(|| anyhow::anyhow!("missing TLS provider"))?;
    let mut conf = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()?
        .with_root_certificates(ROOTS.clone())
        .with_no_client_auth();
    conf.alpn_protocols.push(b"h2".to_vec());
    conf.alpn_protocols.push(b"http/1.1".to_vec());
    // Some networks drop a full-size ClientHello before returning any TLS bytes.
    conf.max_fragment_size = Some(64);
    Ok(conf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_decoded_doh_question() -> Result<()> {
        for ty in [RecordType::A, RecordType::AAAA] {
            let msg = question("web.dev", ty)?;
            let mut reply = Message::from_vec(&msg.to_vec()?)?;
            assert!(!matches_question(&msg, &reply));
            reply.set_message_type(MessageType::Response);
            assert!(matches_question(&msg, &reply));
            assert!(matches_question(&question("web.dev.", ty)?, &reply));
            assert!(!matches_question(&question("example.org", ty)?, &reply));
            reply.set_id(42);
            assert!(!matches_question(&msg, &reply));
        }
        Ok(())
    }
}
