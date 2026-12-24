//! Authoritative clock customization config and typed commands for `studyroom`.
//!
//! Persisted as part of `Settings` in `studyroom-core`. Keeps timer state
//! authoritative and monotonic while letting users customize style, size,
//! font, and placement.

use serde::{Deserialize, Serialize};

use crate::settings::lenient;

/// Default minimum horizontal margin in logical pixels when anchoring/clamping.
pub const DEFAULT_HORIZONTAL_MARGIN: i32 = 16;

/// Visible work area of a monitor/display (in logical pixels).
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

/// Persisted logical window bounds, keyed by display/monitor identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_id: Option<String>,
}

/// Visual rendering style for the clock readout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClockStyle {
    #[default]
    TabularDigital,
    DotMatrix,
    MinimalPill,
    ProgressRing,
    AnalogCompact,
}

impl ClockStyle {
    pub const ALL: [ClockStyle; 5] = [
        ClockStyle::TabularDigital,
        ClockStyle::DotMatrix,
        ClockStyle::MinimalPill,
        ClockStyle::ProgressRing,
        ClockStyle::AnalogCompact,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ClockStyle::TabularDigital => "Tabular",
            ClockStyle::DotMatrix => "Dot Matrix",
            ClockStyle::MinimalPill => "Minimal",
            ClockStyle::ProgressRing => "Ring",
            ClockStyle::AnalogCompact => "Analog",
        }
    }
}

/// Named size preset for the clock readout.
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

/// Font family choice for the clock readout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClockFont {
    SystemSans,
    #[default]
    TabularMono,
    EditorialSerif,
}

impl ClockFont {
    pub const ALL: [ClockFont; 3] = [
        ClockFont::SystemSans,
        ClockFont::TabularMono,
        ClockFont::EditorialSerif,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ClockFont::SystemSans => "Sans",
            ClockFont::TabularMono => "Mono",
            ClockFont::EditorialSerif => "Serif",
        }
    }

    /// Preferred font family name for GPUI. `None` uses the system default.
    pub fn family(self) -> Option<&'static str> {
        match self {
            ClockFont::SystemSans => None,
            ClockFont::TabularMono => Some("Consolas"),
            ClockFont::EditorialSerif => Some("Georgia"),
        }
    }
}

/// Screen anchor for the floating island / clock surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClockAnchor {
    /// Flush `y = 0` top-center blended notch contour (default).
    #[default]
    TopCenter,
    TopLeft,
    TopRight,
    BottomCenter,
    /// Free-docked position for secondary monitors / `MiniTimer`.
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

/// Placement configuration for the clock / Floating Island window.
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
    /// True when the island should render the flush `y = 0` blended concave notch contour.
    pub fn is_top_blended(&self) -> bool {
        self.anchor == ClockAnchor::TopCenter && self.offset_y == 0
    }

    /// Compute clamped logical window bounds inside `work_area`.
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

/// Persisted clock customization options.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClockCustomization {
    #[serde(deserialize_with = "lenient")]
    pub style: ClockStyle,
    #[serde(deserialize_with = "lenient")]
    pub size: ClockSize,
    #[serde(deserialize_with = "lenient")]
    pub font: ClockFont,
    /// Optional explicit scale override clamped to `0.75..=1.5`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_scale: Option<f32>,
    pub placement: ClockPlacement,
}

impl Default for ClockCustomization {
    fn default() -> Self {
        Self {
            style: ClockStyle::TabularDigital,
            size: ClockSize::Default,
            font: ClockFont::TabularMono,
            custom_scale: None,
            placement: ClockPlacement::default(),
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
            ClockCommand::ResetClockCustomization => *self = ClockCustomization::default(),
        }
        self.sanitize();
    }
}

/// Typed commands for updating `ClockCustomization`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClockCommand {
    SetClockStyle(ClockStyle),
    SetClockSize(ClockSize),
    SetClockFont(ClockFont),
    SetClockPlacement(ClockPlacement),
    ResetClockCustomization,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_top_center_blended() {
        let c = ClockCustomization::default();
        assert_eq!(c.style, ClockStyle::TabularDigital);
        assert_eq!(c.size, ClockSize::Default);
        assert_eq!(c.font, ClockFont::TabularMono);
        assert!(c.placement.is_top_blended());
    }

    #[test]
    fn sanitize_clamps_scale_and_offsets() {
        let mut c = ClockCustomization {
            custom_scale: Some(9.0),
            placement: ClockPlacement {
                offset_x: 9999,
                offset_y: -9999,
                ..ClockPlacement::default()
            },
            ..ClockCustomization::default()
        };
        c.sanitize();
        assert_eq!(c.effective_scale(), 1.5);
        assert_eq!(c.placement.offset_x, 2000);
        assert_eq!(c.placement.offset_y, -1000);
    }

    #[test]
    fn compute_bounds_clamps_to_work_area() {
        let area = WorkArea {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let top_center = ClockPlacement::default().compute_bounds(&area, 220, 42);
        assert_eq!((top_center.x, top_center.y), ((1920 - 220) / 2, 0));

        let off_screen = ClockPlacement {
            anchor: ClockAnchor::TopRight,
            offset_x: 500,
            offset_y: -50,
            monitor_id: None,
        }
        .compute_bounds(&area, 220, 42);
        assert_eq!((off_screen.x, off_screen.y), (1920 - 220, 0));
    }

    #[test]
    fn apply_commands_and_reset() {
        let mut c = ClockCustomization::default();
        c.apply(ClockCommand::SetClockStyle(ClockStyle::DotMatrix));
        c.apply(ClockCommand::SetClockSize(ClockSize::Large));
        c.apply(ClockCommand::SetClockFont(ClockFont::EditorialSerif));
        c.apply(ClockCommand::SetClockPlacement(ClockPlacement {
            anchor: ClockAnchor::TopLeft,
            offset_x: 20,
            offset_y: 12,
            monitor_id: Some("DP-1".into()),
        }));
        assert_eq!(c.style, ClockStyle::DotMatrix);
        assert_eq!(c.size, ClockSize::Large);
        assert_eq!(c.font, ClockFont::EditorialSerif);
        assert!(!c.placement.is_top_blended());

        c.apply(ClockCommand::ResetClockCustomization);
        assert_eq!(c, ClockCustomization::default());
    }
}
