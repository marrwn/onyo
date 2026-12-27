//! The only place that builds storage paths.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use directories::ProjectDirs;

pub const APP_ID: &str = "onyo";

fn dirs_for(id: &str) -> Option<ProjectDirs> {
    ProjectDirs::from("", "", id)
}

pub fn dirs() -> Option<ProjectDirs> {
    dirs_for(APP_ID)
}

pub fn settings_path() -> Option<PathBuf> {
    dirs().map(|d| d.config_dir().join("settings.toml"))
}

pub fn session_path() -> Option<PathBuf> {
    dirs().map(|d| d.config_dir().join("session.txt"))
}

pub fn history_path() -> Option<PathBuf> {
    dirs().map(|d| d.data_dir().join("history.db"))
}

/// Copies `flo` and `studyroom` files to `onyo`, once. Old files are kept.
pub fn migrate_legacy() -> io::Result<()> {
    let (Some(new), Some(flo), Some(room)) = (dirs(), dirs_for("flo"), dirs_for("studyroom"))
    else {
        return Ok(());
    };
    // Without this marker, signing out would be undone on the next launch.
    let marker = new.config_dir().join(".migrated");
    if marker.exists() {
        return Ok(());
    }
    for name in [
        "settings.toml",
        "session.txt",
        "music_card.txt",
        "room_prefs.txt",
    ] {
        copy_missing(&flo.config_dir().join(name), &new.config_dir().join(name))?;
    }
    let old_db = room.data_dir().join("studyroom.db");
    let new_db = new.data_dir().join("history.db");
    if !new_db.exists() {
        // Sidecars first, so the database only appears once they are in place.
        for suffix in ["-wal", "-shm", ""] {
            copy_missing(&suffixed(&old_db, suffix), &suffixed(&new_db, suffix))?;
        }
    }
    fs::create_dir_all(new.config_dir())?;
    fs::write(marker, "")
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn copy_missing(from: &Path, to: &Path) -> io::Result<()> {
    if !from.is_file() || to.exists() {
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(from, to)?;
    #[cfg(unix)]
    if to.ends_with("session.txt") {
        fs::set_permissions(to, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    }
    Ok(())
}
