use crate::{dns, lists, platform, proxy};
use anyhow::{Context, Result, bail, ensure};
use resa_core::{config as cfg, engine::Engine, system};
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
    active_proxy: V,
    #[cfg(not(target_os = "linux"))]
    authority: Option<Arc<platform::Authority>>,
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
            || platform::excluded(&self.conf, host)
    }

    pub fn tunnel_from_now_on(&mut self, process: &V, host: &str) {
        self.passthrough.insert(passthrough_key(process, host));
    }
}

fn routed(routing: &V, executable: &V) -> bool {
    let listed = cfg::strings(&routing["appPaths"]).any(|path| {
        executable
            .as_str()
            .is_some_and(|exe| system::matches_app(path, exe))
    });
    (routing["mode"] == "allowlist") == listed
}

fn passthrough_key(process: &V, host: &str) -> (String, String) {
    let executable = process["diskPath"].as_str().unwrap_or_default();
    (executable.to_owned(), host.to_owned())
}

pub struct App {
    inner: Mutex<State>,
    settings: tokio::sync::Mutex<()>,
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

fn status_view(status: &V, history: &Activity, dns: &V, fallback: bool) -> V {
    let encrypted =
        dns["server"] != "system" && !(dns["server"] == "custom" && dns["customURL"] == "");
    let active = status["state"] == "on" && encrypted;
    let mut view = status.clone();
    view["warning"] = json!(
        ["warning", "proxyWarning", "desktopWarning", "listWarning"]
            .iter()
            .filter_map(|key| status[*key].as_str().filter(|msg| !msg.is_empty()))
            .collect::<Vec<_>>()
            .join(" ")
    );
    if let Some(https) = view["httpsWarning"].as_str() {
        let other = view["warning"].as_str().unwrap_or_default();
        view["warning"] = json!(format!("{https} {other}").trim());
    }
    view["seen"] = json!(history.seen);
    view["blocked"] = json!(history.blocked);
    let (mode, error) = match (active, fallback) {
        (true, true) => (
            "failing",
            "Encrypted DNS unavailable. Using system DNS temporarily.",
        ),
        (true, false) => ("active", ""),
        _ => ("", ""),
    };
    view["dnsStatus"] = json!({"server": dns["server"], "mode": mode, "error": error});
    view
}

fn add_lists(lists: &mut Vec<V>, items: Vec<V>, importing: bool) -> Result<()> {
    ensure!(!items.is_empty(), "empty list");
    for mut list in items {
        let url = cfg::list_url(list["url"].as_str().context("missing URL")?)?;
        if importing {
            list.as_object_mut().unwrap().remove("trusted");
        } else if list["trusted"] == true {
            ensure!(url.scheme() == "https", "trusted lists require HTTPS");
        }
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
        "SetFilterListTrust" => {
            let trust = p["trusted"].as_bool().context("invalid trust setting")?;
            let url = p["url"].as_str().context("missing URL")?;
            let list = lists
                .iter_mut()
                .find(|l| l["url"] == url && l["type"] == "custom")
                .context("unknown custom list")?;
            ensure!(
                !trust || cfg::list_url(url)?.scheme() == "https",
                "trusted lists require HTTPS"
            );
            list["trusted"] = json!(trust);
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
            settings: tokio::sync::Mutex::new(()),
            tx: broadcast::channel(512).0,
            quit: CancellationToken::new(),
            inner: Mutex::new(State {
                base,
                first,
                conf,
                over,
                active_proxy: V::Null,
                #[cfg(not(target_os = "linux"))]
                authority: None,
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
        if self.state().status["state"] == "starting" {
            return Ok(());
        }
        let _settings = self.settings.blocking_lock();
        if self.state().status["state"] != "off" || self.quit.is_cancelled() {
            return Ok(());
        }
        let mut s = self.state();
        let settings = cfg::read_conf()?;
        if settings != s.over {
            let base = s.base.clone();
            self.update(&mut s, base, settings)?;
        }
        cfg::check_ports(&s.conf["proxy"])?;
        drop(s);
        let desktops = platform::preflight()?;
        let mut s = self.state();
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
            s.status["listWarning"] = list_warning(&loaded.failed);
            s.status["refreshing"] = json!(false);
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
        let initial = s.status["state"] == "starting";
        if initial {
            s.status["waitingForSystem"] = json!(false);
        }
        s.job = Some(tokio::spawn(async move {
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
                if initial {
                    app.go_live(epoch, &conf, desktops, ready).await
                } else {
                    app.swap_engine(epoch, ready);
                    Ok(())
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
        desktops: Option<V>,
        ready: Ready,
    ) -> Result<()> {
        // Only one build can own the settings, including while it rolls back.
        let _settings = self.settings.lock().await;
        {
            let Some(mut s) = self.state_at(epoch) else {
                return Ok(());
            };
            s.status["waitingForSystem"] = json!(true);
        }
        let desktops = match desktops {
            Some(desktops) => desktops,
            None => tokio::task::block_in_place(platform::preflight)?,
        };
        let proxy = listen(&conf["proxy"]["port"]).await?;
        let pac = listen(&conf["proxy"]["pacPort"]).await?;
        let port = proxy.local_addr()?.port();
        let pac_url = format!(
            "http://127.0.0.1:{}/proxy.pac?v={}",
            pac.local_addr()?.port(),
            time::OffsetDateTime::now_utc().unix_timestamp_nanos()
        );
        let installed = conf["certmanager"]["caInstalled"] == true;
        let storage = conf["certmanager"]["keyStorage"].clone();
        let ca = tokio::task::block_in_place(|| platform::authority(installed, &storage))?;
        let Some(mut s) = self.state_at(epoch) else {
            return Ok(());
        };
        if !installed {
            s.base["certmanager"]["caInstalled"] = json!(true);
            cfg::write(&s.base)?;
            s.conf["certmanager"]["caInstalled"] = json!(true);
            self.notify("config")
        }
        drop(s);
        tokio::task::block_in_place(|| platform::apply(&desktops, &pac_url))?;
        let Some(mut s) = self.state_at(epoch) else {
            // A settings edit superseded this build while the system was asking for permission.
            return tokio::task::block_in_place(platform::restore);
        };
        s.active_proxy = conf["proxy"].clone();
        let desktop_warning = if desktops.as_array().is_some_and(Vec::is_empty) {
            format!(
                "No automatic setup on this desktop. Use resa run APP or set the app's HTTP and HTTPS proxy to 127.0.0.1:{port}."
            )
        } else {
            String::new()
        };
        s.engine = Some(ready.engine);
        s.status = json!({
            "state": "on",
            "activePort": port,
            "pac": pac_url,
            "builds": u8::from(ready.built),
            "desktopWarning": desktop_warning,
            "listWarning": list_warning(&ready.failed),
            "refreshing": ready.stale,
            "error": "",
        });
        ca.write_warnings(&mut s.status);
        #[cfg(not(target_os = "linux"))]
        {
            s.authority = Some(ca.clone());
        }
        self.watch_browsers(ca.clone(), s.session.clone());
        proxy::serve(self.clone(), proxy, pac, ca, s.session.clone());
        if ready.stale {
            self.refresh_lists(&s, epoch)
        }
        Ok(())
    }

    fn watch_browsers(self: &Arc<Self>, ca: Arc<platform::Authority>, session: CancellationToken) {
        let app = self.clone();
        tokio::spawn(async move {
            let mut last = None;
            let mut checked = Instant::now();
            loop {
                tokio::select! {
                    _ = session.cancelled() => return,
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                }
                let check = ca.clone();
                if checked.elapsed() >= Duration::from_secs(60) {
                    last = None;
                    checked = Instant::now();
                }
                let Ok((snapshot, changed)) = tokio::task::spawn_blocking(move || {
                    let changed = check.recheck(&mut last);
                    (last, changed)
                })
                .await
                else {
                    return;
                };
                last = snapshot;
                if !changed {
                    continue;
                }
                app.browser_status(&ca, &session);
            }
        });
    }

    pub fn browser_status(&self, ca: &platform::Authority, session: &CancellationToken) {
        let mut s = self.state();
        if session.is_cancelled() {
            return;
        }
        ca.write_warnings(&mut s.status);
        self.notify("status");
    }

    fn swap_engine(self: &Arc<Self>, epoch: u64, ready: Ready) {
        let Some(mut s) = self.state_at(epoch) else {
            return;
        };
        s.engine = Some(ready.engine);
        s.status["builds"] = json!(s.status["builds"].as_u64().unwrap_or_default() + 1);
        s.status["error"] = json!("");
        s.status["listWarning"] = list_warning(&ready.failed);
        s.status["refreshing"] = json!(ready.stale);
        if ready.stale {
            self.refresh_lists(&s, epoch)
        }
    }

    pub fn stop(self: &Arc<Self>) -> Result<()> {
        tokio::task::block_in_place(|| {
            let _settings = self.settings.blocking_lock();
            let restore = if self.state().status["state"] == "on" {
                platform::restore()
            } else {
                Ok(())
            };
            // If authorization was canceled, the Mac may still be using these ports.
            if restore.is_ok() || !cfg!(target_os = "macos") {
                #[cfg(not(target_os = "linux"))]
                {
                    let ca = self.state().authority.take();
                    if let Some(ca) = ca {
                        ca.close();
                    }
                }
                self.pause();
            }
            restore
        })
    }

    fn pause(self: &Arc<Self>) {
        let mut s = self.state();
        s.epoch += 1;
        if let Some(job) = s.job.take() {
            if !job.is_finished() {
                s.engine = None
            }
            job.abort()
        }
        s.session.cancel();
        if !s.exceptions.is_empty()
            || s.status["refreshing"] == true
            || s.status["listWarning"]
                .as_str()
                .is_some_and(|msg| !msg.is_empty())
            || s.status["error"]
                .as_str()
                .is_some_and(|msg| !msg.is_empty())
        {
            s.engine = None
        }
        s.exceptions.clear();
        s.passthrough.clear();
        s.pending.clear();
        s.active_proxy = V::Null;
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
    }

    fn update(self: &Arc<Self>, s: &mut State, base: V, over: V) -> Result<()> {
        let next = cfg::effective(&base, &over);
        cfg::check_ports(&next["proxy"])?;
        let client = (next["dns"] != s.conf["dns"])
            .then(|| dns::client(&next["dns"]))
            .transpose()?;
        if base != s.base {
            cfg::write(&base)?
        }
        if let Some(client) = client {
            s.client = client;
        }
        let rebuild = next["filter"] != s.conf["filter"];
        let live = s.status["state"] == "on";
        let proxy = if live {
            &s.active_proxy
        } else {
            &s.conf["proxy"]
        };
        let changed = ["port", "pacPort", "ignoredHosts"]
            .iter()
            .any(|key| next["proxy"][*key] != proxy[*key]);
        s.conf = next;
        s.base = base;
        s.over = over;
        if rebuild || (changed && s.status["state"] == "starting") {
            s.paused = None;
            if live || s.status["state"] == "starting" {
                self.build(s, None, lists::Mode::Cached)
            } else {
                s.engine = None
            }
        }
        if live {
            s.status["proxyWarning"] = json!(if changed {
                "Restart protection to apply proxy changes."
            } else {
                ""
            });
        }
        self.notify("config");
        self.notify("status");
        Ok(())
    }

    pub fn reload(self: &Arc<Self>) -> Result<()> {
        let over = cfg::read_conf()?;
        let mut s = self.state();
        let base = s.base.clone();
        self.update(&mut s, base, over)?;
        s.status["warning"] = json!("");
        Ok(())
    }

    pub async fn watch(self: Arc<Self>) {
        let mut last = fs::read(cfg::file()).ok();
        let mut refresh = Instant::now();
        let mut fallback = false;
        let mut network = platform::network();
        loop {
            tokio::time::sleep(Duration::from_millis(800)).await;
            let current = platform::network();
            if network != current {
                let mut s = self.state();
                if let Ok(client) = dns::client(&s.conf["dns"]) {
                    s.client = client;
                    network = current;
                }
            }
            let using_system = self.state().client.fallback();
            if using_system != fallback {
                fallback = using_system;
                self.notify("status");
            }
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

    fn change_ca(self: &Arc<Self>, storage: Option<&V>) -> Result<()> {
        let _settings = self.settings.blocking_lock();
        let manager = {
            let s = self.state();
            ensure!(s.status["state"] == "off", "stop protection first");
            s.conf["certmanager"].clone()
        };
        if let Some(value) = storage {
            if value == &manager["keyStorage"] {
                return Ok(());
            }
            platform::storage(value, &manager)?;
        } else {
            let legacy = cfg::dir().join("legacy-ca");
            platform::uninstall(legacy.exists(), &manager)?;
            if legacy.exists() {
                fs::remove_file(legacy)?
            }
        }
        let mut s = self.state();
        let mut base = s.base.clone();
        let over = s.over.clone();
        if let Some(value) = storage {
            base["certmanager"]["keyStorage"] = value.clone();
        }
        base["certmanager"]["caInstalled"] = json!(false);
        self.update(&mut s, base, over)
    }

    pub fn call(self: &Arc<Self>, name: &str, p: &V) -> Result<V> {
        match name {
            "StartProxy" => {
                tokio::task::block_in_place(|| self.start())?;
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
            "SetAutostart" => {
                let on = p["value"].as_bool().context("expected boolean")?;
                tokio::task::block_in_place(|| system::autostart(on))?;
                self.notify("config");
                self.notify("status");
                return Ok(V::Null);
            }
            "SetCAKeyStorage" | "UninstallCA" => {
                let storage = (name == "SetCAKeyStorage").then_some(&p["value"]);
                tokio::task::block_in_place(|| self.change_ca(storage))?;
                return Ok(V::Null);
            }
            "OpenLogsDirectory" => {
                let logs = cfg::data().join("logs");
                fs::create_dir_all(&logs)?;
                let mut opener = std::process::Command::new(system::OPEN).arg(logs).spawn()?;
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
            "Status" => {
                return Ok(status_view(
                    &s.status,
                    &s.history,
                    &conf["dns"],
                    s.client.fallback(),
                ));
            }
            "GetConfig" => {
                if p["filterOnly"] == true {
                    let filter = &conf["filter"];
                    return Ok(json!({"lists":filter["filterLists"], "rules":filter["rules"]}));
                }
                let (conf, first) = (conf.clone(), s.first);
                drop(s);
                let mut view =
                    tokio::task::block_in_place(|| cfg::view(&conf, first, &p["languages"]));
                view["managed"] = json!(over.as_object().unwrap().keys().collect::<Vec<_>>());
                return Ok(view);
            }
            "GetActivity" | "GetRecentActivity" => {
                return Ok(s.history.rows(name == "GetRecentActivity"));
            }
            "ExportDebugData" => {
                let data = json!({
                    "version": cfg::VERSION,
                    "platform": std::env::consts::OS,
                    "server": conf["dns"]["server"],
                    "networkRules": s.engine.as_deref().map(Engine::network_rule_count),
                    "lists": conf["filter"]["filterLists"].as_array().unwrap().len(),
                });
                return Ok(data.to_string().into());
            }
            "ExportCustomFilterLists" => {
                export_lists(&conf["filter"]["filterLists"], &p["path"])?;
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
            "SetRouting" => {
                for (key, field) in [("routing", "mode"), ("apps", "appPaths")] {
                    if v[field] == conf["proxy"]["routing"][field] {
                        continue;
                    }
                    unmanaged(&over, key)?;
                    cfg::edit(&mut base, key, &v[field])?;
                }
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
            | "SetFilterListTrust"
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

#[cfg(all(test, target_os = "linux"))]
#[path = "native_test.rs"]
mod native_test;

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
    fn imports_cannot_grant_script_permission() {
        let mut lists = vec![json!({"url":"https://known.test", "trusted":true})];
        let items = vec![
            json!({"url":"https://known.test", "trusted":false}),
            json!({"url":"https://new.test", "trusted":true, "enabled":true}),
        ];
        add_lists(&mut lists, items, true).unwrap();
        assert_eq!(lists.len(), 2);
        assert_eq!(lists[0]["trusted"], true);
        assert_eq!(lists[1]["enabled"], true);
        assert_ne!(lists[1]["trusted"], true);
    }

    #[test]
    fn permission_is_reversible_and_requires_https() {
        let mut lists = Vec::new();
        for url in ["https://list.test", "http://list.test"] {
            add_lists(&mut lists, vec![json!({"url":url, "trusted":true})], true).unwrap();
            let set = |lists: &mut Vec<V>, trusted| {
                change_lists(
                    lists,
                    "SetFilterListTrust",
                    &json!({"url":url,"trusted":trusted}),
                )
            };
            assert_eq!(set(&mut lists, true).is_ok(), url.starts_with("https:"));
            assert_eq!(
                lists.last().unwrap()["trusted"] == true,
                url.starts_with("https:")
            );
            set(&mut lists, false).unwrap();
            assert_eq!(lists.last().unwrap()["trusted"], false);
            assert_eq!(lists.last().unwrap()["enabled"], true);
        }
    }

    #[test]
    fn explicit_proxy_respects_pac_exclusions() {
        let _ = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider().install_default();
        let state = State {
            conf: json!({"proxy":{"ignoredHosts":["private.example"]}}),
            client: dns::client(&json!({"server":"system"})).unwrap(),
            engine: None,
            exceptions: HashSet::new(),
            passthrough: HashSet::new(),
            pending: HashMap::new(),
            base: V::Null,
            over: V::Null,
            active_proxy: V::Null,
            #[cfg(not(target_os = "linux"))]
            authority: None,
            first: false,
            status: idle(),
            history: Activity::default(),
            job: None,
            session: CancellationToken::new(),
            paused: None,
            epoch: 0,
        };
        let process = json!({"diskPath":"/usr/bin/curl"});
        let pac = platform::pac(3128, &state.conf);
        for domain in [
            "proton.me",
            "private.example",
            "gov.vn",
            "vietcombank.com.vn",
            "bidv.com.vn",
            "agribank.com.vn",
            "vietinbank.vn",
            "momo.vn",
            "zalopay.vn",
            "vnpayment.vn",
            "napas.com.vn",
        ] {
            assert!(pac.contains(domain), "{domain}");
            assert!(state.tunneled(&process, domain), "{domain}");
            assert!(state.tunneled(&process, &format!("api.{domain}.").to_uppercase()));
            assert!(!state.tunneled(&process, &format!("{domain}.test")));
            assert!(!state.tunneled(&process, &format!("bad{domain}")));
        }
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
                false,
            );
            view["dnsStatus"]["mode"].clone()
        };
        assert_eq!(mode("on", "quad9"), "active");
        assert_eq!(mode("off", "quad9"), "");
        assert_eq!(mode("on", "custom"), "");
    }
}
