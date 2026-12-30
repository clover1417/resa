use super::*;
use crate::config::{file, save, validate_profile};

pub fn root(envvar: &str, default: &str) -> PathBuf {
    env::var_os(envvar)
        .map(PathBuf::from)
        .filter(|v| v.is_absolute())
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap()).join(default))
}

pub fn dir() -> PathBuf {
    root("XDG_CONFIG_HOME", ".config").join("resa")
}

pub fn data() -> PathBuf {
    root("XDG_DATA_HOME", ".local/share").join("resa")
}

pub fn cache() -> PathBuf {
    root("XDG_CACHE_HOME", ".cache").join("resa/filters")
}

pub fn socket() -> Result<PathBuf> {
    let path = PathBuf::from(env::var("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is required")?);
    ensure!(path.is_absolute(), "invalid runtime directory");
    Ok(path.join("resa.sock"))
}

fn launcher() -> PathBuf {
    dir()
        .parent()
        .unwrap()
        .join("autostart/Resa-autostart.desktop")
}

fn launch_line() -> Result<String> {
    let exe = env::current_exe()?.with_file_name("resa");
    ensure!(
        !exe.to_string_lossy().contains(['\n', '"', '`', '$', '%']),
        "unsupported install path"
    );
    Ok(format!("Exec=\"{}\" --start --hidden", exe.display()))
}

pub fn autostart(on: bool) -> Result<()> {
    let path = launcher();
    if on {
        save(
            &path,
            format!(
                "[Desktop Entry]\nType=Application\nName=Resa\n{}\n",
                launch_line()?
            )
            .as_bytes(),
        )?
    } else if path.exists() {
        fs::remove_file(path)?
    }
    Ok(())
}

pub(crate) fn migrate() -> Result<()> {
    let parent = dir().parent().unwrap().to_path_buf();
    let old_name = if parent.join("rei/config.json").is_file() {
        "rei"
    } else {
        "zen"
    };
    let old_dir = parent.join(old_name);
    let cfg = old_dir.join("config.json");
    if !cfg.exists() || dir().join("config.json").exists() {
        return Ok(());
    }
    let buf = fs::read(&cfg)?;
    let Ok(profile) = serde_json::from_slice::<V>(&buf) else {
        eprintln!("not importing {}: invalid JSON", cfg.display());
        return Ok(());
    };
    if let Err(error) = validate_profile(&profile) {
        eprintln!("not importing {}: {error}", cfg.display());
        return Ok(());
    }
    if profile["certmanager"]["caInstalled"] == true {
        save(&dir().join("legacy-ca"), old_name.as_bytes())?;
    }
    for name in ["applied_migrations", "last_migration", "rei.conf"] {
        let from = old_dir.join(name);
        let dst = if name == "rei.conf" {
            file()
        } else {
            dir().join(name)
        };
        if from.is_file() && !dst.exists() {
            save(&dst, &fs::read(from)?)?
        }
    }
    for dst in [data().join("certs"), data().join("mascot"), cache()] {
        let src = dst
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join(old_name)
            .join(dst.file_name().unwrap());
        if src.is_dir() {
            for item in fs::read_dir(src)? {
                let f = item?;
                let dst = dst.join(f.file_name());
                if f.file_type()?.is_file() && !dst.exists() {
                    save(&dst, &fs::read(f.path())?)?
                }
            }
        }
    }
    let old = launcher().with_file_name(if old_name == "rei" {
        "Rei-autostart.desktop"
    } else {
        "Zen-autostart.desktop"
    });
    if old.exists()
        && !launcher().exists()
        && fs::read_to_string(&old)?.lines().any(|s| {
            s.starts_with("Exec=")
                && (s.contains("/zen\"") || s.contains("/zen-qt\"") || s.contains("/rei\""))
        })
    {
        autostart(true)?;
        fs::remove_file(old)?;
    }
    save(&dir().join("config.json"), &buf)
}

pub fn login_enabled() -> bool {
    fs::read_to_string(launcher())
        .is_ok_and(|s| launch_line().is_ok_and(|cmd| s.lines().any(|l| l == cmd)))
}
pub fn hardware_unavailable() -> String {
    "unsupported".into()
}
pub const OPEN: &str = "xdg-open";
pub const EXTRA: &str = "";
