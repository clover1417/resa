use anyhow::{Result, ensure};
use hickory_proto::{
    op::{Message, MessageType, OpCode, Query, ResponseCode},
    rr::{Name, RData, RecordType},
};
use reqwest::{
    Client,
    dns::{Addrs, Resolve, Resolving},
};
use resa_core::{config, hosts};
use serde_json::Value;
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Default)]
struct Answers {
    cache: HashMap<String, (Instant, Vec<SocketAddr>)>,
    system_until: Option<Instant>,
}

impl Answers {
    fn fallback(&self) -> bool {
        self.system_until
            .is_some_and(|until| until > Instant::now())
    }
}

#[derive(Clone)]
struct Resolver {
    client: Client,
    url: String,
    system: Vec<String>,
    answers: Arc<Mutex<Answers>>,
}

fn question(host: &str, ty: RecordType) -> Result<Message> {
    let mut name = Name::from_ascii(host)?;
    // Names decoded from a DNS message are absolute, even when the URL omitted the final dot.
    name.set_fqdn(true);
    // DNS over HTTPS asks for an id of 0, so that caches see the same request each time.
    let mut msg = Message::new(0, MessageType::Query, OpCode::Query);
    msg.metadata.recursion_desired = true;
    msg.add_query(Query::query(name, ty));
    Ok(msg)
}

fn matches_question(msg: &Message, response: &Message) -> bool {
    response.metadata.message_type == MessageType::Response
        && response.metadata.id == msg.metadata.id
        && response.metadata.response_code == ResponseCode::NoError
        && response.queries == msg.queries
}

impl Resolver {
    /// An error means the server could not be asked. A name it has no address for is
    /// an empty answer.
    async fn lookup(&self, host: &str, ty: RecordType) -> Result<(Vec<SocketAddr>, u32)> {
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
        let mut ttl = 300;
        if !matches_question(&msg, &response) {
            ensure!(
                response.metadata.response_code != ResponseCode::NoError,
                "DNS query failed"
            );
            return Ok((Vec::new(), ttl));
        }
        let ips = response
            .answers
            .iter()
            .filter_map(|record| {
                let ip = match &record.data {
                    RData::A(ip) => ip.0.into(),
                    RData::AAAA(ip) => ip.0.into(),
                    _ => return None,
                };
                ttl = ttl.min(record.ttl);
                Some(SocketAddr::new(ip, 0))
            })
            .collect();
        Ok((ips, ttl))
    }
}

async fn system_lookup(host: &str) -> std::io::Result<Addrs> {
    let addrs = tokio::net::lookup_host((host, 0))
        .await?
        .collect::<Vec<_>>();
    Ok(Box::new(addrs.into_iter()))
}

impl Resolve for Resolver {
    fn resolve(&self, name: reqwest::dns::Name) -> Resolving {
        let r = self.clone();
        Box::pin(async move {
            let host = name.as_str();
            if !host.contains('.')
                || crate::platform::system_dns(host)
                || host.ends_with(".local")
                || r.system.iter().any(|s| hosts::is_within(host, s))
            {
                return Ok(system_lookup(host).await?);
            }
            let (cached, doh_down) = {
                let answers = r.answers.lock().unwrap();
                let now = Instant::now();
                let cached = answers.cache.get(host).filter(|(until, _)| *until > now);
                (cached.map(|(_, ips)| ips.clone()), answers.fallback())
            };
            if let Some(ips) = cached {
                return Ok(Box::new(ips.into_iter()) as Addrs);
            }
            if doh_down {
                return Ok(system_lookup(host).await?);
            }
            let (a, b) = tokio::join!(
                r.lookup(host, RecordType::A),
                r.lookup(host, RecordType::AAAA)
            );
            if a.is_err() && b.is_err() {
                r.answers.lock().unwrap().system_until =
                    Some(Instant::now() + Duration::from_secs(30));
                return Ok(system_lookup(host).await?);
            }
            let mut ips = Vec::new();
            let mut ttl = 300;
            for (found, seconds) in [a, b].into_iter().flatten() {
                if !found.is_empty() {
                    ttl = ttl.min(seconds)
                }
                ips.extend(found)
            }
            if ips.is_empty() {
                return Err(std::io::Error::other("encrypted DNS lookup failed").into());
            }
            {
                let mut answers = r.answers.lock().unwrap();
                if answers.cache.len() >= 4096 {
                    answers.cache.clear()
                }
                let life = Duration::from_secs(ttl.clamp(10, 300).into());
                answers
                    .cache
                    .insert(host.to_owned(), (Instant::now() + life, ips.clone()));
            }
            Ok(Box::new(ips.into_iter()) as Addrs)
        })
    }
}

pub struct Clients {
    normal: Client,
    small_records: Client,
    websocket: Client,
    resolver: Option<Arc<Resolver>>,
}

pub fn client(dns: &Value) -> Result<Arc<Clients>> {
    let resolver = resolver(dns)?;
    let build = || {
        let builder = builder();
        match &resolver {
            Some(r) => builder.dns_resolver(r.clone()),
            None => builder,
        }
    };
    Ok(Arc::new(Clients {
        normal: build().connect_timeout(Duration::from_secs(3)).build()?,
        small_records: build().use_preconfigured_tls(small_records()?).build()?,
        websocket: build().http1_only().build()?,
        resolver,
    }))
}

impl Clients {
    pub fn fallback(&self) -> bool {
        self.resolver
            .as_ref()
            .is_some_and(|r| r.answers.lock().unwrap().fallback())
    }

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

fn builder() -> reqwest::ClientBuilder {
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(12))
}

fn resolver(dns: &Value) -> Result<Option<Arc<Resolver>>> {
    let (endpoint, addr) = match dns["server"].as_str().unwrap_or_default() {
        "quad9" => ("https://dns.quad9.net/dns-query", "9.9.9.9:443"),
        "quad9ecs" => ("https://dns11.quad9.net/dns-query", "9.9.9.11:443"),
        "google" => ("https://dns.google/dns-query", "8.8.8.8:443"),
        "cloudflare" => ("https://cloudflare-dns.com/dns-query", "1.1.1.1:443"),
        "opendns" => ("https://doh.opendns.com/dns-query", "208.67.222.222:443"),
        "custom" => (dns["customURL"].as_str().unwrap_or(""), ""),
        _ => ("", ""),
    };
    if endpoint.is_empty() {
        return Ok(None);
    }
    // Leave time for the system lookup inside the normal client's three-second connect timeout.
    let mut doh = builder().https_only(true).timeout(Duration::from_secs(2));
    if !addr.is_empty() {
        doh = doh.resolve(
            url::Url::parse(endpoint)?.host_str().unwrap(),
            addr.parse()?,
        )
    }
    Ok(Some(Arc::new(Resolver {
        client: doh.build()?,
        url: endpoint.into(),
        system: config::strings(&dns["systemDomains"])
            .map(String::from)
            .collect(),
        answers: Arc::default(),
    })))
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
            reply.metadata.message_type = MessageType::Response;
            assert!(matches_question(&msg, &reply));
            assert!(matches_question(&question("web.dev.", ty)?, &reply));
            assert!(!matches_question(&question("example.org", ty)?, &reply));
            reply.metadata.id = 42;
            assert!(!matches_question(&msg, &reply));
        }
        Ok(())
    }
}
