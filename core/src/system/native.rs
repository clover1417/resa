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
#[cfg(target_os = "macos")]
pub fn data() -> PathBuf {
    PathBuf::from(env::var_os("HOME").expect("HOME")).join("Library/Application Support/Resa")
}
pub fn dir() -> PathBuf {
    data().join("Config")
}
pub fn cache() -> PathBuf {
    #[cfg(windows)]
    return data().join("filters");
    #[cfg(target_os = "macos")]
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
        let mut reply: V = serde_json::from_str(&line)?;
        if let Some(error) = reply["error"].as_str() {
            anyhow::bail!("{error}")
        }
        Ok(reply["result"].take())
    }
}
// Only the core holds these anonymous pipes. Never send root key material over them.
pub fn native(method: &str, value: V) -> Result<V> {
    static SERVICE: Mutex<Option<Helper>> = Mutex::new(None);
    let mut slot = SERVICE.lock().unwrap();
    if let Some(helper) = slot.as_mut()
        && helper.child.try_wait()?.is_some()
    {
        *slot = None;
    }
    if slot.is_none() {
        *slot = Some(Helper::start()?);
    }
    slot.as_mut()
        .unwrap()
        .call(&json!({"method":method,"value":value}))
}
pub fn login_enabled() -> bool {
    native("login", V::Null).is_ok_and(|v| v == true)
}
pub fn autostart(enabled: bool) -> Result<()> {
    native("login", json!(enabled)).map(drop)
}
pub fn hardware_unavailable() -> String {
    static STATUS: OnceLock<String> = OnceLock::new();
    STATUS
        .get_or_init(|| {
            native("hardware", V::Null)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default()
        })
        .clone()
}
