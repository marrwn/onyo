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

/// A circular icon button. Attach `.on_click(...)` at the call site.
pub fn round_button(id: &'static str, name: &str, size: f32, bg: Rgba, fg: Rgba) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded_full()
        .bg(bg)
        .cursor_pointer()
        .hover(|style| style.opacity(0.85))
        .active(|style| style.opacity(0.6))
        .child(icon(name, size * 0.42, fg))
}

pub fn avatar(color: u32) -> impl IntoElement {
    div()
        .size(px(36.))
        .rounded_full()
        .border_2()
        .border_color(rgb(0xffffff))
        .bg(rgb(color))
}
