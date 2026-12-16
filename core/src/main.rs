mod app;
mod dns;
mod lists;
mod platform;
mod proxy;

use anyhow::{Result, ensure};
use app::App;
use resa_core::config;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    sync::Arc,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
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

/// Returns the response to a request line and whether it asked the core to quit.
/// Notifications get no response.
fn respond(app: &Arc<App>, line: &str) -> Option<(Value, bool)> {
    let Ok(msg) = serde_json::from_str::<Value>(line) else {
        return Some((failure(&Value::Null, -32700, "parse error"), false));
    };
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
    Some((response, method == "Quit"))
}

async fn serve(socket: UnixStream, app: Arc<App>) -> Result<()> {
    ensure!(
        socket.peer_cred()?.uid() == fs::metadata(config::socket()?)?.uid(),
        "different user"
    );
    let (rx, mut tx) = socket.into_split();
    let mut events = app.tx.subscribe();
    let mut lines = BufReader::new(rx).lines();
    loop {
        let (response, quit) = tokio::select! {
            _ = app.quit.cancelled() => break,
            topic = events.recv() => {
                let topic = topic.unwrap_or("status");
                let event = json!({"jsonrpc": "2.0", "method": "changed", "params": {"topic": topic}});
                (event, false)
            }
            line = lines.next_line() => {
                let Some(line) = line? else { break };
                let Some(answer) = respond(&app, &line) else { continue };
                answer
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
        use std::os::unix::fs::OpenOptionsExt;
        let logs = config::data().join("logs");
        if fs::create_dir_all(&logs).is_ok()
            && let Ok(mut log) = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .mode(0o600)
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
    let path = config::socket()?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.try_lock()?;
    let app = App::new()?;
    if std::env::args().any(|s| s == "--uninstall-ca") {
        app.call("UninstallCA", &Value::Null)?;
        return Ok(());
    }
    if path.exists() {
        ensure!(
            UnixStream::connect(&path).await.is_err(),
            "core already running"
        );
        fs::remove_file(&path)?;
    }
    platform::restore()?;
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    let mut term = signal(SignalKind::terminate())?;
    let mut hup = signal(SignalKind::hangup())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    if std::env::args().any(|s| s == "--start") {
        app.call("StartProxy", &Value::Null)?;
    }
    tokio::spawn(app.clone().watch());
    loop {
        tokio::select! {
            _ = term.recv() => break,
            _ = hup.recv() => break,
            _ = interrupt.recv() => break,
            _ = app.quit.cancelled() => break,
            incoming = listener.accept() => match incoming {
                Ok((socket, _)) => {
                    tokio::spawn(serve(socket, app.clone()));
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
