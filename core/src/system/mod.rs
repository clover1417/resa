use anyhow::{Context, Result, ensure};
use serde_json::Value as V;
use std::{env, fs, path::PathBuf};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(not(target_os = "linux"))]
mod native;
#[cfg(not(target_os = "linux"))]
pub use native::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

pub fn private_file() -> fs::OpenOptions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut options = fs::OpenOptions::new();
        options.mode(0o600);
        options
    }
    #[cfg(windows)]
    fs::OpenOptions::new()
}

pub fn sibling(name: &str) -> Result<PathBuf> {
    Ok(env::current_exe()?.with_file_name(format!("{name}{}", env::consts::EXE_SUFFIX)))
}

pub fn lock_path() -> Result<PathBuf> {
    #[cfg(windows)]
    return Ok(data().join("resa-core.lock"));
    #[cfg(unix)]
    Ok(socket()?.with_extension("lock"))
}

pub fn matches_app(selected: &str, path: &str) -> bool {
    #[cfg(target_os = "linux")]
    return selected == path;
    #[cfg(not(target_os = "linux"))]
    {
        fn normal(s: &str) -> String {
            let path = std::path::Path::new(s.trim());
            path.canonicalize()
                .as_deref()
                .unwrap_or(path)
                .to_string_lossy()
                .to_lowercase()
        }
        if selected.is_empty() || path.is_empty() {
            return false;
        }
        let (root, exe) = (normal(selected), normal(path));
        root == exe
            || (cfg!(target_os = "macos")
                && root.ends_with(".app")
                && exe.starts_with(&(root + "/")))
    }
}
