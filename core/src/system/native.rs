use super::*;
use serde_json::json;
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{Mutex, OnceLock},
};

#[cfg(windows)]
pub fn data() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("USERPROFILE").expect("USERPROFILE")).join("AppData/Local")
        })
        .join("Resa")
}
#[cfg(unix)]
pub fn data() -> PathBuf {
    PathBuf::from(env::var_os("HOME").expect("HOME")).join("Library/Application Support/Resa")
}
pub fn dir() -> PathBuf {
    data().join("Config")
}
pub fn cache() -> PathBuf {
    #[cfg(windows)]
    return data().join("filters");
    #[cfg(unix)]
    PathBuf::from(env::var_os("HOME").expect("HOME")).join("Library/Caches/Resa/filters")
}
#[cfg(target_os = "macos")]
pub fn socket() -> Result<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let runtime = data().join("run");
    fs::create_dir_all(&runtime)?;
    let meta = fs::symlink_metadata(&runtime)?;
    ensure!(
        meta.is_dir() && meta.uid() == unsafe { libc::geteuid() },
        "invalid runtime directory"
    );
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))?;
    Ok(runtime.join("resa.sock"))
}

pub(crate) fn migrate() -> Result<()> {
    fs::create_dir_all(dir())?;
    Ok(())
}

#[cfg(windows)]
pub const OPEN: &str = "explorer.exe";
#[cfg(target_os = "macos")]
pub const OPEN: &str = "/usr/bin/open";
#[cfg(windows)]
pub const EXTRA: &str = include_str!("../../../internal/sysproxy/exclusions/windows.txt");
#[cfg(target_os = "macos")]
pub const EXTRA: &str = include_str!("../../../internal/sysproxy/exclusions/darwin.txt");

struct Helper {
    child: Child,
    output: BufReader<ChildStdout>,
}
impl Helper {
    fn start() -> Result<Self> {
        let mut cmd = Command::new(sibling("resa-platform")?);
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("start resa-platform")?;
        let output = BufReader::new(child.stdout.take().unwrap());
        Ok(Self { child, output })
    }
    fn call(&mut self, request: &V) -> Result<V> {
        writeln!(self.child.stdin.as_mut().unwrap(), "{request}")?;
        let mut line = String::new();
        ensure!(
            self.output.read_line(&mut line)? > 0,
            "resa-platform disconnected"
        );
        Ok(serde_json::from_str(&line)?)
    }
}
impl Drop for Helper {
    fn drop(&mut self) {
        // wait closes stdin first. The helper sees EOF and releases its keys.
        let _ = tokio::task::block_in_place(|| self.child.wait());
    }
}

// Each service owns a private pair of pipes. Root keys stay in the signing process.
#[derive(Default)]
pub struct Service(Mutex<Option<Helper>>);

impl Service {
    pub const fn new() -> Self {
        Self(Mutex::new(None))
    }
    pub fn call(&self, method: &str, value: V) -> Result<V> {
        // Even a network check can block, both on the lock and on the pipe.
        tokio::task::block_in_place(|| {
            let mut slot = self.0.lock().unwrap();
            if let Some(helper) = slot.as_mut()
                && helper.child.try_wait()?.is_some()
            {
                *slot = None;
            }
            if slot.is_none() {
                ensure!(
                    !matches!(method, "leaf" | "trusted"),
                    "certificate store closed"
                );
                *slot = Some(Helper::start()?);
            }
            let request = json!({"method":method,"value":value});
            let mut reply = slot.as_mut().unwrap().call(&request).inspect_err(|_| {
                *slot = None;
            })?;
            if let Some(error) = reply["error"].as_str() {
                anyhow::bail!("{error}")
            }
            Ok(reply["result"].take())
        })
    }
    pub fn close(&self) {
        tokio::task::block_in_place(|| drop(self.0.lock().unwrap().take()));
    }
}
pub static QUERIES: Service = Service::new();

pub fn login_enabled() -> bool {
    QUERIES.call("login", V::Null).is_ok_and(|v| v == true)
}
pub fn autostart(enabled: bool) -> Result<()> {
    QUERIES.call("login", json!(enabled)).map(drop)
}
pub fn hardware_unavailable() -> String {
    static STATUS: OnceLock<String> = OnceLock::new();
    STATUS
        .get_or_init(|| {
            QUERIES
                .call("hardware", V::Null)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default()
        })
        .clone()
}
