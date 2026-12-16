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

fn detail_line(row: &V, w: usize) -> String {
    let rule = &row["rules"][0];
    let list = string(rule, "filterName");
    let (context, text) = if list.is_empty() {
        ("Request", string(row, "url"))
    } else {
        (list, string(rule, "rawRule"))
    };
    format!(
        "   {AMBER}{}   {INK}{}",
        clean(context, 20),
        clean(text, w - 29)
    )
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
        self.motion = motion_enabled();
        self.conf = rpc.get("GetConfig")?;
        self.rows = rpc.get("GetActivity")?;
        Ok(())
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

    fn state_line(&self, w: usize) -> String {
        let color = if self.on() { MINT } else { AMBER };
        let state = string(&self.status, "state").to_ascii_uppercase();
        let address = if self.on() {
            format!("127.0.0.1:{}", self.status["activePort"])
        } else {
            String::new()
        };
        let dns = clean(string(&self.conf["dns"], "server"), 12);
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
        ]
        .into_iter()
        .find(|s| !s.is_empty());
        if let Some(text) = warning {
            return format!("  {AMBER}{}", clean(text, w - 4));
        }
        let home = env::var("HOME").unwrap_or_default();
        let path = cfg::file().display().to_string().replacen(&home, "~", 1);
        format!("   {DIM}{}", clean(&path, w - 4))
    }

    fn keys_line(&self, w: usize) -> String {
        let tab = if self.rules { "activity" } else { "rules" };
        let more = if w >= 85 {
            format!("    {AMBER}B {INK}blocked    {AMBER}↵ {INK}detail    {AMBER}R {INK}reload")
        } else {
            String::new()
        };
        format!(
            "   {AMBER}Space {INK}toggle    {AMBER}Tab {INK}{tab}{more}    {AMBER}E {INK}edit    {AMBER}Q {INK}exit"
        )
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
        let detail = selected.filter(|_| self.detail && !self.rules && h >= 19);
        let footer = h - FOOTER_ROWS;
        let visible = footer - LIST_ROW - detail.map_or(0, |_| DETAIL_ROWS);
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
            lines[footer - DETAIL_ROWS] = divider(w);
            lines[footer - DETAIL_ROWS + 1] = detail_line(row, w);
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
    ensure!(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "use resa status outside a terminal"
    );
    let mut banner = art::Banner::new()?;
    let mut screen = Screen::enter()?;
    let mut view = View {
        motion: motion_enabled(),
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
            println!("Resa {}", cfg::VERSION);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        let row = |kind: &str, host: &str| {
            json!({"kind": kind, "url": format!("https://{host}/a.js"),
                   "rules": [{"filterName": "My rules", "rawRule": "||ads.test^"}]})
        };
        View {
            status: json!({"state": "on", "activePort": 8080, "seen": 2, "blocked": 1}),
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
    fn a_small_terminal_shows_the_status_alone() {
        let lines = view().screen(40, 10);
        assert!(lines[0].starts_with("Protection on"));
        assert!(lines[1..].iter().all(String::is_empty));
    }
}
