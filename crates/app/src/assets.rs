//! Our own small icon set, embedded as SVG, so icon names can't go missing.
//! Anything we don't define falls through to the icons bundled with gpui-kit.

use std::borrow::Cow;

use gpui_kit::*;

pub struct Assets;

/// Shapes on a 24x24 grid, drawn as 2px rounded strokes.
fn shapes(name: &str) -> Option<&'static str> {
    Some(match name {
        "play" => r#"<path d="M7 4l13 8-13 8z" fill="black"/>"#,
        "pause" => r#"<path d="M8 5v14M16 5v14" stroke-width="4"/>"#,
        "skip" => r#"<path d="M5 5l9 7-9 7z" fill="black"/><path d="M19 5v14"/>"#,
        "back" => r#"<path d="M19 5l-9 7 9 7z" fill="black"/><path d="M5 5v14"/>"#,
        "reset" => r#"<path d="M4 12a8 8 0 1 0 2.5-5.8M4 4v5h5"/>"#,
        "clock" => r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/>"#,
        "sliders" => {
            r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>"#
        }
        "collapse" => r#"<path d="M12 6l-6 6 6 6M19 6l-6 6 6 6"/>"#,
        "expand" => r#"<path d="M5 6l6 6-6 6M12 6l6 6-6 6"/>"#,
        "music" => {
            r#"<path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/>"#
        }
        "panel" => r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16"/>"#,
        "win-min" => r#"<path d="M5 12h14"/>"#,
        "win-max" => r#"<rect x="5" y="5" width="14" height="14" rx="1"/>"#,
        "win-close" => r#"<path d="M6 6l12 12M18 6L6 18"/>"#,
        "users" => r#"<circle cx="12" cy="8" r="4"/><path d="M4 21c1-5 15-5 16 0"/>"#,
        "list" => r#"<path d="M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01"/>"#,
        "info" => r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7h.01"/>"#,
        // Placeholder logo: replace with your own shapes.
        "logo" => r#"<circle cx="12" cy="13" r="8"/><path d="M12 9v4l3 2M9 2h6"/>"#,
        _ => return None,
    })
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if path == "studyroom/logo.png" {
            return Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logo/logo.png"
            ))));
        }

        if let Some(bytes) = path
            .strip_prefix("studyroom/")
            .and_then(|p| p.strip_suffix(".svg"))
            .and_then(file)
        {
            return Ok(Some(Cow::Borrowed(bytes)));
        }

        let ours = path
            .strip_prefix("studyroom/")
            .and_then(|p| p.strip_suffix(".svg"))
            .and_then(shapes);
        if let Some(body) = ours {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
            );
            return Ok(Some(Cow::Owned(svg.into_bytes())));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

/// SVG files from the root `assets/icons/` folder, embedded at compile time.
fn file(name: &str) -> Option<&'static [u8]> {
    macro_rules! svg_file {
        ($f:literal) => {
            include_bytes!(concat!("../../../assets/icons/", $f, ".svg")).as_slice()
        };
    }
    Some(match name {
        // These replace your hand-drawn icons, so call sites stay the same.
        "clock" => svg_file!("clock-duotone"),
        "sliders" => svg_file!("sliders-horizontal-duotone"),
        "panel" => svg_file!("sidebar-simple-duotone"),
        "users" => svg_file!("users-duotone"),
        "info" => svg_file!("info-duotone"),
        "win-min" => svg_file!("minus-bold"),
        "win-close" => svg_file!("x-bold"),

        // New icons.
        "gear" => svg_file!("gear-fill"),
        "plus" => svg_file!("plus-bold"),
        "timer" => svg_file!("timer-duotone"),
        "headphones" => svg_file!("headphones-duotone"),
        "image" => svg_file!("image-duotone"),
        "notepad" => svg_file!("notepad-duotone"),
        "brush" => svg_file!("paint-brush-household-duotone"),
        "discord" => svg_file!("discord-logo-duotone"),
        "spotify" => svg_file!("spotify-logo-fill"),
        "confetti" => svg_file!("confetti-duotone"),
        "enter" => svg_file!("arrow-bend-down-left-fill"),
        "shrink" => svg_file!("arrows-in-simple-fill"),
        "fullscreen" => svg_file!("corners-out-fill"),
        "user-check" => svg_file!("user-check"),
        "cloud" => svg_file!("cloud-duotone"),
        _ => return None,
    })
}
