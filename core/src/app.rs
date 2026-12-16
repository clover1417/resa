use crate::{dns, lists, platform, proxy};
use anyhow::{Context, Result, bail, ensure};
use resa_core::{config as cfg, engine::Engine, hosts};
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
    /// (executable, host) pairs that can't be intercepted and are tunneled instead.
    passthrough: HashSet<(String, String)>,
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

impl State {
    pub fn filters(&self, process: &V) -> bool {
        routed(&self.conf["proxy"]["routing"], &process["diskPath"])
    }

    pub fn tunneled(&self, process: &V, host: &str) -> bool {
        self.passthrough.contains(&passthrough_key(process, host))
            || cfg::strings(&self.conf["proxy"]["ignoredHosts"]).any(|d| hosts::is_within(host, d))
    }

    pub fn tunnel_from_now_on(&mut self, process: &V, host: &str) {
        self.passthrough.insert(passthrough_key(process, host));
    }
}

fn routed(routing: &V, executable: &V) -> bool {
    let listed = cfg::strings(&routing["appPaths"]).any(|path| executable == path);
    (routing["mode"] == "allowlist") == listed
}

fn passthrough_key(process: &V, host: &str) -> (String, String) {
    let executable = process["diskPath"].as_str().unwrap_or_default();
    (executable.to_owned(), host.to_owned())
}

pub struct App {
    inner: Mutex<State>,
    pub tx: broadcast::Sender<&'static str>,
    pub quit: CancellationToken,
}

/// A compiled engine on its way into service.
struct Ready {
    engine: Arc<Engine>,
    stale: bool,
    failed: Vec<String>,
    built: bool,
}

impl Ready {
    async fn load(conf: V, mode: lists::Mode, initial: bool) -> Result<Self> {
        if !initial {
            // The rules editor saves as you type. Later keystrokes cancel this build.
            tokio::time::sleep(Duration::from_millis(150)).await
        }
        let loaded = lists::load(conf, mode).await?;
        Ok(Self {
            engine: Arc::new(loaded.engine),
            stale: loaded.stale,
            failed: loaded.failed,
            built: true,
        })
    }
}

async fn listen(port: &V) -> Result<TcpListener> {
    let port = port.as_u64().unwrap_or_default() as u16;
    Ok(TcpListener::bind(("127.0.0.1", port)).await?)
}

fn unmanaged(over: &V, key: &str) -> Result<()> {
    ensure!(over[key].is_null(), "{key} is managed in resa.conf");
    Ok(())
}

fn status_view(status: &V, history: &Activity, dns: &V) -> V {
    let encrypted =
        dns["server"] != "system" && !(dns["server"] == "custom" && dns["customURL"] == "");
    let active = status["state"] == "on" && encrypted;
    let mut view = status.clone();
    view["seen"] = json!(history.seen);
    view["blocked"] = json!(history.blocked);
    view["dnsStatus"] = json!({"mode": if active { "active" } else { "" }, "error": ""});
    view
}

fn add_lists(lists: &mut Vec<V>, items: Vec<V>, importing: bool) -> Result<()> {
    ensure!(!items.is_empty(), "empty list");
    for mut list in items {
        cfg::list_url(list["url"].as_str().context("missing URL")?)?;
        if lists.iter().any(|known| known["url"] == list["url"]) {
            ensure!(importing, "duplicate list");
            continue;
        }
        list["type"] = json!("custom");
        if !importing || !list["enabled"].is_boolean() {
            list["enabled"] = json!(true)
        }
        if list["name"].as_str().unwrap_or_default().is_empty() {
            list["name"] = list["url"].clone()
        }
        lists.push(list)
    }
    Ok(())
}

fn change_lists(lists: &mut Vec<V>, name: &str, p: &V) -> Result<()> {
    match name {
        "ToggleFilterList" => {
            ensure!(p["enabled"].is_boolean(), "invalid state");
            let list = lists.iter_mut().find(|l| l["url"] == p["url"]);
            list.context("unknown list")?["enabled"] = p["enabled"].clone();
            Ok(())
        }
        "RemoveFilterList" => {
            lists.retain(|l| l["url"] != p["url"]);
            Ok(())
        }
        "AddFilterList" => add_lists(lists, vec![p["value"].clone()], false),
        _ => {
            let path = p["path"].as_str().context("missing path")?;
            add_lists(lists, serde_json::from_slice(&fs::read(path)?)?, true)
        }
    }
}

fn export_lists(lists: &V, path: &V) -> Result<()> {
    let custom: Vec<&V> = lists
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["type"] == "custom")
        .collect();
    ensure!(!custom.is_empty(), "no custom lists");
    let path = path.as_str().context("missing path")?;
    cfg::save(path.as_ref(), &serde_json::to_vec_pretty(&custom)?)
}

fn allow_rule_for(url: &str) -> Result<V> {
    let url = url::Url::parse(url)?;
    let host = url.host_str().context("invalid host")?;
    ensure!(
        matches!(url.scheme(), "http" | "https") && !host.contains(['*', '$', '^', '|', '#', '@']),
        "invalid URL"
    );
    Ok(json!(format!("@@||{host}^")))
}

fn list_warning(failed: &[String]) -> V {
    if failed.is_empty() {
        return json!("");
    }
    json!(format!("Could not load: {}", failed.join(", ")))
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
                passthrough: HashSet::new(),
                pending: HashMap::new(),
            }),
        }))
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.inner.lock().unwrap()
    }

    /// The state, unless a newer build or a stop has superseded `epoch`.
    fn state_at(&self, epoch: u64) -> Option<MutexGuard<'_, State>> {
        Some(self.state()).filter(|s| s.epoch == epoch)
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
        self.build(&mut s, Some(desktops), lists::Mode::Cached);
        self.notify("status");
        Ok(())
    }

    fn refresh_lists(self: &Arc<Self>, s: &State, epoch: u64) {
        let (conf, session, app) = (s.conf.clone(), s.session.clone(), self.clone());
        tokio::spawn(async move {
            let loaded = tokio::select! {
                _ = session.cancelled() => return,
                loaded = lists::load(conf, lists::Mode::Refresh) => loaded,
            };
            let Ok(loaded) = loaded else { return };
            let Some(mut s) = app.state_at(epoch).filter(|s| s.status["state"] == "on") else {
                return;
            };
            s.engine = Some(Arc::new(loaded.engine));
            s.status["warning"] = list_warning(&loaded.failed);
            app.notify("status")
        });
    }

    fn build(self: &Arc<Self>, s: &mut State, desktops: Option<V>, mode: lists::Mode) {
        if let Some(job) = s.job.take() {
            job.abort()
        }
        s.epoch += 1;
        let epoch = s.epoch;
        let conf = s.conf.clone();
        let paused = s
            .paused
            .take()
            .filter(|t| t.elapsed() < Duration::from_secs(300))
            .and_then(|_| s.engine.clone());
        let app = self.clone();
        s.job = Some(tokio::spawn(async move {
            let initial = desktops.is_some();
            let result = async {
                let ready = match paused {
                    Some(engine) => Ready {
                        engine,
                        stale: false,
                        failed: Vec::new(),
                        built: false,
                    },
                    None => Ready::load(conf.clone(), mode, initial).await?,
                };
                match desktops {
                    Some(desktops) => app.go_live(epoch, &conf, desktops, ready).await,
                    None => {
                        app.swap_engine(epoch, ready);
                        Ok(())
                    }
                }
            }
            .await;
            if let Err(err) = result {
                let Some(mut s) = app.state_at(epoch) else {
                    return;
                };
                if initial {
                    s.status = idle()
                }
                s.status["error"] = json!(err.to_string());
            }
            app.notify("status")
        }));
    }

    async fn go_live(
        self: &Arc<Self>,
        epoch: u64,
        conf: &V,
        desktops: V,
        ready: Ready,
    ) -> Result<()> {
        let proxy = listen(&conf["proxy"]["port"]).await?;
        let pac = listen(&conf["proxy"]["pacPort"]).await?;
        let port = proxy.local_addr()?.port();
        let pac_url = format!(
            "http://127.0.0.1:{}/proxy.pac?v={}",
            pac.local_addr()?.port(),
            time::OffsetDateTime::now_utc().unix_timestamp_nanos()
        );
        let installed = conf["certmanager"]["caInstalled"] == true;
        let ca = tokio::task::spawn_blocking(move || platform::authority(installed)).await??;
        let Some(mut s) = self.state_at(epoch) else {
            return Ok(());
        };
        if !installed {
            s.base["certmanager"]["caInstalled"] = json!(true);
            cfg::write(&s.base)?;
            s.conf["certmanager"]["caInstalled"] = json!(true);
            self.notify("config")
        }
        platform::apply(&desktops, &pac_url)?;
        s.engine = Some(ready.engine);
        s.status = json!({
            "state": "on",
            "activePort": port,
            "pac": pac_url,
            "builds": u8::from(ready.built),
            "warning": list_warning(&ready.failed),
            "error": "",
        });
        proxy::serve(self.clone(), proxy, pac, ca, s.session.clone());
        if ready.stale {
            self.refresh_lists(&s, epoch)
        }
        Ok(())
    }

    fn swap_engine(self: &Arc<Self>, epoch: u64, ready: Ready) {
        let Some(mut s) = self.state_at(epoch) else {
            return;
        };
        s.engine = Some(ready.engine);
        s.status["builds"] = json!(s.status["builds"].as_u64().unwrap_or_default() + 1);
        s.status["error"] = json!("");
        if !ready.failed.is_empty() {
            s.status["warning"] = list_warning(&ready.failed)
        }
        if ready.stale {
            self.refresh_lists(&s, epoch)
        }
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
        s.passthrough.clear();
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
                self.build(s, None, lists::Mode::Cached)
            } else if s.status["state"] == "starting" {
                self.build(s, Some(platform::preflight()?), lists::Mode::Cached)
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
                    self.build(&mut s, None, lists::Mode::Refresh)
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
            "OpenLogsDirectory" => {
                let logs = cfg::data().join("logs");
                fs::create_dir_all(&logs)?;
                let mut opener = std::process::Command::new("xdg-open").arg(logs).spawn()?;
                std::thread::spawn(move || opener.wait());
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
            "Status" => return Ok(status_view(&s.status, &s.history, &conf["dns"])),
            "GetConfig" => return Ok(cfg::view(conf, s.first, &p["languages"])),
            "GetActivity" | "GetRecentActivity" => {
                return Ok(s.history.rows(name == "GetRecentActivity"));
            }
            "ExportDebugData" => {
                let data = json!({
                    "version": cfg::VERSION,
                    "platform": "linux",
                    "server": conf["dns"]["server"],
                    "lists": conf["filter"]["filterLists"].as_array().unwrap().len(),
                });
                return Ok(data.to_string().into());
            }
            "ExportCustomFilterLists" => {
                export_lists(&base["filter"]["filterLists"], &p["path"])?;
                return Ok(V::Null);
            }
            "FinishIntro" => s.first = false,
            "SetLocale" | "SetTheme" => {
                ensure!(v.is_string(), "invalid parameters");
                let key = if name == "SetLocale" {
                    "locale"
                } else {
                    "theme"
                };
                base[key] = v.clone()
            }
            "SetAutostart" => cfg::autostart(v.as_bool().context("expected boolean")?)?,
            "SetRouting" => {
                for (key, field) in [("routing", "mode"), ("apps", "appPaths")] {
                    unmanaged(&over, key)?;
                    cfg::edit(&mut base, key, &v[field])?;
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
            "SetRules"
            | "SetDNSServer"
            | "SetDNSCustomURL"
            | "SetDNSSystemDomains"
            | "SetPort"
            | "SetPACPort"
            | "SetIgnoredHosts" => {
                let key = match name {
                    "SetRules" => "rules",
                    "SetDNSServer" => "dns",
                    "SetDNSCustomURL" => "custom_url",
                    "SetDNSSystemDomains" => "system_domains",
                    "SetPort" => "port",
                    "SetPACPort" => "pac_port",
                    _ => "ignored_hosts",
                };
                ensure!(
                    off || !matches!(key, "port" | "pac_port" | "ignored_hosts"),
                    "stop protection first"
                );
                unmanaged(&over, key)?;
                cfg::edit(&mut base, key, v)?
            }
            "AllowDomain" => {
                unmanaged(&over, "rules")?;
                let line = allow_rule_for(p["url"].as_str().context("expected URL")?)?;
                let rules = base["filter"]["rules"].as_array_mut().unwrap();
                if !rules.contains(&line) {
                    rules.push(line)
                }
            }
            "ToggleFilterList"
            | "RemoveFilterList"
            | "ImportCustomFilterLists"
            | "AddFilterList" => {
                unmanaged(&over, "lists")?;
                let lists = base["filter"]["filterLists"].as_array_mut().unwrap();
                change_lists(lists, name, p)?
            }
            _ => bail!("method not found"),
        }
        self.update(&mut s, base, over)?;
        Ok(V::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importing_skips_known_lists_and_keeps_their_state() {
        let mut lists = vec![json!({"url": "https://a.test/list"})];
        let items = vec![
            json!({"url": "https://a.test/list"}),
            json!({"url": "https://b.test/list", "enabled": false}),
        ];
        add_lists(&mut lists, items, true).unwrap();
        assert_eq!(lists.len(), 2);
        assert_eq!(
            lists[1],
            json!({"url": "https://b.test/list", "enabled": false, "type": "custom", "name": "https://b.test/list"})
        );
    }

    #[test]
    fn adding_a_known_or_non_web_list_fails() {
        let mut lists = vec![json!({"url": "https://a.test/list"})];
        for url in ["https://a.test/list", "file:///etc/passwd", "not a url"] {
            assert!(add_lists(&mut lists, vec![json!({"url": url})], false).is_err());
        }
        assert_eq!(lists.len(), 1);
    }

    #[test]
    fn routing_modes() {
        let firefox = json!("/usr/bin/firefox");
        let routing = |mode| json!({"mode": mode, "appPaths": ["/usr/bin/firefox"]});
        assert!(routed(&routing("allowlist"), &firefox));
        assert!(!routed(&routing("blocklist"), &firefox));
        assert!(routed(&routing("blocklist"), &json!("/usr/bin/curl")));
    }

    #[test]
    fn encrypted_dns_is_reported_only_while_on() {
        let mode = |state: &str, server: &str| {
            let view = status_view(
                &json!({"state": state}),
                &Activity::default(),
                &json!({"server": server, "customURL": ""}),
            );
            view["dnsStatus"]["mode"].clone()
        };
        assert_eq!(mode("on", "quad9"), "active");
        assert_eq!(mode("off", "quad9"), "");
        assert_eq!(mode("on", "custom"), "");
    }
}
