use std::fs;
use std::path::{Path, PathBuf};

/// Portable-first data directory resolution:
/// 1. Tries `<exe_dir>/cinesort-data` so the app stays 100% portable when run from
///    a USB drive, Desktop, or any writable folder.
/// 2. If the executable's directory is read-only (e.g. `C:\Program Files`), falls
///    back cleanly to `%APPDATA%\CineSort` (or `~/.cinesort-desktop`).
#[derive(Debug, Clone)]
pub struct DataDirInfo {
    pub path: PathBuf,
    pub is_portable: bool,
}

pub fn resolve_data_dir() -> DataDirInfo {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let candidate = exe_dir.join("cinesort-data");
            if ensure_writable(&candidate) {
                return DataDirInfo {
                    path: candidate,
                    is_portable: true,
                };
            }
        }
    }
    let fallback = dirs::data_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("CineSort");
    let _ = fs::create_dir_all(&fallback);
    DataDirInfo {
        path: fallback,
        is_portable: false,
    }
}

fn ensure_writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".write-probe");
    if fs::write(&probe, b"ok").is_ok() {
        let _ = fs::remove_file(&probe);
        true
    } else {
        false
    }
}
