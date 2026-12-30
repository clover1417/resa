#[path = "resa/art.rs"]
mod art;
use anyhow::{Context, Result, bail, ensure};
use crossterm::{
    cursor::{Hide, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use resa_core::{config as cfg, system};
#[cfg(unix)]
use std::os::unix::{net::UnixStream as Connection, process::CommandExt};
#[cfg(windows)]
type Connection = fs::File;
use serde_json::{Value as V, json};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, ErrorKind, IsTerminal, Read, Write},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const HELP: &str = "resa   Resa eats stinky ads

  resa                    Live terminal view
  resa tui                Open the live view explicitly
  resa gui                Open the Qt desktop
  resa on | off [--json]  Start or pause protection
  resa run APP [ARGS...]  Launch an app through the active proxy
  resa autostart [on|off] Check or change startup at login
  resa status [--json]    Show proxy, DNS and request counts
  resa log [--json]       Print recent decisions
  resa rules              Print effective personal rules
  resa lists              Print active filter list URLs
  resa config             Show the path to resa.conf
  resa config init        Create a commented example
  resa config edit        Open in $VISUAL or $EDITOR
  resa config check       Validate without starting the proxy
  resa reload             Apply the file now
  resa quit               Shut down the standalone service
  resa cleanup            Restore proxy settings and remove login and certificate trust

  Space toggles protection. Tab switches views. B filters blocks.
  Enter shows details. Left/Right page through rules. Home jumps to
  the newest request. E edits settings. R reloads. Q leaves the view.";

fn connect(start: bool) -> Result<Connection> {
    let socket = cfg::socket()?;
    #[cfg(unix)]
    let open = || Connection::connect(&socket);
    #[cfg(windows)]
    let open = || {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(0x00010000)
            .open(&socket)
    };
    let stream = match open() {
        Ok(s) => s,
        Err(e) if !start => return Err(e.into()),
        Err(_) => {
            let mut daemon = Command::new(system::sibling("resa-core")?);
            #[cfg(unix)]
            daemon.process_group(0);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                daemon.creation_flags(0x08000200);
            }
            let mut child = daemon
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            let mut waiting = Instant::now();
            loop {
                if let Ok(s) = open() {
                    break s;
                }
                // Crash recovery runs before the core opens its socket.
                if cfg!(target_os = "macos") && cfg::data().join("proxy-owner.plist").exists() {
                    waiting = Instant::now();
                }
                ensure!(
                    child.try_wait()?.is_none() && waiting.elapsed() < Duration::from_secs(4),
                    "could not start resa-core"
                );
                thread::sleep(Duration::from_millis(50))
            }
        }
    };
    Ok(stream)
}

struct Rpc(BufReader<Connection>);

#[cfg(windows)]
trait RunCommand {
    fn exec(&mut self) -> io::Error;
}
#[cfg(windows)]
impl RunCommand for Command {
    fn exec(&mut self) -> io::Error {
        match self.status() {
            Ok(status) => std::process::exit(status.code().unwrap_or(1)),
            Err(err) => err,
        }
    }
}

impl Rpc {
    fn get(&mut self, method: &str) -> Result<V> {
        self.call(method, json!({}))
    }

    fn filter(&mut self) -> Result<V> {
        self.call("GetConfig", json!({"filterOnly":true}))
    }

    fn call(&mut self, method: &str, params: V) -> Result<V> {
        #[cfg(unix)]
        {
            let interactive = matches!(method, "StartProxy" | "StopProxy" | "Quit");
            self.0
                .get_ref()
                .set_read_timeout((!interactive).then_some(Duration::from_secs(6)))?;
        }
        writeln!(
            self.0.get_mut(),
            "{}",
            json!({"id":1,"jsonrpc":"2.0","method":method,"params":params})
        )?;
        let mut line = String::new();
        loop {
            line.clear();
            match self.0.read_line(&mut line) {
                Ok(0) => bail!("resa-core disconnected"),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    bail!("Resa took too long to answer. Please try again.")
                }
                Err(e) => return Err(e.into()),
                Ok(_) => {}
            }
            let mut reply: V = serde_json::from_str(&line)?;
            if reply["id"] != 1 {
                continue;
            }
            if let Some(message) = reply["error"]["message"].as_str() {
                bail!("{}", plain(message))
            }
            return Ok(reply["result"].take());
        }
    }
}

fn clean(s: &str, width: usize) -> String {
    let mut out = String::new();
    let mut pos = 0;
    for ch in s.chars().filter(|c| !c.is_control()) {
        pos += ch.width().unwrap_or_default();
        if pos > width {
            break;
        }
        out.push(ch)
    }
    out
}

fn plain(s: &str) -> String {
    clean(s, usize::MAX)
}

fn string<'a>(v: &'a V, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

fn host(v: &V) -> String {
    url::Url::parse(string(v, "url"))
        .ok()
        .and_then(|u| u.host_str().map(String::from))
        .unwrap_or_default()
}

fn resource(row: &V) -> String {
    url::Url::parse(string(row, "url"))
        .map(|u| format!("{}{}", u.host_str().unwrap_or_default(), u.path()))
        .unwrap_or_default()
}

fn resolver(v: &V) -> &str {
    let dns = &v["dnsStatus"];
    match string(dns, "mode") {
        "failing" => "system",
        "" if v["state"] == "on" => "system",
        "active" if dns["server"].is_null() => "encrypted",
        _ => string(dns, "server"),
    }
}

fn status(v: &V) -> String {
    let port = if v["activePort"].as_u64().unwrap_or(0) > 0 {
        let dns = plain(resolver(v));
        format!(" · 127.0.0.1:{} · DNS {dns}", v["activePort"])
    } else {
        String::new()
    };
    format!(
        "Protection {}{} · {} blocked / {} requests",
        string(v, "state"),
        port,
        v["blocked"],
        v["seen"]
    )
}

fn http_list(list: &V) -> Option<(String, String)> {
    if list["enabled"] != true || list["trusted"] != true {
        return None;
    }
    let address = string(list, "url");
    let url = cfg::list_url(address).ok()?;
    if url.scheme() != "http" {
        return None;
    }
    let name = string(list, "name").trim();
    let label = if name.is_empty() || name == address {
        format!("{}{}", url.origin().ascii_serialization(), url.path())
    } else {
        plain(name)
    };
    Some((format!("{:x}", Sha256::digest(address)), label))
}

fn http_list_notices(lists: &V, dir: &std::path::Path, mut out: impl Write) -> Result<()> {
    let mut affected = lists
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(http_list)
        .peekable();
    if affected.peek().is_none() {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    let mut receipts = system::private_file()
        .read(true)
        .append(true)
        .create(true)
        .open(dir.join("http-list-notices"))?;
    receipts.lock()?;
    let mut text = String::new();
    receipts.read_to_string(&mut text)?;
    let mut seen: std::collections::HashSet<_> = text.lines().map(str::to_owned).collect();
    for (id, name) in affected {
        if seen.insert(id.clone()) {
            writeln!(
                out,
                "Resa disabled custom JavaScript and CSS for {name} because the list uses HTTP. Blocking rules still work."
            )?;
            writeln!(receipts, "{id}")?;
        }
    }
    Ok(())
}

fn init() -> Result<()> {
    fs::create_dir_all(cfg::dir())?;
    if !cfg::file().exists() {
        system::private_file()
            .write(true)
            .create_new(true)
            .open(cfg::file())?
            .write_all(cfg::EXAMPLE.as_bytes())?;
    }
    Ok(())
}

fn edit() -> Result<()> {
    init()?;
    let editor = ["VISUAL", "EDITOR"]
        .into_iter()
        .filter_map(|name| env::var(name).ok())
        .find(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if cfg!(windows) {
                "notepad.exe".into()
            } else {
                "vi".into()
            }
        });
    let mut words = editor.split_whitespace();
    let status = Command::new(words.next().context("empty editor")?)
        .args(words)
        .arg(cfg::file())
        .status()?;
    ensure!(status.success(), "editor exited without saving");
    cfg::read_conf()?;
    Ok(())
}

struct Screen;

impl Screen {
    fn enter() -> Result<Self> {
        terminal::enable_raw_mode()?;
        let guard = Self;
        execute!(io::stdout(), EnterAlternateScreen, Hide)?;
        Ok(guard)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            crossterm::style::ResetColor,
            crossterm::terminal::Clear(crossterm::terminal::ClearType::All),
            Show,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}
const MINT: &str = "\x1b[38;2;123;231;203m";
const AMBER: &str = "\x1b[38;2;255;174;113m";
const RED: &str = "\x1b[38;2;255;125;140m";
const DIM: &str = "\x1b[38;2;158;165;200m";
const INK: &str = "\x1b[38;2;255;242;215m";
const BG: &str = "\x1b[48;2;19;21;40m";
const FOCUS: &str = "\x1b[48;2;43;48;77m";

fn pad(text: &str, width: usize) -> String {
    let s = clean(text, width);
    let extra = width.saturating_sub(s.width());
    format!("{s}{}", " ".repeat(extra))
}

fn motion_enabled() -> bool {
    cfg::read_conf().unwrap_or_default()["motion"] != false
        && env::var_os("RESA_NO_MOTION").is_none()
}

/// Smaller terminals get the status line alone.
fn has_room(w: usize, h: usize) -> bool {
    w >= 60 && h >= 16
}

// The banner owns the rows above STATE_ROW.
const STATE_ROW: usize = 6;
const TITLE_ROW: usize = 8;
const DIVIDER_ROW: usize = 9;
const LIST_ROW: usize = 10;
const DETAIL_ROWS: usize = 3;
const FOOTER_ROWS: usize = 3;

fn divider(w: usize) -> String {
    format!("   {DIM}{}", "─".repeat(w - 6))
}

fn activity_row(row: &V, w: usize) -> String {
    let (color, label) = match string(row, "kind") {
        "block" => (RED, "Blocked"),
        "allow" => (MINT, "Allowed"),
        "modify" => (AMBER, "Modified"),
        _ => (AMBER, "Redirect"),
    };
    let resource = pad(&resource(row), w - 33);
    let name = clean(string(&row["process"], "name"), 14);
    format!("{color}{label:<10} {INK}{resource}  {DIM}{name}")
}

fn detail_pages(row: &V, w: usize) -> Vec<String> {
    let mut pages = Vec::new();
    let mut add = |label: &str, text: &str| {
        let mut line = String::from("   ");
        let mut used = 0;
        for (color, part) in [(AMBER, label), (INK, "   "), (INK, text)] {
            line.push_str(color);
            for ch in part.chars().filter(|ch| !ch.is_control()) {
                let width = ch.width().unwrap_or_default();
                if used + width > w - 6 {
                    pages.push(line);
                    line = format!("   {color}");
                    used = 0;
                }
                used += width;
                line.push(ch);
            }
        }
        pages.push(line);
    };
    if let Some(rule) = row.as_str() {
        add("My rules", rule)
    } else if let Some(rules) = row["rules"].as_array().filter(|r| !r.is_empty()) {
        for rule in rules {
            add(string(rule, "filterName"), string(rule, "rawRule"))
        }
    } else {
        add("Request", string(row, "url"))
    }
    pages
}

#[derive(Default)]
struct View {
    index: usize,
    rules: bool,
    blocked: bool,
    detail: bool,
    page: usize,
    frame: usize,
    motion: bool,
    note: String,
    last: Vec<String>,
    width: usize,
    status: V,
    rows: V,
    conf: V,
}

impl View {
    fn refresh(&mut self, rpc: &mut Rpc) -> Result<()> {
        self.status = rpc.get("Status")?;
        self.motion = motion_enabled();
        self.conf = rpc.filter()?;
        self.replace_activity(rpc.get("GetActivity")?);
        Ok(())
    }

    fn replace_activity(&mut self, rows: V) {
        if self.rules || (self.index == 0 && !self.detail) {
            self.rows = rows;
            return;
        }
        let identity = |r: &V| (r["id"].as_u64(), r["time"].as_i64());
        let selected = self.items().get(self.index).copied().map(identity);
        self.rows = rows;
        if let Some(i) = self
            .items()
            .into_iter()
            .position(|r| Some(identity(r)) == selected)
        {
            self.index = i;
        } else {
            self.index = 0;
            self.detail = false;
            self.page = 0;
        }
    }

    fn on(&self) -> bool {
        self.status["state"] == "on"
    }

    fn items(&self) -> Vec<&V> {
        let source = if self.rules {
            &self.conf["rules"]
        } else {
            &self.rows
        };
        source
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| self.rules || !self.blocked || r["kind"] == "block")
            .collect()
    }

    fn visible_rows(&self, h: usize) -> usize {
        let details = if self.detail { DETAIL_ROWS } else { 0 };
        h.saturating_sub(LIST_ROW + FOOTER_ROWS + details).max(1)
    }

    fn state_line(&self, w: usize) -> String {
        let color = if self.on() { MINT } else { AMBER };
        let state = string(&self.status, "state").to_ascii_uppercase();
        let address = if self.on() {
            format!("127.0.0.1:{}", self.status["activePort"])
        } else {
            String::new()
        };
        let dns = clean(resolver(&self.status), 12);
        let left = format!("●  Protection {state}   {address}");
        let right = format!("DNS  {dns}");
        let gap = " ".repeat(w.saturating_sub(6 + left.width() + right.width()));
        format!("   {color}●  {INK}Protection {color}{state}   {DIM}{address}{gap}DNS  {INK}{dns}")
    }

    fn title_line(&self, w: usize) -> String {
        let label = if self.rules {
            "Personal rules"
        } else if self.blocked {
            "Blocked only"
        } else {
            "Activity"
        };
        let seen = self.status["seen"].as_u64().unwrap_or(0);
        let count = self.status["blocked"].as_u64().unwrap_or(0);
        let ratio = count as f64 * 100. / seen.max(1) as f64;
        let used = label.len() + format!("{count} blocked   {seen} requests   {ratio:.1}%").len();
        let totals = format!("{RED}{count} {DIM}blocked   {INK}{seen} {DIM}requests");
        if used + 6 > w {
            return format!("   {AMBER}{label}    {totals}");
        }
        let gap = " ".repeat(w - used - 6);
        format!("   {AMBER}{label}{gap}{totals}   {AMBER}{ratio:.1}%")
    }

    fn empty_message(&self) -> &'static str {
        if self.rules {
            "No personal rules. Press E to edit resa.conf."
        } else if self.blocked {
            "No blocked requests. Press B to show all."
        } else if self.on() {
            "Waiting for a request…"
        } else {
            "Press Space to start filtering."
        }
    }

    fn message_line(&self, w: usize) -> String {
        let warning = [
            self.note.as_str(),
            string(&self.status, "error"),
            string(&self.status, "warning"),
            string(&self.status["dnsStatus"], "error"),
        ]
        .into_iter()
        .find(|s| !s.is_empty());
        if let Some(text) = warning {
            if self.note.is_empty() && text.width() > w - 4 {
                let hint = "…  resa status";
                return format!("  {AMBER}{}{INK}{hint}", clean(text, w - 4 - hint.width()));
            }
            return format!("  {AMBER}{}", clean(text, w - 4));
        }
        let home = env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
        let path = cfg::file().display().to_string().replacen(&home, "~", 1);
        format!("   {DIM}{}", clean(&path, w - 4))
    }

    fn keys_line(&self, w: usize) -> String {
        let tab = if self.rules { "activity" } else { "rules" };
        let filter = if self.blocked { "all" } else { "blocks" };
        let mut keys = vec![("Space", "toggle"), ("Tab", tab)];
        if !self.rules {
            keys.push(("B", filter));
        }
        keys.extend([
            ("↵", "detail"),
            ("R", "reload"),
            ("E", "edit"),
            ("Q", "exit"),
        ]);
        let space = if w >= 88 {
            "    "
        } else if w >= 76 {
            "  "
        } else {
            keys[0].1 = "";
            keys[1].1 = "";
            " "
        };
        let labels = keys
            .into_iter()
            .map(|(key, action)| format!("{AMBER}{key} {INK}{action}"))
            .collect::<Vec<_>>();
        format!("   {}", labels.join(space))
    }

    /// The text of every row for a terminal of `w` by `h`.
    fn screen(&self, w: usize, h: usize) -> Vec<String> {
        let mut lines = vec![String::new(); h];
        if !has_room(w, h) {
            if let Some(first) = lines.first_mut() {
                *first = clean(&status(&self.status), w.saturating_sub(1))
            }
            return lines;
        }
        lines[STATE_ROW] = self.state_line(w);
        lines[TITLE_ROW] = self.title_line(w);
        lines[DIVIDER_ROW] = divider(w);
        let items = self.items();
        let selected = items.get(self.index).copied();
        let detail = selected.filter(|_| self.detail);
        let footer = h - FOOTER_ROWS;
        let visible = self.visible_rows(h);
        let start = self.index.saturating_sub(visible - 1);
        if items.is_empty() {
            lines[LIST_ROW + 1] = format!("  {DIM}{}", self.empty_message());
        }
        for (i, row) in items.iter().enumerate().skip(start).take(visible) {
            let cursor = if i == self.index {
                format!("{FOCUS}{AMBER} ▸ ")
            } else {
                "   ".into()
            };
            let text = if self.rules {
                format!("{INK}{}", clean(row.as_str().unwrap_or(""), w - 6))
            } else {
                activity_row(row, w)
            };
            lines[LIST_ROW + i - start] = format!("{cursor}{text}");
        }
        if let Some(row) = detail {
            let pages = detail_pages(row, w);
            let page = self.page.min(pages.len() - 1);
            if footer - DETAIL_ROWS > LIST_ROW {
                lines[footer - DETAIL_ROWS] = divider(w);
            }
            lines[footer - DETAIL_ROWS + 1] = pages[page].clone();
            if pages.len() > 1 {
                lines[footer - 1] = format!("   {DIM}← →   {} / {}", page + 1, pages.len());
            }
        }
        lines[footer] = self.message_line(w);
        lines[footer + 1] = self.keys_line(w);
        lines
    }

    fn draw(&mut self, banner: &mut art::Banner) -> Result<()> {
        let (cols, rows) = terminal::size()?;
        let (w, h) = (cols as usize, rows as usize);
        self.index = self.index.min(self.items().len().saturating_sub(1));
        let lines = self.screen(w, h);
        let mut buf = String::new();
        let reset = self.width != w || self.last.len() != h;
        if reset {
            buf.push_str("\x1b[2J");
        }
        for (i, line) in lines.iter().enumerate() {
            if !reset && self.last.get(i) == Some(line) {
                continue;
            }
            buf.push_str(&format!("\x1b[{};1H{BG}{INK}{line}\x1b[K", i + 1))
        }
        if has_room(w, h) {
            let frame = if self.motion { self.frame } else { 0 };
            banner.paint(&mut buf, w, self.on(), frame, reset)?;
        }
        self.last = lines;
        self.width = w;
        if self.motion {
            self.frame = self.frame.wrapping_add(1)
        }
        if buf.is_empty() {
            return Ok(());
        }
        buf.push_str("\x1b[0m");
        let mut stdout = io::stdout().lock();
        stdout.write_all(buf.as_bytes())?;
        stdout.flush()?;
        Ok(())
    }
}

fn terminal_ui(mut rpc: Rpc) -> Result<()> {
    let mut banner = art::Banner::new()?;
    let mut screen = Screen::enter()?;
    let mut view = View {
        motion: motion_enabled(),
        ..Default::default()
    };
    let mut refresh = Instant::now() - Duration::from_secs(1);
    #[cfg(not(target_os = "linux"))]
    let mut toggle: Option<thread::JoinHandle<Result<V>>> = None;
    loop {
        #[cfg(not(target_os = "linux"))]
        if let Some(done) = toggle.take_if(|t| t.is_finished()) {
            if let Err(e) = done.join().unwrap() {
                view.note = e.to_string()
            }
            refresh = Instant::now() - Duration::from_secs(1);
        }
        if refresh.elapsed() >= Duration::from_millis(650) {
            view.refresh(&mut rpc)?;
            refresh = Instant::now()
        }
        view.draw(&mut banner)?;
        if !event::poll(Duration::from_millis(if view.motion { 90 } else { 650 }))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        view.note.clear();
        let previous = view.index;
        let step = view.visible_rows(view.last.len());
        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => break,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,
            KeyCode::Up | KeyCode::Char('k') => view.index = view.index.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => view.index += 1,
            KeyCode::Home => view.index = 0,
            KeyCode::End => view.index = view.items().len().saturating_sub(1),
            KeyCode::PageUp => view.index = view.index.saturating_sub(step),
            KeyCode::PageDown => view.index += step,
            KeyCode::Enter if !view.items().is_empty() => {
                view.detail = !view.detail;
                view.page = 0;
            }
            KeyCode::Left => view.page = view.page.saturating_sub(1),
            KeyCode::Right if view.detail && view.width >= 60 => {
                if let Some(row) = view.items().get(view.index) {
                    view.page = (view.page + 1).min(detail_pages(row, view.width).len() - 1);
                }
            }
            KeyCode::Char('l') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                view.last.clear()
            }
            KeyCode::Tab | KeyCode::BackTab => {
                view.rules = !view.rules;
                view.detail = false;
                view.index = 0
            }
            KeyCode::Char('b' | 'B') => {
                view.blocked = !view.blocked;
                view.rules = false;
                view.detail = false;
                view.index = 0
            }
            KeyCode::Char(' ' | 'r' | 'R' | 'e' | 'E') => {
                if matches!(key.code, KeyCode::Char('e' | 'E')) {
                    drop(screen);
                    let result = edit();
                    screen = Screen::enter()?;
                    view.last.clear();
                    if let Err(e) = result {
                        view.note = e.to_string();
                        continue;
                    }
                }
                view.motion = motion_enabled();
                view.last.clear();
                let cmd = if key.code == KeyCode::Char(' ') {
                    if view.status["state"] == "off" {
                        "StartProxy"
                    } else {
                        "StopProxy"
                    }
                } else {
                    "Reload"
                };
                #[cfg(not(target_os = "linux"))]
                if key.code == KeyCode::Char(' ') {
                    // Keep reading status and keys while the system waits for a password.
                    toggle.get_or_insert_with(|| {
                        thread::spawn(move || Rpc(BufReader::new(connect(false)?)).get(cmd))
                    });
                    continue;
                }
                if let Err(e) = rpc.get(cmd) {
                    view.note = e.to_string()
                }
                refresh = Instant::now() - Duration::from_secs(1);
            }
            _ => {}
        }
        if view.index != previous {
            view.page = 0;
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut raw = env::args_os().skip(1);
    if raw.next().as_deref() == Some(std::ffi::OsStr::new("run")) {
        let program = raw.next().context("use resa run APP [ARGS...]")?;
        let socket = connect(false).context("start protection with resa on first")?;
        let status = Rpc(BufReader::new(socket)).get("Status")?;
        ensure!(
            status["state"] == "on",
            "start protection with resa on first"
        );
        let port = status["activePort"]
            .as_u64()
            .context("missing proxy port")?;
        let proxy = format!("http://127.0.0.1:{port}");
        let error = Command::new(&program)
            .args(raw)
            .env(
                "auto_proxy",
                status["pac"].as_str().context("missing proxy script")?,
            )
            .env("http_proxy", &proxy)
            .env("https_proxy", &proxy)
            .env("HTTP_PROXY", &proxy)
            .env("HTTPS_PROXY", &proxy)
            .exec();
        return Err(error).with_context(|| format!("cannot launch {}", program.to_string_lossy()));
    }
    let args = env::args().skip(1).collect::<Vec<_>>();
    let cmd = args.first().map(String::as_str).unwrap_or(
        if io::stdin().is_terminal() && io::stdout().is_terminal() {
            "tui"
        } else {
            "gui"
        },
    );
    let sub = args.get(1).map(String::as_str).unwrap_or("");
    match cmd {
        "gui" | "--hidden" | "--start" | "--window" | "-start" | "-hidden" => {
            let bin = system::sibling(if cfg!(target_os = "macos") {
                "Resa"
            } else {
                "resa-desktop"
            })?;
            let starts = |a: &String| matches!(a.as_str(), "--start" | "-start");
            let hidden = |a: &String| matches!(a.as_str(), "--hidden" | "-hidden");
            if !bin.is_file()
                && args.iter().any(starts)
                && args.iter().all(|a| starts(a) || hidden(a))
            {
                if let Ok(socket) = connect(false) {
                    Rpc(BufReader::new(socket)).get("StartProxy")?;
                    return Ok(());
                }
                return Err(Command::new(system::sibling("resa-core")?)
                    .arg("--start")
                    .exec()
                    .into());
            }
            ensure!(
                bin.is_file(),
                "Resa desktop is missing. Run make install for Qt or use resa tui."
            );
            let mut desktop = Command::new(bin);
            desktop.args(args.iter().skip(usize::from(cmd == "gui")));
            #[cfg(windows)]
            {
                desktop.spawn()?;
                return Ok(());
            }
            #[cfg(unix)]
            return Err(desktop.exec().into());
        }
        "-h" | "--help" | "help" => {
            println!("{HELP}");
            return Ok(());
        }
        "--version" | "version" => {
            println!("Resa {}", cfg::VERSION);
            return Ok(());
        }
        "cleanup" => {
            if let Ok(socket) = connect(false) {
                Rpc(BufReader::new(socket)).get("Quit")?;
                let deadline = Instant::now() + Duration::from_secs(10);
                while connect(false).is_ok() {
                    ensure!(
                        Instant::now() < deadline,
                        "quit the desktop app before cleanup"
                    );
                    thread::sleep(Duration::from_millis(100));
                }
            }
            let output = Command::new(system::sibling("resa-core")?)
                .arg("--cleanup")
                .output()?;
            ensure!(
                output.status.success(),
                "cleanup failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            return Ok(());
        }
        "config" => {
            ensure!(args.len() <= 2, "unexpected argument; see resa --help");
            match sub {
                "" | "path" => {}
                "init" => init()?,
                "edit" => edit()?,
                "check" => {
                    cfg::read_conf()?;
                    ensure!(cfg::file().exists(), "run resa config init first");
                    println!("Valid settings");
                }
                _ => bail!("use resa config [init|edit|check]"),
            }
            println!("{}", cfg::file().display());
            return Ok(());
        }
        "tui" => ensure!(
            io::stdin().is_terminal() && io::stdout().is_terminal(),
            "use resa status outside a terminal"
        ),
        "status" | "on" | "off" | "quit" | "log" | "rules" | "lists" | "reload" | "autostart" => {}
        _ => bail!("{HELP}"),
    }
    let valid_sub = match cmd {
        "log" | "on" | "off" | "status" => sub == "--json",
        "autostart" => matches!(sub, "on" | "off"),
        _ => false,
    };
    ensure!(
        args.len() <= 1 || (args.len() == 2 && valid_sub),
        "unexpected argument; see resa --help"
    );
    let start = matches!(cmd, "tui" | "on" | "rules" | "lists" | "autostart");
    let socket = match connect(start) {
        Ok(s) => s,
        Err(e)
            if matches!(cmd, "status" | "off" | "quit" | "log")
                && e.downcast_ref::<io::Error>().is_some_and(|e| {
                    matches!(
                        e.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                    )
                }) =>
        {
            if cmd == "log" {
                if sub == "--json" {
                    println!("[]")
                }
            } else if sub == "--json" {
                println!("{}", json!({"state":"off","running":false}))
            } else {
                println!("Protection off · core idle");
                if cmd == "status"
                    && let Ok(lists) = cfg::saved_lists()
                {
                    http_list_notices(&lists, &cfg::data(), io::stdout().lock())?;
                }
            }
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    let mut rpc = Rpc(BufReader::new(socket));
    match cmd {
        "tui" => terminal_ui(rpc)?,
        "autostart" => {
            if !sub.is_empty() {
                rpc.call("SetAutostart", json!({"value":sub == "on"}))?;
            }
            let enabled = rpc.get("GetConfig")?["autostart"] == true;
            println!("Start at login: {}", if enabled { "on" } else { "off" })
        }
        "log" => {
            let rows = rpc.get("GetActivity")?;
            if sub == "--json" {
                println!("{rows}")
            } else {
                for row in rows.as_array().unwrap() {
                    println!("{:9} {}", clean(string(row, "kind"), 9), host(row))
                }
            }
        }
        "lists" => {
            let config = rpc.filter()?;
            for list in config["lists"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|l| l["enabled"] == true)
            {
                println!("{}", plain(string(list, "url")))
            }
        }
        "rules" => {
            for rule in cfg::strings(&rpc.filter()?["rules"]) {
                println!("{}", plain(rule))
            }
        }
        "quit" => {
            rpc.get("Quit")?;
        }
        "reload" => {
            rpc.get("Reload")?;
            println!("Loaded {}", cfg::file().display())
        }
        _ => {
            if cmd == "on" {
                rpc.get("StartProxy")?;
            } else if cmd == "off" {
                rpc.get("StopProxy")?;
            }
            let mut loading = Duration::ZERO;
            let mut last = Instant::now();
            let v = loop {
                let v = rpc.get("Status")?;
                if cmd != "on" || v["state"] != "starting" {
                    break v;
                }
                if v["waitingForSystem"] != true {
                    loading += last.elapsed();
                }
                last = Instant::now();
                ensure!(
                    loading < Duration::from_secs(90),
                    "still starting; check resa status"
                );
                thread::sleep(Duration::from_millis(120))
            };
            if cmd == "on" && v["state"] != "on" {
                let error = string(&v, "error");
                ensure!(
                    !error.is_empty(),
                    "Protection was turned off during startup."
                );
                bail!("{}", plain(error))
            }
            if sub == "--json" {
                println!("{v}")
            } else {
                println!("{}", status(&v));
                if cmd == "status" {
                    let config = rpc.filter()?;
                    http_list_notices(&config["lists"], &cfg::data(), io::stdout().lock())?;
                }
                for message in [&v["warning"], &v["error"], &v["dnsStatus"]["error"]] {
                    if let Some(s) = message.as_str().filter(|s| !s.is_empty()) {
                        println!("{}", plain(s))
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_list_notice_is_persistent_and_per_url() {
        let dir = env::temp_dir().join(format!("resa-notices-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut lists = json!([
            {"name":"Home filters","url":"http://lists.test/home","enabled":true,"trusted":true},
            {"url":"http://lists.test/plain","enabled":true},
            {"url":"https://lists.test/secure","enabled":true,"trusted":true},
            {"url":"http://user:password@lists.test/disabled?token=secret","enabled":false,"trusted":true}
        ]);
        let show = |lists: &V| {
            let mut output = Vec::new();
            http_list_notices(lists, &dir, &mut output).unwrap();
            String::from_utf8(output).unwrap()
        };
        let message = show(&lists);
        assert!(message.contains("Home filters") && message.contains("HTTP"));
        assert!(message.contains("JavaScript") && message.contains("CSS"));
        assert_eq!(message.lines().count(), 1);
        assert!(show(&lists).is_empty());
        lists[3]["enabled"] = json!(true);
        let message = show(&lists);
        assert!(message.contains("http://lists.test/disabled"));
        assert!(!message.contains("Home filters"));
        assert!(!message.contains("password") && !message.contains("secret"));
        assert!(
            !fs::read_to_string(dir.join("http-list-notices"))
                .unwrap()
                .contains("lists.test")
        );
        fs::remove_dir_all(dir).unwrap();
    }

    fn view() -> View {
        let row = |kind: &str, host: &str| {
            json!({"kind": kind, "url": format!("https://{host}/a.js"),
                   "rules": [{"filterName": "My rules", "rawRule": "||ads.test^"}]})
        };
        View {
            status: json!({"state": "on", "activePort": 8080, "seen": 2, "blocked": 1,
                           "dnsStatus": {"mode": "active", "server": "quad9"}}),
            conf: json!({"dns": {"server": "quad9"}, "rules": []}),
            rows: json!([row("block", "ads.test"), row("allow", "site.test")]),
            ..Default::default()
        }
    }

    #[test]
    fn rows_start_under_the_divider() {
        let lines = view().screen(100, 24);
        assert_eq!(lines.len(), 24);
        assert!(lines[STATE_ROW].contains("127.0.0.1:8080"));
        assert!(lines[LIST_ROW].contains("ads.test/a.js"));
        assert!(lines[LIST_ROW + 1].contains("site.test/a.js"));
        assert!(lines[22].contains("toggle"));
    }

    #[test]
    fn blocked_only_hides_allowed_rows() {
        let view = View {
            blocked: true,
            ..view()
        };
        assert!(!view.screen(100, 24).concat().contains("site.test"));
    }

    #[test]
    fn details_sit_above_the_footer() {
        let view = View {
            detail: true,
            ..view()
        };
        assert!(view.screen(100, 24)[19].contains("||ads.test^"));
    }

    #[test]
    fn selection_follows_new_requests_until_a_row_is_opened() {
        let mut view = view();
        view.replace_activity(json!([{"id": 1, "time": 1}]));
        view.replace_activity(json!([{"id": 2, "time": 2}, {"id": 1, "time": 1}]));
        assert_eq!(view.index, 0);
        view.detail = true;
        view.replace_activity(json!([{"id": 3, "time": 3}, {"id": 2, "time": 2}]));
        assert_eq!(view.index, 1);
        assert!(view.detail);
        view.replace_activity(json!([{"id": 2, "time": 4}]));
        assert_eq!(view.index, 0);
        assert!(!view.detail);
    }

    #[test]
    fn all_rules_can_be_read_in_a_short_terminal() {
        let mut view = view();
        view.detail = true;
        view.rows[0]["rules"] = json!([
            {"filterName": "My rules", "rawRule": format!("{}$script", "界".repeat(24))},
            {"filterName": "Second list", "rawRule": "||another.test^"}
        ]);
        let page = |view: &View| view.screen(60, 16).join("\n");
        assert!(page(&view).contains("1 / 3"));
        assert!(page(&view).contains("ads.test/a.js"));
        view.page = 1;
        assert!(page(&view).contains("$script"));
        view.page = 2;
        assert!(page(&view).contains("||another.test^"));
        view.rules = true;
        view.conf["rules"] = json!([format!("||{}^$document", "a".repeat(55))]);
        view.page = 1;
        assert!(page(&view).contains("$document"));
    }

    #[test]
    fn shortcuts_fit_even_in_narrow_terminals() {
        let view = view();
        for width in 60..=100 {
            let mut line = view.keys_line(width);
            for code in [INK, AMBER] {
                line = line.replace(code, "");
            }
            assert!(line.width() < width, "{line:?} exceeds {width}");
            for label in ["B blocks", "↵ detail", "R reload"] {
                assert!(line.contains(label), "{line:?} is missing {label}");
            }
        }
    }

    #[test]
    fn dns_fallback_shows_the_resolver_in_use() {
        let mut view = view();
        assert!(status(&view.status).contains("DNS quad9"));
        view.status["dnsStatus"]["mode"] = json!("failing");
        view.status["dnsStatus"]["error"] = json!("Encrypted DNS unavailable");
        assert!(status(&view.status).contains("DNS system"));
        assert!(view.state_line(60).contains("system"));
        assert!(view.message_line(60).contains("Encrypted DNS unavailable"));
        view.status["warning"] = json!("Long warning. ".repeat(20));
        assert!(view.message_line(60).contains("resa status"));
    }

    #[test]
    fn a_small_terminal_shows_the_status_alone() {
        let lines = view().screen(40, 10);
        assert!(lines[0].starts_with("Protection on"));
        assert!(lines[1..].iter().all(String::is_empty));
    }
}
