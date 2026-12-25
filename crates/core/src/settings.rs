//! User settings: a plain data model that round-trips through a TOML file.
//!
//! Design rules (all covered by tests):
//! - Every field has a default, so missing keys or older files still load.
//! - An unknown enum value (e.g. a theme from a newer app version) falls back
//!   to that field's default WITHOUT discarding the rest of the file.
//! - Out-of-range numbers and malformed colors are repaired by `sanitize`.
//! - A file that cannot be parsed is moved aside (never deleted) and defaults
//!   are used, so the app always starts.
//! - Saves are atomic: write a temp file, fsync, rename over the real one.
//!
//! This module does file IO on an explicit path. Choosing WHERE that path is
//! (the OS config directory) is the app crate's job.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Deserializer, Serialize};

use crate::clock::ClockCustomization;
use crate::theme::CustomTheme;
use crate::timer::Config;

/// Bump when the file format changes in a way old apps cannot read.
pub const CURRENT_VERSION: u32 = 2;

/// Deserialize `T`, but fall back to `T::default()` if the value is invalid
/// (for example an enum variant this version of the app doesn't know).
pub(crate) fn lenient<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(T::deserialize(d).unwrap_or_default())
}

// ---------------------------------------------------------------- enums ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemePreset {
    #[default]
    WarmDark,
    SoftPaper,
    MutedSage,
    CrispMono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FontChoice {
    #[default]
    Pixel,
    Mono,
    Rounded,
    Serif,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackgroundKind {
    #[default]
    Solid,
    Gradient,
    Image,
}

// -------------------------------------------------------------- sections ----

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimerSettings {
    pub focus_minutes: u32,
    pub short_break_minutes: u32,
    pub long_break_minutes: u32,
    pub sessions_per_cycle: u32,
    /// Start the next phase without pressing play.
    pub auto_start: bool,
    pub chime: bool,
    pub daily_goal_minutes: u32,
}

impl Default for TimerSettings {
    fn default() -> Self {
        Self {
            focus_minutes: 25,
            short_break_minutes: 5,
            long_break_minutes: 15,
            sessions_per_cycle: 4,
            auto_start: false,
            chime: true,
            daily_goal_minutes: 120,
        }
    }
}

impl TimerSettings {
    pub fn to_config(&self) -> Config {
        let mins = |m: u32| Duration::from_secs(u64::from(m) * 60);
        Config {
            focus: mins(self.focus_minutes),
            short_break: mins(self.short_break_minutes),
            long_break: mins(self.long_break_minutes),
            focus_sessions_per_cycle: self.sessions_per_cycle,
        }
    }
}

/// The selected theme: a fixed preset, or one of the user's custom themes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    #[serde(deserialize_with = "lenient")]
    pub theme: ThemePreset,
    #[serde(deserialize_with = "lenient")]
    pub font: FontChoice,
    /// `Some(id)` when a custom theme is selected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_custom: Option<u32>,
    /// Read from version 1 files only, then migrated to a custom theme.
    #[serde(skip_serializing)]
    pub(crate) accent: Option<String>,
    #[serde(skip_serializing)]
    pub(crate) text: Option<String>,
    #[serde(skip_serializing)]
    pub(crate) surface: Option<String>,
    pub custom_themes: Vec<CustomTheme>,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: ThemePreset::default(),
            font: FontChoice::default(),
            active_custom: None,
            accent: None,
            text: None,
            surface: None,
            custom_themes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Background {
    #[serde(deserialize_with = "lenient")]
    pub kind: BackgroundKind,
    /// Used when `kind = "solid"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Used when `kind = "gradient"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient_from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient_to: Option<String>,
    /// Used when `kind = "image"`. Always a local file the user picked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
    /// Darkening layer over the background, 0 to 100 percent.
    pub dim: u32,
    /// Blur radius in pixels, 0 to 40.
    pub blur: u32,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            kind: BackgroundKind::default(),
            color: None,
            gradient_from: None,
            gradient_to: None,
            image_path: None,
            dim: 35,
            blur: 0,
        }
    }
}

/// Small UI state worth remembering between launches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    /// True when the sidebar is hidden.
    pub sidebar_collapsed: bool,
    /// Blurred, translucent sidebar.
    pub glass: bool,
    /// Derive the UI colors from the wallpaper.
    pub wallpaper_colors: bool,
    #[serde(deserialize_with = "lenient")]
    pub mode: Mode,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    /// Empty means the system default font.
    pub font: String,
    pub font_size: u32,
    /// Font file family for the clock. Empty means use the clock font preset.
    pub clock_family: String,
    /// Thin progress bar under the clock.
    pub show_progress: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            sidebar_collapsed: false,
            glass: true,
            wallpaper_colors: true,
            mode: Mode::System,
            name: String::new(),
            avatar: None,
            font: "Mochiy Pop One".to_string(),
            font_size: 15,
            clock_family: String::new(),
            show_progress: false,
        }
    }
}

// ------------------------------------------------------------- top level ----

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub timer: TimerSettings,
    pub appearance: Appearance,
    pub background: Background,
    pub ui: UiSettings,
    pub clock: ClockCustomization,
    pub discord: DiscordSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            timer: TimerSettings::default(),
            appearance: Appearance::default(),
            background: Background::default(),
            ui: UiSettings::default(),
            clock: ClockCustomization::default(),
            discord: DiscordSettings::default(),
        }
    }
}

/// Discord Rich Presence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordSettings {
    pub enabled: bool,
    /// First and second line. They may hold variables such as `{status}`.
    pub title: String,
    pub subtitle: String,
    /// Index of the chosen logo color.
    pub logo: usize,
    /// Show the "Get Onyo" button.
    pub button: bool,
}

impl Default for DiscordSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            title: "{status}".into(),
            subtitle: "{today} focused today".into(),
            logo: 0,
            button: true,
        }
    }
}

/// What happened when loading, so the app can tell the user if needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    /// File read normally.
    Loaded,
    /// No file yet (first run). Defaults in use.
    Missing,
    /// File was unreadable or invalid. It was moved to `backup` (if the move
    /// worked) and defaults are in use.
    Recovered { backup: Option<PathBuf> },
    /// File was written by a newer app version. It was read as far as
    /// possible and copied to `backup` before we could overwrite it.
    NewerVersion { backup: Option<PathBuf> },
}

impl Settings {
    /// Parse and repair. Fails only if the text is not valid TOML of the
    /// expected shape.
    pub fn from_toml_str(text: &str) -> Result<Self, toml::de::Error> {
        let mut settings: Settings = toml::from_str(text)?;
        settings.sanitize();
        Ok(settings)
    }

    pub fn to_toml_string(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    /// Clamp numbers into sane ranges and drop malformed colors.
    pub fn sanitize(&mut self) {
        let t = &mut self.timer;
        t.focus_minutes = t.focus_minutes.clamp(1, 240);
        t.short_break_minutes = t.short_break_minutes.clamp(1, 240);
        t.long_break_minutes = t.long_break_minutes.clamp(1, 240);
        t.sessions_per_cycle = t.sessions_per_cycle.clamp(1, 12);

        self.ui.font_size = self.ui.font_size.clamp(12, 20);
        self.clock.sanitize();
        self.background.dim = self.background.dim.min(100);
        self.background.blur = self.background.blur.min(40);

        for slot in [
            &mut self.background.color,
            &mut self.background.gradient_from,
            &mut self.background.gradient_to,
        ] {
            if slot
                .as_deref()
                .is_some_and(|s| parse_hex_color(s).is_none())
            {
                *slot = None;
            }
        }

        self.appearance.migrate_overrides();
        if self.appearance.active_theme().is_none() {
            self.appearance.active_custom = None;
        }

        if self.version < CURRENT_VERSION {
            // Place for future migrations: match on the old version here.
            self.version = CURRENT_VERSION;
        }
    }

    /// Never fails and never panics: worst case you get defaults.
    pub fn load(path: &Path) -> (Settings, LoadOutcome) {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return (Settings::default(), LoadOutcome::Missing);
            }
            Err(_) => {
                let backup = move_aside(path);
                return (Settings::default(), LoadOutcome::Recovered { backup });
            }
        };

        match Settings::from_toml_str(&text) {
            Ok(settings) if settings.version > CURRENT_VERSION => {
                let backup = copy_aside(path, &format!("v{}-backup", settings.version));
                (settings, LoadOutcome::NewerVersion { backup })
            }
            Ok(settings) => (settings, LoadOutcome::Loaded),
            Err(_) => {
                let backup = move_aside(path);
                (Settings::default(), LoadOutcome::Recovered { backup })
            }
        }
    }

    /// Atomic save: temp file in the same directory, fsync, then rename.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }

        let mut to_write = self.clone();
        to_write.version = CURRENT_VERSION;
        let text = to_write
            .to_toml_string()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

        let tmp = aside_path(path, "tmp");
        {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
        }
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(())
    }
}

// --------------------------------------------------------------- helpers ----

/// "#rrggbb" or "rrggbb" -> 0xRRGGBB. Anything else -> None.
pub fn parse_hex_color(s: &str) -> Option<u32> {
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// "settings.toml" + "bak" -> "settings.toml.bak" (same directory).
fn aside_path(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".");
    name.push(suffix);
    path.with_file_name(name)
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Rename a bad file out of the way. Returns where it went, if it worked.
fn move_aside(path: &Path) -> Option<PathBuf> {
    let dest = aside_path(path, &format!("bad-{}", unix_secs()));
    fs::rename(path, &dest).ok().map(|_| dest)
}

fn copy_aside(path: &Path, suffix: &str) -> Option<PathBuf> {
    let dest = aside_path(path, suffix);
    fs::copy(path, &dest).ok().map(|_| dest)
}

// ----------------------------------------------------------------- tests ----

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "studyroom-test-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_round_trip_through_toml() {
        let original = Settings::default();
        let text = original.to_toml_string().unwrap();
        let parsed = Settings::from_toml_str(&text).unwrap();
        assert_eq!(parsed, original);
    }

    #[test]
    fn default_timer_settings_match_default_timer_config() {
        assert_eq!(Settings::default().timer.to_config(), Config::default());
    }

    #[test]
    fn missing_keys_fall_back_to_defaults() {
        let s = Settings::from_toml_str("[timer]\nfocus_minutes = 50\n").unwrap();
        assert_eq!(s.timer.focus_minutes, 50);
        assert_eq!(s.timer.short_break_minutes, 5);
        assert_eq!(s.appearance, Appearance::default());
        assert_eq!(s.background, Background::default());
        assert!(!s.ui.sidebar_collapsed); // no [ui] section: sidebar expanded
    }

    #[test]
    fn unknown_enum_value_resets_only_that_field() {
        let text = r#"
            [appearance]
            theme = "neon-sunset"
            font = "serif"
            [timer]
            focus_minutes = 30
        "#;
        let s = Settings::from_toml_str(text).unwrap();
        assert_eq!(s.appearance.theme, ThemePreset::WarmDark); // fell back
        assert_eq!(s.appearance.font, FontChoice::Serif); // kept
        assert_eq!(s.timer.focus_minutes, 30); // kept
    }

    #[test]
    fn sanitize_clamps_numbers_and_drops_bad_colors() {
        let text = r##"
            [timer]
            focus_minutes = 0
            sessions_per_cycle = 99
            [appearance]
            accent = "notacolor"
            text = "#E8B04A"
            [background]
            dim = 250
            blur = 999
        "##;
        let s = Settings::from_toml_str(text).unwrap();
        assert_eq!(s.timer.focus_minutes, 1);
        assert_eq!(s.timer.sessions_per_cycle, 12);
        // Old-style overrides become a custom theme; the bad one is dropped.
        assert_eq!(s.appearance.accent, None);
        assert_eq!(s.appearance.text, None);
        assert_eq!(s.appearance.custom_themes[0].text, "#E8B04A");
        assert_eq!(s.appearance.active_custom, Some(1));
        assert_eq!(s.background.dim, 100);
        assert_eq!(s.background.blur, 40);
    }

    #[test]
    fn hex_color_parsing() {
        assert_eq!(parse_hex_color("#ffffff"), Some(0xFFFFFF));
        assert_eq!(parse_hex_color("e8b04a"), Some(0xE8B04A));
        assert_eq!(parse_hex_color("#fff"), None);
        assert_eq!(parse_hex_color("#gggggg"), None);
        assert_eq!(parse_hex_color("+12345"), None);
        assert_eq!(parse_hex_color(""), None);
    }

    #[test]
    fn load_missing_file_returns_defaults() {
        let dir = temp_dir("missing");
        let (s, outcome) = Settings::load(&dir.join("settings.toml"));
        assert_eq!(s, Settings::default());
        assert_eq!(outcome, LoadOutcome::Missing);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_file_is_moved_aside_and_defaults_used() {
        let dir = temp_dir("corrupt");
        let path = dir.join("settings.toml");
        fs::write(&path, "this is = = not toml").unwrap();

        let (s, outcome) = Settings::load(&path);
        assert_eq!(s, Settings::default());
        match outcome {
            LoadOutcome::Recovered { backup: Some(b) } => {
                assert!(b.exists(), "backup should exist");
                assert!(!path.exists(), "bad file should have been moved");
                assert_eq!(fs::read_to_string(b).unwrap(), "this is = = not toml");
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn newer_version_is_read_but_backed_up_first() {
        let dir = temp_dir("newer");
        let path = dir.join("settings.toml");
        let original = "version = 99\n[timer]\nfocus_minutes = 40\n";
        fs::write(&path, original).unwrap();

        let (s, outcome) = Settings::load(&path);
        assert_eq!(s.timer.focus_minutes, 40);
        match outcome {
            LoadOutcome::NewerVersion { backup: Some(b) } => {
                assert_eq!(fs::read_to_string(b).unwrap(), original);
                assert!(path.exists());
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_then_load_round_trips_and_leaves_no_temp_file() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("nested").join("settings.toml"); // dir doesn't exist yet

        let mut s = Settings::default();
        s.timer.focus_minutes = 50;
        s.appearance.theme = ThemePreset::MutedSage;
        s.appearance.font = FontChoice::Rounded;
        s.appearance.fork_current();
        s.background.kind = BackgroundKind::Image;
        s.background.image_path = Some("/tmp/wall.png".to_string());
        s.background.dim = 60;
        s.background.blur = 12;
        s.ui.sidebar_collapsed = true;

        s.save(&path).unwrap();
        assert!(!aside_path(&path, "tmp").exists());

        let (loaded, outcome) = Settings::load(&path);
        assert_eq!(outcome, LoadOutcome::Loaded);
        assert_eq!(loaded, s);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_twice_replaces_the_file() {
        let dir = temp_dir("twice");
        let path = dir.join("settings.toml");
        let mut s = Settings::default();
        s.save(&path).unwrap();
        s.timer.focus_minutes = 45;
        s.save(&path).unwrap();
        let (loaded, _) = Settings::load(&path);
        assert_eq!(loaded.timer.focus_minutes, 45);
        let _ = fs::remove_dir_all(&dir);
    }
}
