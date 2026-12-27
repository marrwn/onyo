//! UI-free core of the study timer app.
//!
//! Rule: nothing in this crate may import GPUI or touch the network.
//! That keeps it unit-testable now and reusable by "room mode" later.

pub mod clock;
pub mod settings;
pub mod stats;
pub mod theme;
pub mod timer;

pub use clock::{
    ClockAnchor, ClockCommand, ClockCustomization, ClockFont, ClockPlacement, ClockSize,
    ClockStyle, WindowBounds, WorkArea, DEFAULT_HORIZONTAL_MARGIN,
};
pub use settings::{
    parse_hex_color, AlertSound, Appearance, Background, BackgroundKind, FontChoice, LoadOutcome,
    Mode, Settings, TallyStyle, ThemePreset, TimerMode, TimerSettings, UiSettings,
};
pub use theme::{
    best_text_on, color_grid, contrast_ratio, role_of, shade, ColorRole, CustomTheme, Palette,
};
pub use timer::{format_mm_ss, Config, Phase, PhaseEnd, Timer};
