//! UI-free core of the study timer app.
//!
//! Rule: nothing in this crate may import GPUI or touch the network.
//! That keeps it unit-testable now and reusable by "room mode" later.

pub mod sessions;
pub mod settings;
pub mod sound;
pub mod stats;
pub mod theme;
pub mod timer;

pub use sessions::{unix_now, Session, SessionStore};
pub use settings::{
    parse_hex_color, Appearance, Background, BackgroundKind, FontChoice, LoadOutcome, Settings,
    ThemePreset, TimerSettings, UiSettings,
};
pub use sound::chime_wav;
pub use stats::{
    clock_label, day_start, human_duration, long_day_label, short_day_label, summarize, DayTotal,
    Summary,
};
pub use theme::{
    best_text_on, color_grid, contrast_ratio, role_of, shade, ColorRole, CustomTheme, Palette,
};
pub use timer::{format_mm_ss, Config, Phase, PhaseEnd, Timer};
