//! The one shared, observable copy of the user's settings.
//! Views hold an `Entity<SettingsModel>`, read from it when rendering, and
//! call its methods to change things. Every change is saved to disk and
//! notifies observers, so all pages update immediately.

use std::path::PathBuf;

use gpui_kit::*;
use studyroom_core::{
    best_text_on, BackgroundKind, LoadOutcome, Mode, Palette, Settings, ThemePreset,
};

/// Where the settings file lives: the OS config directory.
/// Linux: ~/.config/studyroom/settings.toml
fn settings_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "flo")
        .map(|dirs| dirs.config_dir().join("settings.toml"))
}

pub fn is_dark(p: Palette) -> bool {
    best_text_on(p.surface) == 0xffffff
}

pub struct SettingsModel {
    /// Whether the music card is on the timer page.
    pub music_visible: bool,
    /// Whether lyrics are shown with the card.
    pub music_lyrics: bool,
    pub lyrics_glow: bool,
    /// 0 picks the best result; 1.. is that entry of `lyrics::PROVIDERS`.
    pub lyrics_provider: usize,
    /// What each provider has for the current song. Empty while unknown.
    pub lyrics_found: Vec<&'static str>,
    /// Music card corner: 0 top left, 1 top right, 2 bottom left, 3 bottom right.
    pub music_corner: usize,
    /// Music card size: 0 small, 1 medium, 2 large.
    pub music_size: usize,
    pub settings: Settings,
    path: Option<PathBuf>,
    /// Set by the root view from the OS appearance.
    pub system_dark: bool,
    /// Main color of the current wallpaper, once processed.
    pub wallpaper_color: Option<u32>,
}

impl SettingsModel {
    pub fn load() -> Self {
        let path = settings_path();
        let settings = match &path {
            Some(path) => {
                let (settings, outcome) = Settings::load(path);
                println!("settings: {:?} ({})", outcome, path.display());
                if outcome == LoadOutcome::Missing {
                    // First run: write the defaults so the file exists to edit.
                    if let Err(e) = settings.save(path) {
                        eprintln!("could not save settings: {e}");
                    }
                }
                settings
            }
            None => Settings::default(),
        };
        // Kept in its own small file, next to the settings file.
        let saved = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p.with_file_name("music_card.txt")).ok())
            .unwrap_or_default();
        let mut numbers = saved.split_whitespace().map(|n| n.parse::<usize>().ok());
        let music_corner = numbers.next().flatten().filter(|&n| n < 4).unwrap_or(3);
        let music_size = numbers.next().flatten().filter(|&n| n < 3).unwrap_or(1);
        let music_visible = numbers.next().flatten() != Some(0);
        let music_lyrics = numbers.next().flatten() != Some(0);
        let lyrics_glow = numbers.next().flatten() != Some(0);
        let lyrics_provider = numbers.next().flatten().filter(|&n| n <= 4).unwrap_or(0);
        Self {
            lyrics_glow,
            lyrics_provider,
            lyrics_found: Vec::new(),
            music_lyrics,
            music_visible,
            music_corner,
            music_size,
            settings,
            path,
            system_dark: true,
            wallpaper_color: None,
        }
    }

    pub fn palette(&self) -> Palette {
        let chosen = Palette::resolve(&self.settings.appearance);
        let dark = match self.settings.ui.mode {
            Mode::Light => false,
            Mode::Dark => true,
            Mode::System => self.system_dark,
        };
        if self.settings.ui.wallpaper_colors
            && self.settings.background.kind == BackgroundKind::Image
        {
            if let Some(seed) = self.wallpaper_color {
                return Palette::from_wallpaper(seed, dark);
            }
        }
        if is_dark(chosen) == dark {
            chosen
        } else if dark {
            ThemePreset::WarmDark.palette()
        } else {
            ThemePreset::SoftPaper.palette()
        }
    }

    /// The single way to change settings: edit, repair, save, notify.
    /// (Later, for slider drags, saving here should be debounced.)
    pub fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings);
        self.settings.sanitize();
        if let Some(path) = &self.path {
            if let Err(e) = self.settings.save(path) {
                eprintln!("could not save settings: {e}");
            }
        }
        cx.notify();
    }

    pub fn set_music_card(&mut self, corner: usize, size: usize, cx: &mut Context<Self>) {
        self.music_corner = corner;
        self.music_size = size;
        self.save_music_card();
        cx.notify();
    }

    pub fn toggle_music_card(&mut self, cx: &mut Context<Self>) {
        self.music_visible = !self.music_visible;
        self.save_music_card();
        cx.notify();
    }

    pub fn toggle_lyrics(&mut self, cx: &mut Context<Self>) {
        self.music_lyrics = !self.music_lyrics;
        self.save_music_card();
        cx.notify();
    }

    pub fn toggle_glow(&mut self, cx: &mut Context<Self>) {
        self.lyrics_glow = !self.lyrics_glow;
        self.save_music_card();
        cx.notify();
    }

    pub fn set_lyrics_provider(&mut self, provider: usize, cx: &mut Context<Self>) {
        self.lyrics_provider = provider;
        self.save_music_card();
        cx.notify();
    }

    fn save_music_card(&self) {
        if let Some(path) = &self.path {
            let file = path.with_file_name("music_card.txt");
            let text = format!(
                "{} {} {} {} {} {}",
                self.music_corner,
                self.music_size,
                u8::from(self.music_visible),
                u8::from(self.music_lyrics),
                u8::from(self.lyrics_glow),
                self.lyrics_provider
            );
            if let Err(e) = std::fs::write(file, text) {
                eprintln!("could not save music card: {e}");
            }
        }
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.edit(cx, |s| s.ui.sidebar_collapsed = !s.ui.sidebar_collapsed);
    }
}
