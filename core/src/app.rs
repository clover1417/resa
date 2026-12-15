use crate::{dns, lists, platform, proxy};
use anyhow::{Context, Result, bail, ensure};
use resa_core::{config as cfg, engine::Engine};
use serde_json::{Value as V, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tokio::{net::TcpListener, sync::broadcast, task::JoinHandle};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct Activity {
    seen: u64,
    blocked: u64,
    recent: VecDeque<V>,
    actions: VecDeque<V>,
}
impl Activity {
    fn rows(&self, recent: bool) -> V {
        if recent {
            return V::Array(self.recent.iter().rev().take(30).cloned().collect());
        }
        let mut rows: Vec<_> = self.recent.iter().chain(&self.actions).cloned().collect();
        rows.sort_by_key(|e| std::cmp::Reverse(e["id"].as_u64()));
        rows.dedup_by_key(|e| e["id"].as_u64());
        V::Array(rows)
    }
}
pub struct State {
    pub client: Arc<dns::Clients>,
    pub engine: Option<Arc<Engine>>,
    pub conf: V,
    pub exceptions: HashSet<String>,
    pub pending: HashMap<String, (String, String)>,
    base: V,
    over: V,
    first: bool,
    status: V,
    history: Activity,
    job: Option<JoinHandle<()>>,
    session: CancellationToken,
    paused: Option<Instant>,
    epoch: u64,
}
pub struct App {
    inner: Mutex<State>,
    pub tx: broadcast::Sender<&'static str>,
    pub quit: CancellationToken,
}
fn idle() -> V {
    json!({"state":"off","activePort":0,"pac":"","error":"","warning":"","builds":0})
}
impl App {
    pub fn new() -> Result<Arc<Self>> {
        let (base, first) = cfg::load()?;
        let (over, warning) = match cfg::read_conf() {
            Ok(v) => (v, String::new()),
            Err(e) => (json!({}), e.to_string()),
        };
        let conf = cfg::effective(&base, &over);
        let client = dns::client(&conf["dns"])?;
        let mut status = idle();
        status["warning"] = json!(warning);
        Ok(Arc::new(Self {
            tx: broadcast::channel(512).0,
            quit: CancellationToken::new(),
            inner: Mutex::new(State {
                base,
                first,
                conf,
                over,
                client,
                status,
                engine: None,
                history: Activity::default(),
                job: None,
                epoch: 0,
                paused: None,
                session: CancellationToken::new(),
                exceptions: HashSet::new(),
                pending: HashMap::new(),
            }),
        }))
    }
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.inner.lock().unwrap()
    }
    fn notify(&self, topic: &'static str) {
        let _ = self.tx.send(topic);
    }
    pub fn record(&self, mut event: V) {
        let mut s = self.state();
        let h = &mut s.history;
        h.seen += 1;
        event["id"] = json!(h.seen);
        event["time"] =
            json!(time::OffsetDateTime::now_utc().unix_timestamp_nanos() as i64 / 1_000_000);
        if event["kind"] == "block" {
            h.blocked += 1
        }
        if event["kind"] != "allow" {
            h.actions.push_back(event.clone());
            if h.actions.len() > 200 {
                h.actions.pop_front();
            }
        }
        h.recent.push_back(event);
        if h.recent.len() > 200 {
            h.recent.pop_front();
        }
        self.notify("activity");
    }
    fn start(self: &Arc<Self>) -> Result<()> {
        let mut s = self.state();
        if s.status["state"] != "off" {
            return Ok(());
        }
        let settings = cfg::read_conf()?;
        if settings != s.over {
            let base = s.base.clone();
            self.update(&mut s, base, settings)?;
        }
        let desktops = platform::preflight()?;
        s.status = idle();
        s.status["state"] = json!("starting");
        s.history = Activity::default();
        s.session = CancellationToken::new();
        self.build(&mut s, Some(desktops));
        self.notify("status");
        Ok(())
    }
    fn build(self: &Arc<Self>, s: &mut State, desktops: Option<V>) {
        if let Some(job) = s.job.take() {
            job.abort()
        }
        s.epoch += 1;
        let epoch = s.epoch;
        let conf = s.conf.clone();
        let current = s
            .paused
            .take()
            .filter(|t| t.elapsed() < Duration::from_secs(300))
            .and_then(|_| s.engine.clone());
        let app = self.clone();
        s.job = Some(tokio::spawn(async move {
            let initial = desktops.is_some();
            let result = async {
                let engine = if let Some(ref e) = current {
                    e.clone()
                } else {
                    if !initial {
                        tokio::time::sleep(Duration::from_millis(150)).await
                    }
                    Arc::new(lists::load(conf.clone()).await?)
                };
                if let Some(desktops) = desktops {
                    let p = &conf["proxy"];
                    let proxy = TcpListener::bind(("127.0.0.1", p["port"].as_u64().unwrap_or_default() as u16)).await?;
                    let pac = TcpListener::bind(("127.0.0.1", p["pacPort"].as_u64().unwrap_or_default() as u16)).await?;
                    let port = proxy.local_addr()?.port();
                    let pac_url = format!("http://127.0.0.1:{}/proxy.pac?v={}", pac.local_addr()?.port(), time::OffsetDateTime::now_utc().unix_timestamp_nanos());
                    let installed = conf["certmanager"]["caInstalled"] == true;
                    let ca = tokio::task::spawn_blocking(move || platform::authority(installed)).await??;
                    let mut s = app.state();
                    if s.epoch != epoch {
                        return Ok(());
                    }
                    if !installed {
                        s.base["certmanager"]["caInstalled"] = json!(true);
                        cfg::write(&s.base)?;
                        s.conf["certmanager"]["caInstalled"] = json!(true);
                        app.notify("config")
                    }
                    platform::apply(&desktops, &pac_url)?;
                    s.engine = Some(engine);
                    s.status = json!({"state":"on","activePort":port,"pac":pac_url,"builds":if current.is_some(){0}else{1},"warning":"","error":""});
                    proxy::serve(app.clone(), proxy, pac, ca, s.session.clone());
                } else {
                    let mut s = app.state();
                    if s.epoch != epoch {
                        return Ok(());
                    }
                    s.engine = Some(engine);
                    s.status["builds"] = json!(s.status["builds"].as_u64().unwrap_or_default() + 1);
                    s.status["error"] = json!("")
                }
                Ok::<(), anyhow::Error>(())
            }
            .await;
            if let Err(err) = result {
                let mut s = app.state();
                if s.epoch != epoch {
                    return;
                }
                if initial {
                    s.status = idle()
                }
                s.status["error"] = json!(err.to_string());
            }
            app.notify("status")
        }));
    }
    pub fn stop(self: &Arc<Self>) -> Result<()> {
        let mut s = self.state();
        s.epoch += 1;
        if let Some(job) = s.job.take() {
            if !job.is_finished() {
                s.engine = None
            }
            job.abort()
        }
        s.session.cancel();
        let restore = if s.status["state"] == "on" {
            platform::restore()
        } else {
            Ok(())
        };
        if !s.exceptions.is_empty() {
            s.engine = None
        }
        s.exceptions.clear();
        s.pending.clear();
        s.status = idle();
        s.paused = Some(Instant::now());
        let epoch = s.epoch;
        let app = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(300)).await;
            if let Some(app) = app.upgrade() {
                let mut s = app.state();
                if epoch == s.epoch {
                    s.engine = None
                }
            }
        });
        self.notify("status");
        restore
    }
    fn update(self: &Arc<Self>, s: &mut State, base: V, over: V) -> Result<()> {
        let next = cfg::effective(&base, &over);
        if next["dns"] != s.conf["dns"] {
            s.client = dns::client(&next["dns"])?
        }
        if base != s.base {
            cfg::write(&base)?
        }
        let rebuild = next["filter"] != s.conf["filter"];
        let changed = next["proxy"]["port"] != s.conf["proxy"]["port"]
            || next["proxy"]["pacPort"] != s.conf["proxy"]["pacPort"]
            || next["proxy"]["ignoredHosts"] != s.conf["proxy"]["ignoredHosts"];
        s.conf = next;
        s.base = base;
        s.over = over;
        if rebuild {
            s.paused = None;
            if s.status["state"] == "on" {
                self.build(s, None)
            } else if s.status["state"] == "starting" {
                self.build(s, Some(platform::preflight()?))
            } else {
                s.engine = None
            }
        }
        if changed && s.status["state"] == "on" {
            s.status["warning"] = json!("Restart protection to apply proxy changes")
        }
        self.notify("config");
        self.notify("status");
        Ok(())
    }
    pub fn reload(self: &Arc<Self>) -> Result<()> {
        let over = cfg::read_conf()?;
        let mut s = self.state();
        let base = s.base.clone();
        s.status["warning"] = json!("");
        self.update(&mut s, base, over)
    }
    pub async fn watch(self: Arc<Self>) {
        let mut last = fs::read(cfg::file()).ok();
        let mut refresh = Instant::now();
        loop {
            tokio::time::sleep(Duration::from_millis(800)).await;
            let now = fs::read(cfg::file()).ok();
            if last != now {
                last = now;
                if let Err(e) = self.reload() {
                    self.state().status["warning"] = json!(e.to_string());
                    self.notify("status")
                }
            }
            if refresh.elapsed() > Duration::from_secs(3600) {
                refresh = Instant::now();
                let mut s = self.state();
                if s.status["state"] == "on" {
                    self.build(&mut s, None)
                }
            }
        }
    }
    pub fn call(self: &Arc<Self>, name: &str, p: &V) -> Result<V> {
        match name {
            "StartProxy" => {
                self.start()?;
                return Ok(V::Null);
            }
            "StopProxy" | "Quit" => {
                self.stop()?;
                return Ok(V::Null);
            }
            "Reload" => {
                self.reload()?;
                return Ok(V::Null);
            }
            _ => {}
        }
        let mut s = self.state();
        let conf = &s.conf;
        let v = &p["value"];
        let mut base = s.base.clone();
        let over = s.over.clone();
        let off = s.status["state"] == "off";
        match name {
            "Status" => {
                let mut st = s.status.clone();
                st["seen"] = json!(s.history.seen);
                st["blocked"] = json!(s.history.blocked);
                let mode = if st["state"] == "on" && conf["dns"]["server"] != "system" && !(conf["dns"]["server"] == "custom" && conf["dns"]["customURL"] == "") { "active" } else { "" };
                st["dnsStatus"] = json!({"mode":mode,"error":""});
                return Ok(st);
            }
            "GetConfig" => return Ok(cfg::view(conf, s.first, &p["languages"])),
            "GetActivity" | "GetRecentActivity" => return Ok(s.history.rows(name == "GetRecentActivity")),
            "ExportDebugData" => return Ok(json!({"version":env!("CARGO_PKG_VERSION"),"platform":"linux","server":conf["dns"]["server"],"lists":conf["filter"]["filterLists"].as_array().unwrap().len()}).to_string().into()),
            "OpenLogsDirectory" => {
                let logs = cfg::data().join("logs");
                fs::create_dir_all(&logs)?;
                std::process::Command::new("xdg-open").arg(logs).status()?;
                return Ok(V::Null);
            }
            "FinishIntro" => s.first = false,
            "SetLocale" | "SetTheme" => {
                ensure!(v.is_string(), "invalid parameters");
                base[if name == "SetLocale" { "locale" } else { "theme" }] = v.clone()
            }
            "SetAutostart" => cfg::autostart(v.as_bool().context("expected boolean")?)?,
            "SetRouting" => {
                for (k, f) in [("routing", "mode"), ("apps", "appPaths")] {
                    ensure!(over[k].is_null(), "{k} is managed in resa.conf");
                    cfg::edit(&mut base, k, &v[f])?;
                }
            }
            "SetCAKeyStorage" => ensure!(off && v == "disk", "hardware keys are unavailable"),
            "UninstallCA" => {
                ensure!(off, "stop protection first");
                let legacy = cfg::dir().join("legacy-ca");
                platform::uninstall(legacy.exists())?;
                if legacy.exists() {
                    fs::remove_file(legacy)?
                }
                base["certmanager"]["caInstalled"] = json!(false)
            }
            "SetRules" | "SetDNSServer" | "SetDNSCustomURL" | "SetDNSSystemDomains" | "SetPort" | "SetPACPort" | "SetIgnoredHosts" => {
                let key = match name {
                    "SetRules" => "rules",
                    "SetDNSServer" => "dns",
                    "SetDNSCustomURL" => "custom_url",
                    "SetDNSSystemDomains" => "system_domains",
                    "SetPort" => "port",
                    "SetPACPort" => "pac_port",
                    _ => "ignored_hosts",
                };
                ensure!(off || !matches!(key, "port" | "pac_port" | "ignored_hosts"), "stop protection first");
                ensure!(over[key].is_null(), "{key} is managed in resa.conf");
                cfg::edit(&mut base, key, v)?
            }
            "AllowDomain" => {
                ensure!(over["rules"].is_null(), "rules are managed in resa.conf");
                let url = url::Url::parse(p["url"].as_str().context("expected URL")?)?;
                let host = url.host_str().context("invalid host")?;
                ensure!(matches!(url.scheme(), "http" | "https") && !host.contains(['*', '$', '^', '|', '#', '@']), "invalid URL");
                let line = json!(format!("@@||{host}^"));
                let rules = base["filter"]["rules"].as_array_mut().unwrap();
                if !rules.contains(&line) {
                    rules.push(line)
                }
            }
            "ToggleFilterList" | "RemoveFilterList" | "ExportCustomFilterLists" | "ImportCustomFilterLists" | "AddFilterList" => {
                ensure!(name == "ExportCustomFilterLists" || over["lists"].is_null(), "lists are managed in resa.conf");
                let lists = base["filter"]["filterLists"].as_array_mut().unwrap();
                let path = || p["path"].as_str().map(std::path::Path::new).context("missing path");
                match name {
                    "ToggleFilterList" => {
                        ensure!(p["enabled"].is_boolean(), "invalid state");
                        lists.iter_mut().find(|l| l["url"] == p["url"]).context("unknown list")?["enabled"] = p["enabled"].clone()
                    }
                    "RemoveFilterList" => lists.retain(|l| l["url"] != p["url"]),
                    "ExportCustomFilterLists" => {
                        let custom = lists.iter().filter(|l| l["type"] == "custom").collect::<Vec<_>>();
                        ensure!(!custom.is_empty(), "no custom lists");
                        cfg::save(path()?, &serde_json::to_vec_pretty(&custom)?)?;
                        return Ok(V::Null);
                    }
                    _ => {
                        let items: Vec<V> = if name == "AddFilterList" { vec![v.clone()] } else { serde_json::from_slice(&fs::read(path()?)?)? };
                        ensure!(!items.is_empty(), "empty list");
                        for mut l in items {
                            let url = url::Url::parse(l["url"].as_str().context("missing URL")?)?;
                            ensure!(matches!(url.scheme(), "http" | "https") && url.host_str().is_some(), "invalid list URL");
                            if lists.iter().any(|e| e["url"] == l["url"]) {
                                ensure!(name == "ImportCustomFilterLists", "duplicate list");
                                continue;
                            }
                            l["type"] = json!("custom");
                            if name == "AddFilterList" || !l["enabled"].is_boolean() {
                                l["enabled"] = json!(true)
                            }
                            if l["name"].as_str().unwrap_or_default().is_empty() {
                                l["name"] = l["url"].clone()
                            }
                            lists.push(l)
                        }
                    }
                }
            }
            _ => bail!("method not found"),
        }
        self.update(&mut s, base, over)?;
        Ok(V::Null)
    }
}
