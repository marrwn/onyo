//! Small shared UI helpers.

use gpui_kit::*;

/// A themed button. Attach `.on_click(...)` at the call site.
pub fn pill(id: &'static str, label: &str, bg: Rgba, fg: Rgba) -> Stateful<Div> {
    div()
        .id(id)
        .px_4()
        .py_2()
        .rounded_lg()
        .bg(bg)
        .text_color(fg)
        .cursor_pointer()
        .hover(|style| style.opacity(0.85))
        .child(label.to_string())
}

pub fn avatar(color: u32) -> impl IntoElement {
    div().size(px(32.)).rounded_full().bg(rgb(color))
}
