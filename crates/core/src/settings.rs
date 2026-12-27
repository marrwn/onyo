//! User settings: a plain data model that round-trips through a TOML file.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Deserializer, Serialize};

use crate::clock::ClockCustomization;
use crate::theme::CustomTheme;
use crate::timer::Config;

/// Bump when the file format changes in a way old apps cannot read.
pub const CURRENT_VERSION: u32 = 3;

/// Deserialize `T`, but fall back to `T::default()` if the value is invalid.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TimerMode {
    #[default]
    Pomodoro,
    Countdown,
    Stopwatch,
    Animedoro,
    FiftyTwoSeventeen,
}

impl TimerMode {
    pub const ALL: [TimerMode; 5] = [
        TimerMode::Pomodoro,
        TimerMode::Countdown,
        TimerMode::Stopwatch,
        TimerMode::Animedoro,
        TimerMode::FiftyTwoSeventeen,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pomodoro => "Pomodoro",
            Self::Countdown => "Countdown",
            Self::Stopwatch => "Stopwatch (Count-Up)",
            Self::Animedoro => "Animedoro",
            Self::FiftyTwoSeventeen => "52/17",
        }
    }

    /// (focus, short_break, long_break, sessions_per_cycle) in minutes.
    pub fn defaults(self) -> (u32, u32, u32, u32) {
        match self {
            Self::Pomodoro => (25, 5, 15, 4),
            Self::Countdown => (25, 5, 15, 1),
            Self::Stopwatch => (25, 5, 15, 1),
            Self::Animedoro => (50, 10, 30, 4),
            Self::FiftyTwoSeventeen => (52, 17, 52, 1),
        }
    }

    pub fn is_stopwatch(self) -> bool {
        matches!(self, Self::Stopwatch)
    }

    pub fn is_one_shot(self) -> bool {
        matches!(self, Self::Countdown)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AlertSound {
    #[default]
    Sparkle,
    Chime,
    Bell,
    None,
}

impl AlertSound {
    pub const ALL: [AlertSound; 4] = [
        AlertSound::Sparkle,
        AlertSound::Chime,
        AlertSound::Bell,
        AlertSound::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Sparkle => "Sparkle",
            Self::Chime => "Chime",
            Self::Bell => "Bell",
            Self::None => "None",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TallyStyle {
    #[default]
    Dots,
    Stars,
    Bars,
    None,
}

impl TallyStyle {
    pub const ALL: [TallyStyle; 4] = [
        TallyStyle::Dots,
        TallyStyle::Stars,
        TallyStyle::Bars,
        TallyStyle::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dots => "Dots",
            Self::Stars => "Stars",
            Self::Bars => "Bars",
            Self::None => "None",
        }
    }
}

// -------------------------------------------------------------- sections ----

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimerSettings {
    #[serde(deserialize_with = "lenient")]
    pub mode: TimerMode,
    pub focus_minutes: u32,
    pub short_break_minutes: u32,
    pub long_break_minutes: u32,
    pub sessions_per_cycle: u32,
    pub auto_start: bool,
    pub chime: bool,
    pub daily_goal_minutes: u32,
    pub celebrate: bool,
    pub notification: bool,
    #[serde(deserialize_with = "lenient")]
    pub alert_sound: AlertSound,
    /// 0..=100
    pub volume: u8,
    pub show_streak: bool,
    pub show_pip_task: bool,
    #[serde(deserialize_with = "lenient")]
    pub tally_style: TallyStyle,
}

impl Default for TimerSettings {
    fn default() -> Self {
        Self {
            mode: TimerMode::default(),
            focus_minutes: 25,
            short_break_minutes: 5,
            long_break_minutes: 15,
            sessions_per_cycle: 4,
            auto_start: false,
            chime: true,
            daily_goal_minutes: 120,
            celebrate: true,
            notification: false,
            alert_sound: AlertSound::default(),
            volume: 80,
            show_streak: true,
            show_pip_task: false,
            tally_style: TallyStyle::default(),
        }
    }
}

impl TimerSettings {
    pub fn to_config(&self) -> Config {
        let mins = |m: u32| Duration::from_secs(u64::from(m) * 60);
        Config {
            mode: self.mode,
            focus: mins(self.focus_minutes),
            short_break: mins(self.short_break_minutes),
            long_break: mins(self.long_break_minutes),
            focus_sessions_per_cycle: self.sessions_per_cycle,
        }
    }

    pub fn apply_mode_defaults(&mut self) {
        let (focus, short, long, cycle) = self.mode.defaults();
        self.focus_minutes = focus;
        self.short_break_minutes = short;
        self.long_break_minutes = long;
        self.sessions_per_cycle = cycle;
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_custom: Option<u32>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient_from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
    pub dim: u32,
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
    pub sidebar_collapsed: bool,
    pub glass: bool,
    pub wallpaper_colors: bool,
    #[serde(deserialize_with = "lenient")]
    pub mode: Mode,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    pub font: String,
    pub font_size: u32,
    pub clock_family: String,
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
    pub title: String,
    pub subtitle: String,
    pub logo: usize,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    Loaded,
    Missing,
    Recovered { backup: Option<PathBuf> },
    NewerVersion { backup: Option<PathBuf> },
}

impl Settings {
    pub fn from_toml_str(text: &str) -> Result<Self, toml::de::Error> {
        let mut settings: Settings = toml::from_str(text)?;
        settings.sanitize();
        Ok(settings)
    }

    pub fn to_toml_string(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    pub fn sanitize(&mut self) {
        let t = &mut self.timer;
        t.focus_minutes = t.focus_minutes.clamp(1, 240);
        t.short_break_minutes = t.short_break_minutes.clamp(1, 240);
        t.long_break_minutes = t.long_break_minutes.clamp(1, 240);
        t.sessions_per_cycle = t.sessions_per_cycle.clamp(1, 12);
        t.volume = t.volume.min(100);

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
            self.version = CURRENT_VERSION;
        }
    }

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

pub fn parse_hex_color(s: &str) -> Option<u32> {
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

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

fn move_aside(path: &Path) -> Option<PathBuf> {
    let dest = aside_path(path, &format!("bad-{}", unix_secs()));
    fs::rename(path, &dest).ok().map(|_| dest)
}

fn copy_aside(path: &Path, suffix: &str) -> Option<PathBuf> {
    let dest = aside_path(path, suffix);
    fs::copy(path, &dest).ok().map(|_| dest)
}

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
        assert!(!s.ui.sidebar_collapsed);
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
        assert_eq!(s.appearance.theme, ThemePreset::WarmDark);
        assert_eq!(s.appearance.font, FontChoice::Serif);
        assert_eq!(s.timer.focus_minutes, 30);
    }

    #[test]
    fn hex_color_parsing() {
        assert_eq!(parse_hex_color("#ffffff"), Some(0xFFFFFF));
        assert_eq!(parse_hex_color("e8b04a"), Some(0xE8B04A));
        assert_eq!(parse_hex_color("#fff"), None);
        assert_eq!(parse_hex_color("#gggggg"), None);
    }
}
