mod app;
mod dns;
mod lists;
mod platform;
mod proxy;

use anyhow::{Result, ensure};
use app::App;
use resa_core::config;
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, sync::Arc};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    signal::unix::{SignalKind, signal},
};

async fn serve(socket: UnixStream, app: Arc<App>) -> Result<()> {
    ensure!(
        socket.peer_cred()?.uid()
            == fs::metadata(config::socket()?).map(|m| {
                use std::os::unix::fs::MetadataExt;
                m.uid()
            })?,
        "different user"
    );
    let (rx, mut tx) = socket.into_split();
    let mut events = app.tx.subscribe();
    let mut lines = BufReader::new(rx).lines();
    loop {
        let mut quit = false;
        let response = tokio::select! {
          _=app.quit.cancelled()=>break,
          topic=events.recv()=>{
            let topic=topic.unwrap_or("status");
            json!({"jsonrpc":"2.0","method":"changed","params":{"topic":topic}})
          },
          line=lines.next_line()=>{
            let Some(line)=line? else{break};
            match serde_json::from_str::<Value>(&line){
              Err(_)=>json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error"}}),
              Ok(msg)=>{
                let method=msg["method"].as_str().unwrap_or("");
                if msg["jsonrpc"]!="2.0"||method.is_empty(){
                   json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"invalid request"}})
                }else{
                  if msg.get("id").is_none(){continue}
                  let result=app.call(method,&msg["params"]);
                  quit=method=="Quit";
                  match result{
                    Ok(v)=>json!({"jsonrpc":"2.0","id":msg["id"],"result":v}),
                    Err(e)=>json!({"jsonrpc":"2.0","id":msg["id"],"error":{"code":if e.to_string()=="method not found"{-32601}else{-32602},"message":e.to_string()}})
                  }
                }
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
          _=term.recv()=>break,
          _=hup.recv()=>break,
          _=interrupt.recv()=>break,
          _=app.quit.cancelled()=>break,
          incoming=listener.accept()=>{let(s,_)=incoming?;tokio::spawn(serve(s,app.clone()));}
        }
    }
    let stop = app.stop();
    drop(listener);
    fs::remove_file(path)?;
    stop
}
