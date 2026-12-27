//! Small shared UI helpers.

use gpui_kit::*;

/// One of the icons from `assets.rs`, tinted with `color`.
pub fn icon(name: &str, size: f32, color: Rgba) -> Svg {
    svg()
        .path(format!("studyroom/{name}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(color)
}
