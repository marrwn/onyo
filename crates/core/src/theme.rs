//! Themes. Presets are fixed. To change colors you fork one (or an existing
//! custom theme) and edit the copy. Pure data and math, no UI types.

use serde::{Deserialize, Serialize};

use crate::settings::{lenient, parse_hex_color, Appearance, ThemePreset};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub window_bg: u32,
    pub rail_bg: u32,
    pub surface: u32,
    pub panel_border: u32,
    pub text: u32,
    pub muted_text: u32,
    pub accent: u32,
}

const WARM_DARK: Palette = Palette {
    window_bg: 0x1e1e1e,
    rail_bg: 0x111111,
    surface: 0x3a2f1e,
    panel_border: 0x5c4a1e,
    text: 0xffffff,
    muted_text: 0xc9b998,
    accent: 0xe8b04a,
};

const SOFT_PAPER: Palette = Palette {
    window_bg: 0xe9e4da,
    rail_bg: 0xd9d2c4,
    surface: 0xf6f1e7,
    panel_border: 0xc9bfa8,
    text: 0x2b2620,
    muted_text: 0x5e5646,
    accent: 0x9a4f12,
};

const MUTED_SAGE: Palette = Palette {
    window_bg: 0x1b211c,
    rail_bg: 0x141914,
    surface: 0x2c3a2f,
    panel_border: 0x4a5e4d,
    text: 0xe8efe6,
    muted_text: 0xa9bcab,
    accent: 0xa3c9a8,
};

const CRISP_MONO: Palette = Palette {
    window_bg: 0x0d0d0d,
    rail_bg: 0x000000,
    surface: 0x161616,
    panel_border: 0x3a3a3a,
    text: 0xffffff,
    muted_text: 0x9a9a9a,
    accent: 0xffffff,
};

impl ThemePreset {
    pub const ALL: [ThemePreset; 4] = [
        ThemePreset::WarmDark,
        ThemePreset::SoftPaper,
        ThemePreset::MutedSage,
        ThemePreset::CrispMono,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::WarmDark => "Warm dark",
            ThemePreset::SoftPaper => "Soft paper",
            ThemePreset::MutedSage => "Muted sage",
            ThemePreset::CrispMono => "Crisp mono",
        }
    }

    pub fn next(self) -> ThemePreset {
        let i = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    pub fn palette(self) -> Palette {
        match self {
            ThemePreset::WarmDark => WARM_DARK,
            ThemePreset::SoftPaper => SOFT_PAPER,
            ThemePreset::MutedSage => MUTED_SAGE,
            ThemePreset::CrispMono => CRISP_MONO,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorRole {
    WindowBg,
    RailBg,
    Panel,
    Border,
    Text,
    MutedText,
    Accent,
}

impl ColorRole {
    pub const ALL: [ColorRole; 7] = [
        ColorRole::Accent,
        ColorRole::Text,
        ColorRole::MutedText,
        ColorRole::Panel,
        ColorRole::Border,
        ColorRole::WindowBg,
        ColorRole::RailBg,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ColorRole::WindowBg => "Window",
            ColorRole::RailBg => "Sidebar",
            ColorRole::Panel => "Panel",
            ColorRole::Border => "Border",
            ColorRole::Text => "Text",
            ColorRole::MutedText => "Soft text",
            ColorRole::Accent => "Accent",
        }
    }
}

/// A user-owned theme. Colors are "#rrggbb"; a bad or missing one falls back
/// to the matching color of `base`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomTheme {
    pub id: u32,
    pub name: String,
    #[serde(deserialize_with = "lenient")]
    pub base: ThemePreset,
    pub window_bg: String,
    pub rail_bg: String,
    pub surface: String,
    pub panel_border: String,
    pub text: String,
    pub muted_text: String,
    pub accent: String,
}

impl Default for CustomTheme {
    fn default() -> Self {
        CustomTheme::from_palette(0, "Custom".to_string(), ThemePreset::WarmDark, WARM_DARK)
    }
}

fn hex(c: u32) -> String {
    format!("#{c:06x}")
}

impl CustomTheme {
    fn from_palette(id: u32, name: String, base: ThemePreset, p: Palette) -> Self {
        Self {
            id,
            name,
            base,
            window_bg: hex(p.window_bg),
            rail_bg: hex(p.rail_bg),
            surface: hex(p.surface),
            panel_border: hex(p.panel_border),
            text: hex(p.text),
            muted_text: hex(p.muted_text),
            accent: hex(p.accent),
        }
    }

    fn color_mut(&mut self, role: ColorRole) -> &mut String {
        match role {
            ColorRole::WindowBg => &mut self.window_bg,
            ColorRole::RailBg => &mut self.rail_bg,
            ColorRole::Panel => &mut self.surface,
            ColorRole::Border => &mut self.panel_border,
            ColorRole::Text => &mut self.text,
            ColorRole::MutedText => &mut self.muted_text,
            ColorRole::Accent => &mut self.accent,
        }
    }

    pub fn palette(&self) -> Palette {
        let b = self.base.palette();
        let or = |s: &str, fallback: u32| parse_hex_color(s).unwrap_or(fallback);
        Palette {
            window_bg: or(&self.window_bg, b.window_bg),
            rail_bg: or(&self.rail_bg, b.rail_bg),
            surface: or(&self.surface, b.surface),
            panel_border: or(&self.panel_border, b.panel_border),
            text: or(&self.text, b.text),
            muted_text: or(&self.muted_text, b.muted_text),
            accent: or(&self.accent, b.accent),
        }
    }
}

impl Appearance {
    pub fn active_theme(&self) -> Option<&CustomTheme> {
        let id = self.active_custom?;
        self.custom_themes.iter().find(|t| t.id == id)
    }

    fn active_theme_mut(&mut self) -> Option<&mut CustomTheme> {
        let id = self.active_custom?;
        self.custom_themes.iter_mut().find(|t| t.id == id)
    }

    pub fn select_preset(&mut self, preset: ThemePreset) {
        self.theme = preset;
        self.active_custom = None;
    }

    pub fn select_custom(&mut self, id: u32) {
        if self.custom_themes.iter().any(|t| t.id == id) {
            self.active_custom = Some(id);
        }
    }

    /// Copy whatever is showing now into a new custom theme and select it.
    pub fn fork_current(&mut self) -> u32 {
        let colors = Palette::resolve(self);
        let base = self.active_theme().map_or(self.theme, |t| t.base);
        let id = self
            .custom_themes
            .iter()
            .map(|t| t.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let name = format!("{} copy {id}", base.label());
        self.custom_themes
            .push(CustomTheme::from_palette(id, name, base, colors));
        self.active_custom = Some(id);
        id
    }

    /// No effect while a preset is selected: presets are read-only.
    pub fn set_color(&mut self, role: ColorRole, rgb: u32) {
        if let Some(theme) = self.active_theme_mut() {
            *theme.color_mut(role) = hex(rgb & 0xff_ffff);
        }
    }

    /// Darken (negative) or lighten (positive) one color of the custom theme.
    pub fn shade_color(&mut self, role: ColorRole, percent: i32) {
        let current = role_of(Palette::resolve(self), role);
        self.set_color(role, shade(current, percent));
    }

    pub fn delete_active(&mut self) {
        if let Some(id) = self.active_custom.take() {
            self.custom_themes.retain(|t| t.id != id);
        }
    }

    /// Version 1 files stored per-color overrides on top of a preset. Turn
    /// them into a custom theme so nobody loses their colors.
    pub(crate) fn migrate_overrides(&mut self) {
        let legacy = [
            (ColorRole::Accent, self.accent.take()),
            (ColorRole::Text, self.text.take()),
            (ColorRole::Panel, self.surface.take()),
        ];
        let valid: Vec<(ColorRole, String)> = legacy
            .into_iter()
            .filter_map(|(role, v)| {
                v.filter(|s| parse_hex_color(s).is_some())
                    .map(|s| (role, s))
            })
            .collect();
        if valid.is_empty() {
            return;
        }
        self.fork_current();
        if let Some(theme) = self.active_theme_mut() {
            for (role, value) in valid {
                *theme.color_mut(role) = value;
            }
        }
    }
}

pub fn role_of(p: Palette, role: ColorRole) -> u32 {
    match role {
        ColorRole::WindowBg => p.window_bg,
        ColorRole::RailBg => p.rail_bg,
        ColorRole::Panel => p.surface,
        ColorRole::Border => p.panel_border,
        ColorRole::Text => p.text,
        ColorRole::MutedText => p.muted_text,
        ColorRole::Accent => p.accent,
    }
}

impl Palette {
    pub fn resolve(appearance: &Appearance) -> Palette {
        match appearance.active_theme() {
            Some(custom) => custom.palette(),
            None => appearance.theme.palette(),
        }
    }

    /// A palette tinted by the wallpaper's main color.
    pub fn from_wallpaper(seed: u32, dark: bool) -> Palette {
        let s = |percent| shade(seed, percent);
        if dark {
            Palette {
                window_bg: s(-80),
                rail_bg: s(-72),
                surface: s(-65),
                panel_border: s(-50),
                text: 0xffffff,
                muted_text: s(70),
                accent: s(45),
            }
        } else {
            Palette {
                window_bg: s(80),
                rail_bg: s(70),
                surface: s(88),
                panel_border: s(55),
                text: s(-82),
                muted_text: s(-62),
                accent: s(-45),
            }
        }
    }

    pub fn on_accent(&self) -> u32 {
        best_text_on(self.accent)
    }
}

// ----------------------------------------------------------- color tools ----

/// Mix toward white (positive percent) or black (negative percent).
pub fn shade(rgb: u32, percent: i32) -> u32 {
    let p = percent.clamp(-100, 100);
    let mix = |c: u32| -> u32 {
        let c = c as i32;
        let v = if p >= 0 {
            c + (255 - c) * p / 100
        } else {
            c * (100 + p) / 100
        };
        v.clamp(0, 255) as u32
    };
    (mix((rgb >> 16) & 0xff) << 16) | (mix((rgb >> 8) & 0xff) << 8) | mix(rgb & 0xff)
}

fn hsl(h: f64, s: f64, l: f64) -> u32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let byte = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u32;
    (byte(r) << 16) | (byte(g) << 8) | byte(b)
}

/// Picker swatches: one row of grays, then 12 hues at several lightnesses.
pub fn color_grid() -> Vec<Vec<u32>> {
    let grays: Vec<u32> = (0..12u32).map(|i| (i * 255 / 11) * 0x01_0101).collect();
    let mut rows = vec![grays];
    for lightness in [0.14, 0.28, 0.50, 0.68, 0.86] {
        rows.push(
            (0..12u32)
                .map(|i| hsl(f64::from(i) * 30.0, 0.55, lightness))
                .collect(),
        );
    }
    rows
}

fn channel(value: u32) -> f64 {
    let c = value as f64 / 255.0;
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn relative_luminance(rgb: u32) -> f64 {
    0.2126 * channel((rgb >> 16) & 0xff)
        + 0.7152 * channel((rgb >> 8) & 0xff)
        + 0.0722 * channel(rgb & 0xff)
}

pub fn contrast_ratio(a: u32, b: u32) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

pub fn best_text_on(bg: u32) -> u32 {
    const DARK: u32 = 0x111111;
    const LIGHT: u32 = 0xffffff;
    if contrast_ratio(bg, DARK) >= contrast_ratio(bg, LIGHT) {
        DARK
    } else {
        LIGHT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn every_preset_is_readable() {
        for preset in ThemePreset::ALL {
            let p = preset.palette();
            let name = preset.label();
            assert!(
                contrast_ratio(p.text, p.surface) >= 4.5,
                "{name}: text on surface"
            );
            assert!(
                contrast_ratio(p.text, p.window_bg) >= 4.5,
                "{name}: text on window"
            );
            assert!(
                contrast_ratio(p.muted_text, p.surface) >= 3.0,
                "{name}: muted on surface"
            );
            assert!(
                contrast_ratio(p.muted_text, p.rail_bg) >= 3.0,
                "{name}: muted on rail"
            );
            assert!(
                contrast_ratio(p.accent, p.surface) >= 3.0,
                "{name}: accent on surface"
            );
            assert!(
                contrast_ratio(p.on_accent(), p.accent) >= 4.5,
                "{name}: text on accent"
            );
        }
    }

    #[test]
    fn presets_cannot_be_edited() {
        let mut a = Appearance::default();
        a.set_color(ColorRole::Accent, 0x112233);
        assert_eq!(Palette::resolve(&a), ThemePreset::WarmDark.palette());
    }

    #[test]
    fn fork_copies_the_current_colors_and_edits_stay_in_the_copy() {
        let mut a = Appearance::default();
        a.select_preset(ThemePreset::MutedSage);
        a.fork_current();
        assert_eq!(Palette::resolve(&a), ThemePreset::MutedSage.palette());
        a.set_color(ColorRole::Accent, 0x112233);
        assert_eq!(Palette::resolve(&a).accent, 0x112233);
        a.select_preset(ThemePreset::MutedSage);
        assert_eq!(Palette::resolve(&a), ThemePreset::MutedSage.palette());
    }

    #[test]
    fn deleting_returns_to_the_preset_and_ids_stay_unique() {
        let mut a = Appearance::default();
        let first = a.fork_current();
        let second = a.fork_current();
        assert_ne!(first, second);
        a.delete_active();
        assert_eq!(a.custom_themes.len(), 1);
        assert_eq!(a.active_custom, None);
    }

    #[test]
    fn custom_themes_survive_toml() {
        let mut s = Settings::default();
        s.appearance.fork_current();
        s.appearance.set_color(ColorRole::Text, 0xabcdef);
        let text = s.to_toml_string().unwrap();
        assert_eq!(Settings::from_toml_str(&text).unwrap(), s);
    }

    #[test]
    fn wallpaper_palettes_stay_readable() {
        for seed in [0x000000, 0xffffff, 0xff0000, 0x00ff00, 0x3a7bd5, 0xf2d04a] {
            for dark in [true, false] {
                let p = Palette::from_wallpaper(seed, dark);
                assert!(
                    contrast_ratio(p.text, p.surface) >= 4.5,
                    "{seed:06x} {dark}"
                );
            }
        }
    }

    #[test]
    fn shading_and_grid() {
        assert_eq!(shade(0x808080, 100), 0xffffff);
        assert_eq!(shade(0x808080, -100), 0x000000);
        assert_eq!(shade(0x123456, 0), 0x123456);
        let grid = color_grid();
        assert_eq!(grid.len(), 6);
        assert!(grid.iter().all(|row| row.len() == 12));
        assert_eq!(grid[0][0], 0x000000);
        assert_eq!(grid[0][11], 0xffffff);
    }
}
