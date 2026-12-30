// Terminal-only installs start the core directly from the Windows Run key.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod dns;
mod lists;
mod platform;
mod proxy;

use anyhow::Result;
#[cfg(unix)]
use anyhow::ensure;
use app::App;
use resa_core::config;
use resa_core::system;
use serde_json::{Value, json};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{fs, sync::Arc};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
#[cfg(unix)]
use tokio::{
    net::{UnixListener, UnixStream},
    signal::unix::{SignalKind, signal},
};

const HELP: &str = "resa-core   The proxy and filter engine behind Resa

  resa-core                  Serve the terminal and desktop apps
  resa-core --start          Also turn protection on
  resa-core --uninstall-ca   Remove the local root certificate
  resa-core --version        Print the version

For day to day use, run resa. See resa --help.";

fn failure(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// Returns the response to a request and whether it asked the core to quit.
/// Notifications get no response.
fn respond(app: &Arc<App>, msg: Value) -> Option<(Value, bool)> {
    let method = msg["method"].as_str().unwrap_or("");
    if msg["jsonrpc"] != "2.0" || method.is_empty() {
        return Some((failure(&Value::Null, -32600, "invalid request"), false));
    }
    let id = msg.get("id")?;
    let response = match app.call(method, &msg["params"]) {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err(e) => {
            let message = e.to_string();
            let code = if message == "method not found" {
                -32601
            } else {
                -32602
            };
            failure(id, code, &message)
        }
    };
    let quit = method == "Quit" && (!cfg!(target_os = "macos") || response.get("error").is_none());
    Some((response, quit))
}

async fn serve(
    socket: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    app: Arc<App>,
) -> Result<()> {
    let (rx, mut tx) = tokio::io::split(socket);
    let mut events = app.tx.subscribe();
    let mut lines = BufReader::new(rx).lines();
    let mut changes = std::collections::VecDeque::new();
    let mut active = tokio::task::JoinSet::new();
    loop {
        if active.is_empty()
            && let Some(msg) = changes.pop_front()
        {
            let app = app.clone();
            active.spawn_blocking(move || respond(&app, msg));
        }
        let (response, quit) = tokio::select! {
            _ = app.quit.cancelled() => break,
            Some(reply) = active.join_next(), if !active.is_empty() => {
                let Some(answer) = reply? else { continue };
                answer
            }
            topic = events.recv() => {
                let topic = topic.unwrap_or("status");
                let event = json!({"jsonrpc": "2.0", "method": "changed", "params": {"topic": topic}});
                (event, false)
            }
            line = lines.next_line() => {
                let Some(line) = line? else { break };
                match serde_json::from_str::<Value>(&line) {
                    Err(_) => (failure(&Value::Null, -32700, "parse error"), false),
                    Ok(msg) => {
                        // The window sends reads and changes on the same socket. Keep
                        // changes in order while it waits for a system prompt.
                        let queue = match msg["method"].as_str().unwrap_or("") {
                            "Status" | "GetConfig" | "GetActivity" | "GetRecentActivity" => false,
                            "StartProxy" | "StopProxy" | "Quit" | "SetCAKeyStorage" | "UninstallCA" => true,
                            _ => !active.is_empty(),
                        };
                        if cfg!(any(test, not(target_os = "linux"))) && queue {
                            changes.push_back(msg);
                            continue;
                        }
                        let Some(answer) = respond(&app, msg) else { continue };
                        answer
                    }
                }
            }
        };
        tx.write_all(format!("{response}\n").as_bytes()).await?;
        if quit {
            app.quit.cancel();
            break;
        }
    }
    Ok(())
}

#[tokio::main(worker_threads = 4)]
async fn main() -> Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("-h" | "--help") => {
            println!("{HELP}");
            return Ok(());
        }
        Some("--version") => {
            println!("Resa {}", config::VERSION);
            return Ok(());
        }
        _ => {}
    }
    let result = run().await;
    if let Err(e) = &result {
        use std::io::Write;
        let logs = config::data().join("logs");
        if fs::create_dir_all(&logs).is_ok()
            && let Ok(mut log) = system::private_file()
                .create(true)
                .append(true)
                .open(logs.join("application.log"))
        {
            let _ = writeln!(log, "{} {e:#}", time::OffsetDateTime::now_utc());
        }
    }
    result
}

async fn run() -> Result<()> {
    tokio_rustls::rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .map_err(|_| anyhow::anyhow!("TLS provider already installed"))?;
    let lock_path = system::lock_path()?;
    fs::create_dir_all(lock_path.parent().unwrap())?;
    let lock = system::private_file()
        .create(true)
        .write(true)
        .truncate(false)
        .open(lock_path)?;
    let cleanup = std::env::args().any(|s| s == "--cleanup");
    if cleanup {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while let Err(err) = lock.try_lock() {
            if std::time::Instant::now() >= deadline {
                return Err(err.into());
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    } else {
        lock.try_lock()?;
    }
    #[cfg(unix)]
    {
        let path = config::socket()?;
        if path.exists() {
            ensure!(
                UnixStream::connect(&path).await.is_err(),
                "core already running"
            );
        }
    }
    platform::restore()?;
    let app = App::new()?;
    if cleanup {
        system::autostart(false)?;
    }
    if cleanup || std::env::args().any(|s| s == "--uninstall-ca") {
        app.call("UninstallCA", &Value::Null)?;
        return Ok(());
    }
    listen(app).await
}

fn start(app: &Arc<App>) -> Result<()> {
    if std::env::args().any(|s| s == "--start") {
        app.call("StartProxy", &Value::Null)?;
    }
    tokio::spawn(app.clone().watch());
    Ok(())
}

#[cfg(unix)]
async fn listen(app: Arc<App>) -> Result<()> {
    let path = config::socket()?;
    if path.exists() {
        fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    let mut term = signal(SignalKind::terminate())?;
    let mut hup = signal(SignalKind::hangup())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    start(&app)?;
    loop {
        tokio::select! {
            _ = term.recv() => break,
            _ = hup.recv() => break,
            _ = interrupt.recv() => break,
            _ = app.quit.cancelled() => break,
            incoming = listener.accept() => match incoming {
                Ok((socket, _)) => {
                    if socket.peer_cred().is_ok_and(|cred|cred.uid()==unsafe {libc::geteuid()}) {
                        tokio::spawn(serve(socket, app.clone()));
                    }
                }
                Err(_) => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
            },
        }
    }
    let stop = app.stop();
    drop(listener);
    fs::remove_file(path)?;
    stop
}

#[cfg(windows)]
async fn listen(app: Arc<App>) -> Result<()> {
    let mut pipe = system::pipe(true)?;
    start(&app)?;
    let result = loop {
        tokio::select! {
            _=app.quit.cancelled()=>break Ok(()),
            Ok(())=tokio::signal::ctrl_c()=>break Ok(()),
            result=pipe.connect()=>{
                if let Err(err)=result { break Err(err.into()); }
                let next=match system::pipe(false) { Ok(p)=>p, Err(err)=>break Err(err) };
                tokio::spawn(serve(pipe,app.clone()));
                pipe=next;
            }
        }
    };
    app.stop().and(result)
}
