//! Bundled fonts, one per choice in Settings.
//!
//! The files live in `assets/fonts` and are compiled into the binary, so the
//! app looks the same on a machine with no extra fonts installed. All four
//! families are open source under the SIL Open Font License; the licence
//! texts ship next to the fonts.

use std::borrow::Cow;

use gpui_kit::*;
use studyroom_core::FontChoice;

const PRESS_START_2P: &[u8] = include_bytes!("../assets/fonts/PressStart2P-Regular.ttf");
const IBM_PLEX_MONO: &[u8] = include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf");
const IBM_PLEX_MONO_BOLD: &[u8] = include_bytes!("../assets/fonts/IBMPlexMono-Bold.ttf");
const VARELA_ROUND: &[u8] = include_bytes!("../assets/fonts/VarelaRound-Regular.ttf");
const CRIMSON_TEXT: &[u8] = include_bytes!("../assets/fonts/CrimsonText-Regular.ttf");
const CRIMSON_TEXT_BOLD: &[u8] = include_bytes!("../assets/fonts/CrimsonText-Bold.ttf");

/// Family names as they are written inside the font files.
pub const PIXEL_FAMILY: &str = "Press Start 2P";
pub const MONO_FAMILY: &str = "IBM Plex Mono";
pub const ROUNDED_FAMILY: &str = "Varela Round";
pub const SERIF_FAMILY: &str = "Crimson Text";

/// The family a font choice renders in.
pub fn family(choice: FontChoice) -> &'static str {
    match choice {
        FontChoice::Pixel => PIXEL_FAMILY,
        FontChoice::Mono => MONO_FAMILY,
        FontChoice::Rounded => ROUNDED_FAMILY,
        FontChoice::Serif => SERIF_FAMILY,
    }
}

/// Every choice, with the name shown in Settings.
pub const CHOICES: [(FontChoice, &str); 4] = [
    (FontChoice::Pixel, "Pixel"),
    (FontChoice::Mono, "Mono"),
    (FontChoice::Rounded, "Rounded"),
    (FontChoice::Serif, "Serif"),
];

/// Register the bundled fonts with the text system. Call once at startup,
/// before the first window is drawn.
pub fn install(cx: &mut App) {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(PRESS_START_2P),
        Cow::Borrowed(IBM_PLEX_MONO),
        Cow::Borrowed(IBM_PLEX_MONO_BOLD),
        Cow::Borrowed(VARELA_ROUND),
        Cow::Borrowed(CRIMSON_TEXT),
        Cow::Borrowed(CRIMSON_TEXT_BOLD),
    ];
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("could not load the bundled fonts: {e}");
    }
}
