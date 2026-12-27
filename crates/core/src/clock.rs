//! Authoritative clock customization config and typed commands.

use serde::{Deserialize, Serialize};

use crate::settings::lenient;

pub const DEFAULT_HORIZONTAL_MARGIN: i32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl WorkArea {
    pub fn clamp_bounds(&self, mut bounds: WindowBounds) -> WindowBounds {
        bounds.width = bounds.width.min(self.width.max(1));
        bounds.height = bounds.height.min(self.height.max(1));
        let max_x = self.x + (self.width.saturating_sub(bounds.width)) as i32;
        let max_y = self.y + (self.height.saturating_sub(bounds.height)) as i32;
        bounds.x = bounds.x.clamp(self.x, max_x.max(self.x));
        bounds.y = bounds.y.clamp(self.y, max_y.max(self.y));
        bounds
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClockStyle {
    #[default]
    TabularDigital,
}

impl ClockStyle {
    pub const ALL: [ClockStyle; 1] = [ClockStyle::TabularDigital];

    pub fn label(self) -> &'static str {
        match self {
            ClockStyle::TabularDigital => "Default",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClockSize {
    Compact,
    #[default]
    Default,
    Large,
}

impl ClockSize {
    pub const ALL: [ClockSize; 3] = [ClockSize::Compact, ClockSize::Default, ClockSize::Large];

    pub fn label(self) -> &'static str {
        match self {
            ClockSize::Compact => "Compact",
            ClockSize::Default => "Default",
            ClockSize::Large => "Large",
        }
    }

    pub fn scale(self) -> f32 {
        match self {
            ClockSize::Compact => 0.85,
            ClockSize::Default => 1.0,
            ClockSize::Large => 1.2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClockFont {
    #[default]
    DefaultBold,
    DefaultLight,
    Soft,
    Bubble,
    MinimalLight,
    Minimal,
    Serif,
    SerifCondensed,
    Sporty,
    HeavyWide,
    Digital,
    Handwritten,
    SystemSans,
    TabularMono,
    EditorialSerif,
}

impl ClockFont {
    pub const ALL: [ClockFont; 12] = [
        ClockFont::DefaultBold,
        ClockFont::DefaultLight,
        ClockFont::Soft,
        ClockFont::Bubble,
        ClockFont::MinimalLight,
        ClockFont::Minimal,
        ClockFont::Serif,
        ClockFont::SerifCondensed,
        ClockFont::Sporty,
        ClockFont::HeavyWide,
        ClockFont::Digital,
        ClockFont::Handwritten,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::DefaultBold => "Default Bold",
            Self::DefaultLight => "Default Light",
            Self::Soft => "Soft",
            Self::Bubble => "Bubble",
            Self::MinimalLight => "Minimal Light",
            Self::Minimal => "Minimal",
            Self::Serif => "Serif",
            Self::SerifCondensed => "Serif Condensed",
            Self::Sporty => "Sporty",
            Self::HeavyWide => "Heavy Wide",
            Self::Digital => "Digital",
            Self::Handwritten => "Handwritten",
            Self::SystemSans => "Sans",
            Self::TabularMono => "Mono",
            Self::EditorialSerif => "Serif",
        }
    }

    pub fn family(self) -> Option<&'static str> {
        match self {
            Self::DefaultBold | Self::DefaultLight | Self::Minimal | Self::MinimalLight => None,
            Self::Soft => Some("Consolas"),
            Self::Bubble => Some("Mochiy Pop One"),
            Self::Serif => Some("Georgia"),
            Self::SerifCondensed => Some("Times New Roman"),
            Self::Sporty => Some("Monoton"),
            Self::HeavyWide => Some("Ruslan Display"),
            Self::Digital => Some("Consolas"),
            Self::Handwritten => Some("Rock Salt"),
            Self::SystemSans => None,
            Self::TabularMono => Some("Consolas"),
            Self::EditorialSerif => Some("Georgia"),
        }
    }

    pub fn is_bold(self) -> bool {
        matches!(
            self,
            Self::DefaultBold | Self::Bubble | Self::HeavyWide | Self::Digital
        )
    }

    pub fn is_italic(self) -> bool {
        matches!(self, Self::Handwritten)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClockAnchor {
    #[default]
    TopCenter,
    TopLeft,
    TopRight,
    BottomCenter,
    FreeDock,
}

impl ClockAnchor {
    pub const ALL: [ClockAnchor; 5] = [
        ClockAnchor::TopCenter,
        ClockAnchor::TopLeft,
        ClockAnchor::TopRight,
        ClockAnchor::BottomCenter,
        ClockAnchor::FreeDock,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ClockAnchor::TopCenter => "Top Center",
            ClockAnchor::TopLeft => "Top Left",
            ClockAnchor::TopRight => "Top Right",
            ClockAnchor::BottomCenter => "Bottom",
            ClockAnchor::FreeDock => "Free Dock",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ClockPlacement {
    #[serde(deserialize_with = "lenient")]
    pub anchor: ClockAnchor,
    pub offset_x: i32,
    pub offset_y: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monitor_id: Option<String>,
}

impl ClockPlacement {
    pub fn is_top_blended(&self) -> bool {
        self.anchor == ClockAnchor::TopCenter && self.offset_y == 0
    }

    pub fn compute_bounds(&self, area: &WorkArea, width: u32, height: u32) -> WindowBounds {
        let w = width.min(area.width.max(1));
        let h = height.min(area.height.max(1));
        let margin = DEFAULT_HORIZONTAL_MARGIN;

        let (base_x, base_y) = match self.anchor {
            ClockAnchor::TopCenter => {
                (area.x + ((area.width.saturating_sub(w)) / 2) as i32, area.y)
            }
            ClockAnchor::TopLeft => (area.x + margin, area.y),
            ClockAnchor::TopRight => (
                area.x + area.width.saturating_sub(w) as i32 - margin,
                area.y,
            ),
            ClockAnchor::BottomCenter => (
                area.x + ((area.width.saturating_sub(w)) / 2) as i32,
                area.y + area.height.saturating_sub(h) as i32 - margin,
            ),
            ClockAnchor::FreeDock => (
                area.x + ((area.width.saturating_sub(w)) / 2) as i32,
                area.y + ((area.height.saturating_sub(h)) / 2) as i32,
            ),
        };

        area.clamp_bounds(WindowBounds {
            x: base_x + self.offset_x,
            y: base_y + self.offset_y,
            width: w,
            height: h,
            display_id: self.monitor_id.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClockCustomization {
    #[serde(deserialize_with = "lenient")]
    pub style: ClockStyle,
    #[serde(deserialize_with = "lenient")]
    pub size: ClockSize,
    #[serde(deserialize_with = "lenient")]
    pub font: ClockFont,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_scale: Option<f32>,
    pub placement: ClockPlacement,
    pub use_24h: bool,
    pub show_seconds: bool,
    pub show_greeting: bool,
    pub dynamic_greeting: bool,
}

impl Default for ClockCustomization {
    fn default() -> Self {
        Self {
            style: ClockStyle::TabularDigital,
            size: ClockSize::Default,
            font: ClockFont::DefaultBold,
            custom_scale: None,
            placement: ClockPlacement::default(),
            use_24h: false,
            show_seconds: false,
            show_greeting: true,
            dynamic_greeting: false,
        }
    }
}

impl ClockCustomization {
    pub fn effective_scale(&self) -> f32 {
        self.custom_scale
            .unwrap_or_else(|| self.size.scale())
            .clamp(0.75, 1.5)
    }

    pub fn sanitize(&mut self) {
        if let Some(scale) = &mut self.custom_scale {
            *scale = scale.clamp(0.75, 1.5);
        }
        self.placement.offset_x = self.placement.offset_x.clamp(-2000, 2000);
        self.placement.offset_y = self.placement.offset_y.clamp(-1000, 1000);
    }

    pub fn apply(&mut self, cmd: ClockCommand) {
        match cmd {
            ClockCommand::SetClockStyle(style) => self.style = style,
            ClockCommand::SetClockSize(size) => {
                self.size = size;
                self.custom_scale = None;
            }
            ClockCommand::SetClockFont(font) => self.font = font,
            ClockCommand::SetClockPlacement(placement) => self.placement = placement,
            ClockCommand::SetUse24h(v) => self.use_24h = v,
            ClockCommand::SetShowSeconds(v) => self.show_seconds = v,
            ClockCommand::SetShowGreeting(v) => self.show_greeting = v,
            ClockCommand::SetDynamicGreeting(v) => self.dynamic_greeting = v,
            ClockCommand::ResetClockCustomization => *self = ClockCustomization::default(),
        }
        self.sanitize();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClockCommand {
    SetClockStyle(ClockStyle),
    SetClockSize(ClockSize),
    SetClockFont(ClockFont),
    SetClockPlacement(ClockPlacement),
    SetUse24h(bool),
    SetShowSeconds(bool),
    SetShowGreeting(bool),
    SetDynamicGreeting(bool),
    ResetClockCustomization,
}
