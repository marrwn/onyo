//! The one shared, observable copy of the user's settings.
//! Views hold an `Entity<SettingsModel>`, read from it when rendering, and
//! call its methods to change things. Every change is saved to disk and
//! notifies observers, so all pages update immediately.

use std::path::PathBuf;

use gpui_kit::*;
use studyroom_core::{LoadOutcome, Palette, Settings};

/// Where the settings file lives: the OS config directory.
/// Linux: ~/.config/studyroom/settings.toml
fn settings_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "studyroom")
        .map(|dirs| dirs.config_dir().join("settings.toml"))
}

pub struct SettingsModel {
    pub settings: Settings,
    path: Option<PathBuf>,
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
        Self { settings, path }
    }

    pub fn palette(&self) -> Palette {
        Palette::resolve(&self.settings.appearance)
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

    pub fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        self.edit(cx, |s| s.appearance.theme = s.appearance.theme.next());
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.edit(cx, |s| s.ui.sidebar_collapsed = !s.ui.sidebar_collapsed);
    }
}
