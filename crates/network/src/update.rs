//! Updates from GitHub Releases. Blocking: call from a background thread.
//! Only published releases are seen, never drafts.

use std::io::Read;
use std::time::Duration;

use crate::is_newer;
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

pub const REPO: &str = "marrwn/onyo"; // TODO
pub const WEBSITE: &str = "https://marrwn.github.io/onyo"; // TODO
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const INSTALLER: &str = "onyo-setup.exe";
const SUMS: &str = "SHA256SUMS.txt";

#[derive(Clone)]
pub struct Release {
    pub version: String,
    installer_url: String,
    sums_url: String,
}

fn get(url: &str) -> Result<ureq::Response, ureq::Error> {
    ureq::get(url)
        .set("User-Agent", "onyo-updater")
        .timeout(Duration::from_secs(300))
        .call()
}

/// `Ok(None)` means there is nothing newer.
pub fn check() -> Result<Option<Release>> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let text = match get(&url) {
        Ok(response) => response.into_string()?,
        Err(ureq::Error::Status(404, _)) => bail!("no published release found"),
        Err(e) => return Err(e.into()),
    };
    let json: serde_json::Value = serde_json::from_str(&text)?;
    let tag = json["tag_name"].as_str().context("release has no tag")?;
    if !is_newer(tag, VERSION) {
        return Ok(None);
    }
    let asset = |name: &str| {
        json["assets"]
            .as_array()
            .and_then(|all| all.iter().find(|a| a["name"] == name))
            .and_then(|a| a["browser_download_url"].as_str())
            .map(str::to_string)
            .with_context(|| format!("release is missing {name}"))
    };
    Ok(Some(Release {
        version: tag.trim_start_matches('v').to_string(),
        installer_url: asset(INSTALLER)?,
        sums_url: asset(SUMS)?,
    }))
}

/// Download the installer, verify its checksum, and start it.
pub fn download_and_launch(release: &Release) -> Result<()> {
    if !cfg!(windows) {
        bail!("automatic install is Windows only");
    }
    let sums = get(&release.sums_url)?.into_string()?;
    let expected = sums
        .split_whitespace()
        .next()
        .context("empty checksum file")?;
    let mut bytes = Vec::new();
    get(&release.installer_url)?
        .into_reader()
        .take(200 * 1024 * 1024)
        .read_to_end(&mut bytes)?;
    let actual: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if !actual.eq_ignore_ascii_case(expected) {
        bail!("checksum mismatch");
    }
    let path = std::env::temp_dir().join(format!("onyo-setup-{}.exe", release.version));
    std::fs::write(&path, bytes)?;
    std::process::Command::new(path)
        .args(["/SILENT", "/NORESTART"])
        .spawn()?;
    Ok(())
}
