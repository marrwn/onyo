use super::*;

impl SettingsPage {
    pub(super) fn stepper(
        &self,
        cx: &mut Context<Self>,
        p: Palette,
        key: &'static str,
        value: u32,
        step: i32,
        field: fn(&mut Settings) -> &mut u32,
    ) -> Div {
        let button = |index: usize, text: &'static str, delta: i32| {
            chip((key, index), text, true, p).on_click(cx.listener(move |this, _, _, cx| {
                this.edit(cx, |s| {
                    let v = field(s);
                    *v = v.saturating_add_signed(delta);
                });
            }))
        };
        let minus = button(0, "-", -step);
        let plus = button(1, "+", step);
        h_flex()
            .items_center()
            .gap_2()
            .child(minus)
            .child(
                h_flex()
                    .w(px(44.))
                    .justify_center()
                    .child(Label::new(value.to_string())),
            )
            .child(plus)
    }

    pub(super) fn number_input(
        &self,
        _cx: &mut Context<Self>,
        _p: Palette,
        index: usize,
        _value: u32,
        _field: fn(&mut Settings) -> &mut u32,
    ) -> Div {
        h_flex()
            .items_center()
            .gap_2()
            .w(px(110.))
            .child(Input::new(&self.number_inputs[index]))
            .child(
                Label::new("mins")
                    .text_size(px(12.))
                    .text_color(rgba(0x9ca3af)),
            )
    }
}
