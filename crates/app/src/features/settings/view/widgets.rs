use super::*;

pub(super) fn column() -> Div {
    div().flex().flex_col().gap_3()
}

pub(super) fn heading(text: &'static str, p: Palette) -> Div {
    div().mt_2().text_color(rgb(p.muted_text)).child(text)
}

pub(super) fn dot(color: u32) -> Div {
    div().size(px(14.)).rounded_full().bg(rgb(color))
}

pub(super) fn theme_card(
    id: impl Into<ElementId>,
    name: &str,
    look: Palette,
    selected: bool,
    highlight: u32,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap_2()
        .w(px(150.))
        .p_3()
        .rounded_lg()
        .border_2()
        .border_color(rgb(if selected {
            highlight
        } else {
            look.panel_border
        }))
        .bg(rgb(look.surface))
        .text_color(rgb(look.text))
        .cursor_pointer()
        .child(name.to_string())
        .child(
            div()
                .flex()
                .gap_2()
                .child(dot(look.accent))
                .child(dot(look.muted_text))
                .child(dot(look.window_bg)),
        )
}

/// A heading above a grid of cards.
pub(super) fn titled(title: &'static str, grid: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .pt_3()
        .child(div().px_3().child(title))
        .child(grid)
}

/// A clickable preview with its name under it.
pub(super) fn card(
    id: impl Into<ElementId>,
    preview: Div,
    label: &str,
    selected: bool,
    p: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .items_center()
        .gap_1()
        .w(px(112.))
        .cursor_pointer()
        .hover(|s| s.opacity(0.8))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .h(px(72.))
                .overflow_hidden()
                .rounded_lg()
                .border_2()
                .border_color(if selected {
                    rgb(p.text)
                } else {
                    rgb(p.panel_border)
                })
                .bg(rgba(0x80808020))
                .child(preview),
        )
        .child(
            div()
                .w_full()
                .flex()
                .justify_center()
                .text_size(px(12.))
                .text_color(rgb(if selected { p.text } else { p.muted_text }))
                .child(label.to_string()),
        )
}

/// A titled card whose rows are separated by thin lines.
pub(super) fn group(title: &'static str, rows: Vec<Div>) -> Div {
    let mut card = div()
        .flex()
        .flex_col()
        .rounded_xl()
        .border_1()
        .border_color(rgba(0x80808033))
        .bg(rgba(0x80808014));
    for (i, row) in rows.into_iter().enumerate() {
        card = card.child(if i == 0 {
            row
        } else {
            row.border_t_1().border_color(rgba(0x80808033))
        });
    }
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_3()
        .child(div().font_weight(FontWeight::BOLD).child(title))
        .child(card)
}

/// Title and description on the left, the control on the right.
pub(super) fn row(
    p: Palette,
    title: &'static str,
    about: impl Into<SharedString>,
    control: impl IntoElement,
) -> Div {
    div()
        .flex()
        .items_center()
        .flex_wrap()
        .justify_between()
        .gap_4()
        .px_5()
        .py_4()
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(200.))
                .gap_1()
                .child(title)
                .child(div().text_color(rgb(p.muted_text)).child(about.into())),
        )
        .child(div().flex_none().max_w_full().child(control))
}

/// An on/off switch. Attach `.on_click(...)` at the call site.
pub(super) fn switch(id: &'static str, on: bool, p: Palette) -> Stateful<Div> {
    let knob = div()
        .size(px(18.))
        .rounded_full()
        .bg(rgb(if on { p.surface } else { p.text }));
    let track = div()
        .id(id)
        .flex()
        .items_center()
        .w(px(40.))
        .h(px(22.))
        .px(px(2.))
        .rounded_full()
        .cursor_pointer()
        .bg(if on { rgb(p.text) } else { rgba(0x80808066) })
        .child(knob);
    if on {
        track.justify_end()
    } else {
        track
    }
}

/// A quiet button: outlined when `selected`, plain otherwise.
pub(super) fn signed_stepper(
    cx: &mut Context<SettingsPage>,
    p: Palette,
    key: &'static str,
    value: i32,
    step: i32,
    field: fn(&mut Settings) -> &mut i32,
) -> Div {
    let minus = chip((key, 0usize), "-", true, p).on_click(cx.listener(move |this, _, _, cx| {
        this.edit(cx, |s| {
            let v = field(s);
            *v = v.saturating_sub(step);
        });
    }));
    let plus = chip((key, 1usize), "+", true, p).on_click(cx.listener(move |this, _, _, cx| {
        this.edit(cx, |s| {
            let v = field(s);
            *v = v.saturating_add(step);
        });
    }));
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(minus)
        .child(
            div()
                .w(px(40.))
                .flex()
                .justify_center()
                .child(value.to_string()),
        )
        .child(plus)
}

pub(super) fn chip(
    id: impl Into<ElementId>,
    label: &str,
    selected: bool,
    p: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_lg()
        .border_1()
        .border_color(rgba(if selected { 0x80808066 } else { 0x00000000 }))
        .bg(rgba(if selected { 0x80808030 } else { 0x00000000 }))
        .text_color(rgb(if selected { p.text } else { p.muted_text }))
        .cursor_pointer()
        .hover(|style| style.bg(rgba(0x80808040)))
        .child(label.to_string())
}
