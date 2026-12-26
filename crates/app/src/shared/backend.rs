//! The room server client and the people it returns.
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{bail, Result};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::shared::paths::session_path;

pub(crate) const SERVER: &str = "https://studyroom-server.securityres.workers.dev";

#[derive(Clone, Deserialize)]
pub(crate) struct Person {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) state: String,
    #[serde(default)]
    pub(crate) friend_code: String,
    #[serde(default)]
    pub(crate) avatar: Option<String>,
    #[serde(default)]
    pub(crate) stats: Progress,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Progress {
    pub(crate) today: u64,
    pub(crate) last_7: u64,
    pub(crate) all_time: u64,
    pub(crate) completed: u64,
    pub(crate) current_streak: u64,
    pub(crate) longest_streak: u64,
    /// Seconds per day, oldest first, ending today.
    pub(crate) week: Vec<u64>,
}

/// Where a downloaded picture is kept. The URL changes when the picture does.
pub(crate) fn avatar_path(url: &str) -> Option<PathBuf> {
    let name = hex(&Sha256::digest(url.as_bytes()));
    session_path().map(|p| p.with_file_name(format!("avatar_{name}.png")))
}

pub(crate) fn download_people<'a>(people: impl Iterator<Item = &'a Person>) {
    for url in people.filter_map(|p| p.avatar.as_deref()) {
        let Some(path) = avatar_path(url).filter(|p| !p.exists()) else {
            continue;
        };
        if !url.starts_with("https://cdn.discordapp.com/") {
            continue;
        }
        let Ok(response) = ureq::get(url).timeout(Duration::from_secs(10)).call() else {
            continue;
        };
        let mut bytes = Vec::new();
        let read = response
            .into_reader()
            .take(2 * 1024 * 1024)
            .read_to_end(&mut bytes);
        if read.is_ok() {
            let _ = std::fs::write(path, bytes);
        }
    }
}

pub(crate) fn call(method: &str, path: &str, token: &str, body: Option<Value>) -> Result<Value> {
    let request = ureq::request(method, &format!("{SERVER}{path}"))
        .timeout(Duration::from_secs(15))
        .set("Authorization", &format!("Bearer {token}"));
    let response = match body {
        Some(body) => request.send_json(body),
        None => request.call(),
    };
    match response {
        Ok(r) => Ok(r.into_json()?),
        Err(ureq::Error::Status(401, _)) => bail!("signed out"),
        Err(ureq::Error::Status(_, r)) => {
            let body: Value = r.into_json().unwrap_or_default();
            bail!("{}", body["error"].as_str().unwrap_or("server error"))
        }
        Err(e) => Err(e.into()),
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
