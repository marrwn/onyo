//! Wallpaper files: keep our own copy of the chosen image, and pre-render the
//! resized/blurred version once so nothing is blurred per frame.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

fn project() -> Result<ProjectDirs, String> {
    ProjectDirs::from("", "", "studyroom").ok_or_else(|| "no home directory".to_string())
}

fn hash_of(value: impl Hash) -> String {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Copy the picked image into our data dir, so deleting or moving the
/// original doesn't break the wallpaper.
pub fn import(source: &Path) -> Result<PathBuf, String> {
    let dir = project()?.data_dir().join("backgrounds");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let meta = fs::metadata(source).map_err(|e| e.to_string())?;
    let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("png");
    let name = hash_of((source, meta.len(), meta.modified().ok()));
    let dest = dir.join(format!("{name}.{ext}"));
    if dest != source {
        fs::copy(source, &dest).map_err(|e| e.to_string())?;
    }
    Ok(dest)
}

/// Returns a cached JPEG of `source` at display size with `blur` applied.
/// Slow on first call: run it on a background thread.
pub fn prepare(source: &Path, blur: u32) -> Result<PathBuf, String> {
    let dir = project()?.cache_dir().join("wallpaper");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(format!("{}.jpg", hash_of((source, blur))));
    if dest.exists() {
        return Ok(dest);
    }

    let mut img = image::open(source).map_err(|e| e.to_string())?;
    // Blurred images have no fine detail, so work smaller (much faster).
    let max = if blur > 0 { 960 } else { 1920 };
    if img.width() > max || img.height() > max {
        img = img.thumbnail(max, max);
    }
    if blur > 0 {
        img = img.blur(blur as f32 / 2.0);
    }

    // Write then rename, so a half-written file is never used.
    let tmp = dest.with_extension("tmp.jpg");
    img.to_rgb8().save(&tmp).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}
