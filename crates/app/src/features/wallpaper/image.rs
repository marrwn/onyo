//! Wallpaper files: keep our own copy of the chosen image, and pre-render the
//! resized/blurred version once so nothing is blurred per frame.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

fn project() -> Result<ProjectDirs, String> {
    crate::shared::paths::dirs().ok_or_else(|| "no home directory".to_string())
}

/// Decodes an image within fixed size and memory limits.
pub(crate) fn decode_limited(path: &Path) -> image::ImageResult<image::DynamicImage> {
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    reader.limits(limits);
    reader.decode()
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

/// The wallpaper's main color. Colorful pixels count more than gray ones,
/// so a mostly white photo with blue sky still comes out blue.
pub fn dominant(path: &Path) -> Option<u32> {
    let small = decode_limited(path).ok()?.thumbnail(48, 48).to_rgb8();
    let (mut sum, mut total) = ([0u64; 3], 0u64);
    for px in small.pixels() {
        let [r, g, b] = px.0;
        let weight = u64::from(r.max(g).max(b) - r.min(g).min(b)) + 8;
        for (acc, v) in sum.iter_mut().zip([r, g, b]) {
            *acc += u64::from(v) * weight;
        }
        total += weight;
    }
    if total == 0 {
        return None;
    }
    Some(sum.iter().fold(0u32, |c, v| (c << 8) | (v / total) as u32))
}

/// Load a wallpaper file into an RGBA image (converted to BGRA order for GPUI).
pub fn load_bgra(path: &Path) -> Option<image::RgbaImage> {
    let mut rgba = decode_limited(path).ok()?.to_rgba8();
    for px in rgba.pixels_mut() {
        px.0.swap(0, 2);
    }
    Some(rgba)
}

/// Crop the exact region of the blurred wallpaper that lies behind a card
/// placed at `corner` (16px inset) inside a panel of size `(pw, ph)`.
pub fn crop_card_bg(
    frost: &image::RgbaImage,
    panel_w: f32,
    panel_h: f32,
    card_w: f32,
    card_h: f32,
    corner: usize,
) -> Option<image::RgbaImage> {
    if panel_w <= 0. || panel_h <= 0. || card_w <= 0. || card_h <= 0. {
        return None;
    }
    let (iw, ih) = (frost.width() as f32, frost.height() as f32);
    let scale = (panel_w / iw).max(panel_h / ih);
    let visible_w = panel_w / scale;
    let visible_h = panel_h / scale;
    let origin_x = (iw - visible_w) * 0.5;
    let origin_y = (ih - visible_h) * 0.5;

    let margin = 16.0;
    let cx = if corner % 2 == 0 {
        margin
    } else {
        (panel_w - margin - card_w).max(0.0)
    };
    let cy = if corner < 2 {
        margin
    } else {
        (panel_h - margin - card_h).max(0.0)
    };

    let sx = (origin_x + cx / scale).clamp(0.0, (iw - 1.0).max(0.0)) as u32;
    let sy = (origin_y + cy / scale).clamp(0.0, (ih - 1.0).max(0.0)) as u32;
    let sw = ((card_w / scale).round() as u32)
        .max(1)
        .min(frost.width().saturating_sub(sx));
    let sh = ((card_h / scale).round() as u32)
        .max(1)
        .min(frost.height().saturating_sub(sy));
    if sw == 0 || sh == 0 {
        return None;
    }
    Some(image::imageops::crop_imm(frost, sx, sy, sw, sh).to_image())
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

    let mut img = decode_limited(source).map_err(|e| e.to_string())?;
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
