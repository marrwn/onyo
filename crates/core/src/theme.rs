//! Color palettes: the four presets plus the user's optional overrides.
//! Pure data and math, no UI types. The app converts these u32s (0xRRGGBB)
//! into whatever color type GPUI wants.

use crate::settings::{parse_hex_color, Appearance, ThemePreset};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Behind everything (the window).
    pub window_bg: u32,
    /// The slim side rail.
    pub rail_bg: u32,
    /// The main panel (this is the fallback when there is no wallpaper).
    pub surface: u32,
    pub panel_border: u32,
    pub text: u32,
    /// Secondary labels.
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

    /// The next preset in the list, wrapping around.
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

impl Palette {
    /// Preset first, then the user's overrides on top. A malformed override
    /// is ignored (settings sanitizing normally removes those already).
    pub fn resolve(appearance: &Appearance) -> Palette {
        let mut p = appearance.theme.palette();
        let pick = |value: &Option<String>| value.as_deref().and_then(parse_hex_color);
        if let Some(c) = pick(&appearance.accent) {
            p.accent = c;
        }
        if let Some(c) = pick(&appearance.text) {
            p.text = c;
        }
        if let Some(c) = pick(&appearance.surface) {
            p.surface = c;
        }
        p
    }

    /// Readable text color to put on top of the accent (e.g. on a button).
    pub fn on_accent(&self) -> u32 {
        best_text_on(self.accent)
    }
}

// ------------------------------------------------------ contrast helpers ----

fn channel(value: u32) -> f64 {
    let c = value as f64 / 255.0;
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG relative luminance of 0xRRGGBB.
pub fn relative_luminance(rgb: u32) -> f64 {
    0.2126 * channel((rgb >> 16) & 0xff)
        + 0.7152 * channel((rgb >> 8) & 0xff)
        + 0.0722 * channel(rgb & 0xff)
}

/// WCAG contrast ratio, 1.0 (identical) to 21.0 (black on white).
pub fn contrast_ratio(a: u32, b: u32) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Near-black or white, whichever reads better on `bg`.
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

    #[test]
    fn every_preset_is_readable() {
        for preset in ThemePreset::ALL {
            let p = preset.palette();
            let name = preset.label();
            assert!(contrast_ratio(p.text, p.surface) >= 4.5, "{name}: text on surface");
            assert!(contrast_ratio(p.text, p.window_bg) >= 4.5, "{name}: text on window");
            assert!(contrast_ratio(p.muted_text, p.surface) >= 3.0, "{name}: muted on surface");
            assert!(contrast_ratio(p.muted_text, p.rail_bg) >= 3.0, "{name}: muted on rail");
            assert!(contrast_ratio(p.accent, p.surface) >= 3.0, "{name}: accent on surface");
            assert!(contrast_ratio(p.on_accent(), p.accent) >= 4.5, "{name}: text on accent");
        }
    }

    #[test]
    fn next_visits_every_preset_then_wraps() {
        let start = ThemePreset::WarmDark;
        let mut seen = vec![start];
        let mut cur = start.next();
        while cur != start {
            assert!(!seen.contains(&cur), "cycle repeated {cur:?} early");
            seen.push(cur);
            cur = cur.next();
        }
        assert_eq!(seen.len(), ThemePreset::ALL.len());
    }

    #[test]
    fn presets_are_visually_distinct() {
        let windows: Vec<u32> = ThemePreset::ALL.iter().map(|p| p.palette().window_bg).collect();
        for (i, a) in windows.iter().enumerate() {
            for b in &windows[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn default_appearance_resolves_to_warm_dark() {
        assert_eq!(Palette::resolve(&Appearance::default()), ThemePreset::WarmDark.palette());
    }

    #[test]
    fn overrides_apply_on_top_of_the_preset() {
        let mut a = Appearance::default();
        a.theme = ThemePreset::MutedSage;
        a.accent = Some("#112233".to_string());
        a.surface = Some("445566".to_string());
        let p = Palette::resolve(&a);
        assert_eq!(p.accent, 0x112233);
        assert_eq!(p.surface, 0x445566);
        assert_eq!(p.text, ThemePreset::MutedSage.palette().text); // untouched
    }

    #[test]
    fn malformed_override_is_ignored() {
        let mut a = Appearance::default();
        a.text = Some("not-a-color".to_string());
        assert_eq!(Palette::resolve(&a).text, ThemePreset::WarmDark.palette().text);
    }

    #[test]
    fn contrast_math_matches_known_values() {
        assert!((contrast_ratio(0x000000, 0xffffff) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(0x777777, 0x777777) - 1.0).abs() < 1e-9);
        assert_eq!(best_text_on(0xffffff), 0x111111);
        assert_eq!(best_text_on(0x000000), 0xffffff);
    }
}
