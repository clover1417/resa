#[path = "resa/art.rs"]
mod art;
use anyhow::{Context, Result, bail, ensure};
use crossterm::{
    cursor::{Hide, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use resa_core::config as cfg;
use serde_json::{Value as V, json};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, IsTerminal, Write},
    os::unix::{fs::OpenOptionsExt, net::UnixStream, process::CommandExt},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const HELP: &str = "resa   Resa eats stinky ads

  resa                    Live terminal view
  resa gui                Open the Qt desktop
  resa on | off           Start or pause protection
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

  Space switches protection. Tab shows rules. Q leaves the view.";
fn connect(start: bool) -> Result<UnixStream> {
    let socket = cfg::socket()?;
    let open = || UnixStream::connect(&socket);
    let stream = match open() {
        Ok(s) => s,
        Err(e) if !start => return Err(e.into()),
        Err(_) => {
            let mut child = Command::new(env::current_exe()?.with_file_name("resa-core"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .process_group(0)
                .spawn()?;
            let until = Instant::now() + Duration::from_secs(4);
            loop {
                if let Ok(s) = open() {
                    break s;
                }
                ensure!(
                    child.try_wait()?.is_none() && Instant::now() < until,
                    "could not start resa-core"
                );
                thread::sleep(Duration::from_millis(50))
            }
        }
    };
    stream.set_read_timeout(Some(Duration::from_secs(6)))?;
    Ok(stream)
}
struct Rpc(BufReader<UnixStream>);
impl Rpc {
    fn get(&mut self, method: &str) -> Result<V> {
        writeln!(
            self.0.get_mut(),
            "{}",
            json!({"id":1,"jsonrpc":"2.0","method":method,"params":{}})
        )?;
        let mut line = String::new();
        loop {
            line.clear();
            ensure!(self.0.read_line(&mut line)? > 0, "resa-core disconnected");
            let mut reply: V = serde_json::from_str(&line)?;
            if reply["id"] != 1 {
                continue;
            }
            if let Some(message) = reply["error"]["message"].as_str() {
                bail!("{}", clean(message, 200))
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
fn status(v: &V) -> String {
    let port = if v["activePort"].as_u64().unwrap_or(0) > 0 {
        format!(" · 127.0.0.1:{}", v["activePort"])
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
fn init() -> Result<()> {
    fs::create_dir_all(cfg::dir())?;
    if !cfg::file().exists() {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(cfg::file())?
            .write_all(cfg::EXAMPLE.as_bytes())?;
    }
    Ok(())
}
fn edit() -> Result<()> {
    init()?;
    let editor = env::var("VISUAL")
        .or_else(|_| env::var("EDITOR"))
        .unwrap_or_else(|_| "vi".into());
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
#[derive(Default)]
struct View {
    index: usize,
    rules: bool,
    blocked: bool,
    detail: bool,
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
        self.motion = cfg::read_conf().unwrap_or_default()["motion"] != false
            && env::var_os("RESA_NO_MOTION").is_none();
        self.conf = rpc.get("GetConfig")?;
        self.rows = rpc.get("GetActivity")?;
        Ok(())
    }
    fn draw(&mut self, banner: &mut art::Banner) -> Result<()> {
        let (cols, rows) = terminal::size()?;
        let (w, h) = (cols as usize, rows as usize);
        let mut lines = vec![String::new(); h];
        if w < 60 || h < 16 {
            if h > 0 {
                lines[0] = clean(&status(&self.status), w.saturating_sub(1))
            }
        } else {
            let on = self.status["state"] == "on";
            let color = if on { MINT } else { AMBER };
            let state = string(&self.status, "state").to_ascii_uppercase();
            let address = if on {
                format!("127.0.0.1:{}", self.status["activePort"])
            } else {
                String::new()
            };
            let dns = clean(string(&self.conf["dns"], "server"), 12);
            let info = format!("DNS  {dns}");
            let left = format!("●  Protection {state}   {address}");
            let gap = " ".repeat(w.saturating_sub(6 + info.width() + left.width()));
            lines[6] = format!(
                "   {color}●  {INK}Protection {color}{state}   {DIM}{address}{gap}DNS  {INK}{dns}"
            );
            let seen = self.status["seen"].as_u64().unwrap_or(0);
            let count = self.status["blocked"].as_u64().unwrap_or(0);
            let ratio = count as f64 * 100. / seen.max(1) as f64;
            let right = format!("{count} blocked   {seen} requests   {ratio:.1}%");
            let label = if self.rules {
                "Personal rules"
            } else if self.blocked {
                "Blocked only"
            } else {
                "Activity"
            };
            let gap = " ".repeat(w.saturating_sub(label.len() + right.len() + 6));
            lines[8] = format!(
                "   {AMBER}{label}{gap}{RED}{count} {DIM}blocked   {INK}{seen} {DIM}requests   {AMBER}{ratio:.1}%"
            );
            if label.len() + right.len() + 6 > w {
                lines[8] = format!(
                    "   {AMBER}{label}    {RED}{count} {DIM}blocked   {INK}{seen} {DIM}requests"
                );
            }
            lines[9] = format!("   {DIM}{}", "─".repeat(w - 6));
            let items = if self.rules {
                &self.conf["rules"]
            } else {
                &self.rows
            };
            let rows = items
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| self.rules || !self.blocked || r["kind"] == "block")
                .collect::<Vec<_>>();
            self.index = self.index.min(rows.len().saturating_sub(1));
            let detail = self.detail && !self.rules && !rows.is_empty() && h >= 19;
            let visible = h - 13 - if detail { 3 } else { 0 };
            let start = self.index.saturating_sub(visible - 1);
            if rows.is_empty() {
                lines[11] = format!(
                    "  {DIM}{}",
                    if self.rules {
                        "No personal rules. Press E to edit resa.conf."
                    } else if on {
                        "Waiting for a request…"
                    } else {
                        "Press Space to start filtering."
                    }
                )
            }
            for (i, row) in rows.iter().enumerate().skip(start).take(visible) {
                let cursor = if i == self.index {
                    format!("{FOCUS}{AMBER} ▸ ")
                } else {
                    "   ".into()
                };
                let text = if self.rules {
                    format!("{INK}{}", clean(row.as_str().unwrap_or(""), w - 6))
                } else {
                    let (col, label) = match string(row, "kind") {
                        "block" => (RED, "Blocked"),
                        "allow" => (MINT, "Allowed"),
                        "modify" => (AMBER, "Modified"),
                        _ => (AMBER, "Redirect"),
                    };
                    let resource = pad(&resource(row), w - 33);
                    let name = clean(string(&row["process"], "name"), 14);
                    format!("{col}{label:<10} {INK}{resource}  {DIM}{name}")
                };
                lines[10 + i - start] = format!("{cursor}{text}");
            }
            if detail {
                let selected = rows[self.index];
                let rule = &selected["rules"][0];
                let list = string(rule, "filterName");
                let context = if list.is_empty() { "Request" } else { list };
                let text = if list.is_empty() {
                    string(selected, "url")
                } else {
                    string(rule, "rawRule")
                };
                lines[h - 6] = format!("   {DIM}{}", "─".repeat(w - 6));
                lines[h - 5] = format!(
                    "   {AMBER}{}   {INK}{}",
                    clean(context, 20),
                    clean(text, w - 29)
                );
            }
            let warning = [
                self.note.as_str(),
                string(&self.status, "error"),
                string(&self.status, "warning"),
            ]
            .into_iter()
            .find(|s| !s.is_empty());
            lines[h - 3] = if let Some(s) = warning {
                format!("  {AMBER}{}", clean(s, w - 4))
            } else {
                format!(
                    "   {DIM}{}",
                    clean(
                        &cfg::file().display().to_string().replacen(
                            &env::var("HOME").unwrap_or_default(),
                            "~",
                            1
                        ),
                        w - 4
                    )
                )
            };
            let tab = if self.rules { "activity" } else { "rules" };
            let more = if w >= 85 {
                format!("    {AMBER}B {INK}blocked    {AMBER}↵ {INK}detail    {AMBER}R {INK}reload")
            } else {
                String::new()
            };
            lines[h - 2] = format!(
                "   {AMBER}Space {INK}toggle    {AMBER}Tab {INK}{tab}{more}    {AMBER}E {INK}edit    {AMBER}Q {INK}exit"
            );
        }
        let mut buf = String::new();
        let reset = self.width != w || self.last.len() != h;
        if reset {
            buf.push_str("\x1b[2J");
        }
        for (i, l) in lines.iter().enumerate() {
            if self.width == w && self.last.len() == h && self.last.get(i) == Some(l) {
                continue;
            }
            buf.push_str(&format!("\x1b[{};1H{BG}{INK}{l}\x1b[K", i + 1))
        }
        if w >= 60 && h >= 16 {
            let frame = if self.motion { self.frame } else { 0 };
            banner.paint(&mut buf, w, self.status["state"] == "on", frame, reset)?;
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
    ensure!(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "use resa status outside a terminal"
    );
    let mut banner = art::Banner::new()?;
    let mut screen = Screen::enter()?;
    let mut view = View {
        motion: cfg::read_conf().unwrap_or_default()["motion"] != false
            && env::var_os("RESA_NO_MOTION").is_none(),
        ..Default::default()
    };
    let mut refresh = Instant::now() - Duration::from_secs(1);
    loop {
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
        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => break,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,
            KeyCode::Up | KeyCode::Char('k') => view.index = view.index.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => view.index += 1,
            KeyCode::Enter if !view.rules => view.detail = !view.detail,
            KeyCode::Char('l') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                view.last.clear()
            }
            KeyCode::Tab | KeyCode::BackTab => {
                view.rules = !view.rules;
                view.index = 0
            }
            KeyCode::Char('b' | 'B') => {
                view.blocked = !view.blocked;
                view.rules = false;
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
                view.motion = cfg::read_conf().unwrap_or_default()["motion"] != false
                    && env::var_os("RESA_NO_MOTION").is_none();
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
                if let Err(e) = rpc.get(cmd) {
                    view.note = e.to_string()
                }
                refresh = Instant::now() - Duration::from_secs(1);
            }
            _ => {}
        }
    }
    Ok(())
}
fn main() -> Result<()> {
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
            let bin = env::current_exe()?.with_file_name("resa-desktop");
            ensure!(
                bin.is_file(),
                "Resa desktop is missing. Run make install for Qt or use resa tui."
            );
            return Err(Command::new(bin)
                .args(args.iter().skip(usize::from(cmd == "gui")))
                .exec()
                .into());
        }
        "-h" | "--help" | "help" => {
            println!("{HELP}");
            return Ok(());
        }
        "--version" | "version" => {
            println!(
                "Resa {}",
                option_env!("RESA_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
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
        "tui" | "status" | "on" | "off" | "quit" | "log" | "rules" | "lists" | "reload" => {}
        _ => bail!("{HELP}"),
    }
    let json_allowed = matches!(cmd, "log" | "on" | "off" | "status");
    ensure!(
        args.len() <= 1 || (json_allowed && args.len() == 2 && sub == "--json"),
        "unexpected argument; see resa --help"
    );
    let socket = match connect(matches!(cmd, "tui" | "on" | "rules" | "lists")) {
        Ok(s) => s,
        Err(e)
            if matches!(cmd, "status" | "off" | "quit")
                && e.downcast_ref::<io::Error>().is_some_and(|e| {
                    matches!(
                        e.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                    )
                }) =>
        {
            if sub == "--json" {
                println!("{}", json!({"state":"off","running":false}))
            } else {
                println!("Protection off · core idle")
            }
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    let mut rpc = Rpc(BufReader::new(socket));
    match cmd {
        "tui" => terminal_ui(rpc)?,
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
            let config = rpc.get("GetConfig")?;
            for list in config["lists"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|l| l["enabled"] == true)
            {
                println!("{}", clean(string(list, "url"), 4096))
            }
        }
        "rules" => {
            for rule in cfg::strings(&rpc.get("GetConfig")?["rules"]) {
                println!("{}", clean(rule, 4096))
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
            let start = Instant::now();
            let v = loop {
                let v = rpc.get("Status")?;
                if cmd != "on" || v["state"] != "starting" {
                    break v;
                }
                ensure!(
                    start.elapsed() < Duration::from_secs(90),
                    "still starting; check resa status"
                );
                thread::sleep(Duration::from_millis(120))
            };
            if cmd == "on" && v["state"] != "on" {
                bail!("{}", clean(string(&v, "error"), 300))
            }
            if sub == "--json" {
                println!("{v}")
            } else {
                println!("{}", status(&v));
                for k in ["warning", "error"] {
                    if let Some(s) = v[k].as_str().filter(|s| !s.is_empty()) {
                        println!("{}", clean(s, 200))
                    }
                }
            }
        }
    }
    Ok(())
}
