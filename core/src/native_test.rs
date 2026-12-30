use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value as V, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[allow(dead_code)]
#[path = "platform/native.rs"]
mod platform;
#[allow(dead_code)]
#[path = "system/native.rs"]
mod system;

fn sibling(name: &str) -> Result<PathBuf> {
    assert_eq!(name, "resa-platform");
    Ok(env::current_dir()?.join("../tests/native-helper.py"))
}

fn wait_for_helper(home: &Path) {
    let start = Instant::now();
    while !home.join("busy").exists() {
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "helper never received request"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn release(home: &Path, outcome: &str) -> Result<()> {
    fs::write(home.join("outcome"), outcome)?;
    Ok(fs::rename(home.join("outcome"), home.join("release"))?)
}

fn status(socket: &Path, phase: &str) -> Result<()> {
    let start = Instant::now();
    let mut client = UnixStream::connect(socket)?;
    client.set_read_timeout(Some(Duration::from_millis(400)))?;
    writeln!(client, r#"{{"jsonrpc":"2.0","method":"Status","id":1}}"#)?;
    let mut line = String::new();
    BufReader::new(client)
        .read_line(&mut line)
        .context("Status while helper is waiting")?;
    let elapsed = start.elapsed();
    eprintln!("{phase}: Status in {elapsed:?}");
    assert!(elapsed < Duration::from_millis(400));
    assert_eq!(serde_json::from_str::<V>(&line)?["result"]["state"], "off");
    Ok(())
}

#[test]
fn slow_helper() -> Result<()> {
    if env::var_os("RESA_TEST_HELPER").is_none() {
        let status = Command::new("../scripts/isolated")
            .args(["timeout", "20s"])
            .arg(env::current_exe()?)
            .args(["--exact", "app::native_test::slow_helper", "--nocapture"])
            .env("RESA_TEST_HELPER", "1")
            .status()?;
        ensure!(status.success(), "native test: {status}");
        return Ok(());
    }
    let home = PathBuf::from(env::var_os("HOME").unwrap());
    ensure!(home.to_string_lossy().starts_with("/tmp/resa-test."));
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()?;
    let _enter = rt.enter();
    let _ = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider().install_default();
    let app = crate::App::new()?;
    let socket = home.join("rpc");
    let listener = tokio::net::UnixListener::bind(&socket)?;
    let server = app.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(crate::serve(stream, server.clone()));
        }
    });

    let leaf = rcgen::generate_simple_self_signed(vec!["new.example".into()])?;
    fs::write(
        home.join("leaf"),
        json!({"chain":[STANDARD.encode(leaf.cert.der())],
               "key":STANDARD.encode(leaf.signing_key.serialize_der())})
        .to_string(),
    )?;
    for outcome in ["ok", "error", "exit"] {
        let ca = platform::authority(true, &json!("disk"))?;
        platform::apply(&V::Null, "pac")?;
        fs::write(home.join("hold"), "restore")?;
        let held = tokio::task::spawn_blocking(platform::restore);
        wait_for_helper(&home);
        // Wake the watcher from a timer, with all other workers parked.
        let (send, recv) = mpsc::channel();
        let dns = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            send.send(()).unwrap();
            !platform::system_dns("new.example")
        });
        recv.recv()?;
        let answer = status(&socket, &format!("restore {outcome}"));
        let signer = ca.clone();
        let traffic = tokio::spawn(async move {
            platform::tls("new.example", &signer)?;
            ensure!(platform::owner(1234, 4321).await["id"] == 42);
            ensure!(system::login_enabled());
            Ok::<_, anyhow::Error>(())
        });
        let deadline = Instant::now() + Duration::from_millis(500);
        while !(dns.is_finished() && traffic.is_finished()) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        let ready = dns.is_finished() && traffic.is_finished();
        eprintln!(
            "before release: DNS {}, certificate and owner {}",
            dns.is_finished(),
            traffic.is_finished()
        );
        assert!(!held.is_finished());
        release(&home, outcome)?;
        let result = rt.block_on(held)?;
        match outcome {
            "ok" => result?,
            "error" => assert_eq!(result.unwrap_err().to_string(), "canceled"),
            _ => assert_eq!(
                result.unwrap_err().to_string(),
                "resa-platform disconnected"
            ),
        }
        assert!(rt.block_on(dns)?);
        rt.block_on(traffic)??;
        answer?;
        assert!(ready);
        if outcome != "ok" {
            platform::tls("new.example", &ca)?;
            platform::restore()?;
        }
        ca.close();
        assert!(!home.join("signer").exists());
        assert!(platform::tls("new.example", &ca).is_err());
    }

    // A slow network query itself must also leave a worker polling the socket.
    fs::write(home.join("hold"), "network")?;
    let watch = tokio::spawn(async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        platform::network()
    });
    wait_for_helper(&home);
    let answer = status(&socket, "network");
    release(&home, "ok")?;
    assert_eq!(rt.block_on(watch)?["VPNHandlesAllDNS"], false);
    answer?;

    // The window can ask for status on the same connection as a pending stop.
    fs::write(home.join("hold"), "init")?;
    app.state().status["state"] = json!("starting");
    let init = tokio::task::spawn_blocking(move || {
        let _settings = app.settings.blocking_lock();
        platform::authority(false, &json!("disk"))
    });
    wait_for_helper(&home);
    let mut client = UnixStream::connect(socket)?;
    client.set_read_timeout(Some(Duration::from_millis(400)))?;
    for method in ["StopProxy", "Status", "GetConfig", "GetRecentActivity"] {
        writeln!(
            client,
            "{}",
            json!({"jsonrpc":"2.0","id":method,"method":method})
        )?;
    }
    let mut lines = BufReader::new(client).lines();
    for method in ["Status", "GetConfig", "GetRecentActivity"] {
        let reply: V = serde_json::from_str(&lines.next().unwrap()?)?;
        assert_eq!(reply["id"], method);
        assert!(reply.get("result").is_some());
        if method == "Status" {
            assert_eq!(reply["result"]["state"], "starting");
        }
    }
    assert!(system::login_enabled());
    release(&home, "ok")?;
    rt.block_on(init)??.close();
    for line in lines {
        let reply: V = serde_json::from_str(&line?)?;
        if reply["id"] == "StopProxy" {
            ensure!(reply.get("result").is_some());
            return Ok(());
        }
    }
    anyhow::bail!("missing stop reply")
}
