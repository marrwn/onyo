use super::*;

pub(super) fn column() -> Div {
    v_flex().gap_3()
}

pub(super) fn titled(title: &'static str, grid: Div) -> Div {
    v_flex().pt_3().child(Label::new(title).px_3()).child(grid)
}

pub(super) fn card(
    id: impl Into<ElementId>,
    preview: impl IntoElement,
    label: &str,
    selected: bool,
    p: Palette,
) -> Stateful<Div> {
    v_flex()
        .id(id)
        .items_center()
        .gap_1()
        .w(px(112.))
        .cursor_pointer()
        .hover(|s| s.opacity(0.8))
        .child(
            h_flex()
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
            h_flex().w_full().justify_center().child(
                Label::new(label.to_string())
                    .text_size(px(12.))
                    .text_color(rgb(if selected { p.text } else { p.muted_text })),
            ),
        )
}

pub(super) fn group(title: &'static str, rows: Vec<Div>) -> Div {
    let mut card = v_flex()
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
    v_flex()
        .flex_none()
        .gap_3()
        .child(Label::new(title).font_weight(FontWeight::BOLD))
        .child(card)
}

pub(super) fn row(
    p: Palette,
    title: &'static str,
    about: impl Into<SharedString>,
    control: impl IntoElement,
) -> Div {
    h_flex()
        .items_center()
        .flex_wrap()
        .justify_between()
        .gap_4()
        .px_5()
        .py_4()
        .child(
            v_flex()
                .flex_1()
                .min_w(px(200.))
                .gap_1()
                .child(Label::new(title))
                .child(Label::new(about).text_color(rgb(p.muted_text))),
        )
        .child(h_flex().flex_none().max_w_full().child(control))
}

pub(super) fn switch(id: &'static str, on: bool, p: Palette) -> Stateful<Div> {
    let knob = div()
        .size(px(18.))
        .rounded_full()
        .bg(rgb(if on { p.surface } else { p.text }));
    let track = h_flex()
        .id(id)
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
    h_flex()
        .items_center()
        .gap_1()
        .child(minus)
        .child(
            h_flex()
                .w(px(40.))
                .justify_center()
                .child(Label::new(value.to_string())),
        )
        .child(plus)
}

pub(super) fn chip(id: impl Into<ElementId>, label: &str, selected: bool, _p: Palette) -> Button {
    let b = Button::new(id).label(label);
    if selected {
        b.primary()
    } else {
        b.outline()
    }
}
