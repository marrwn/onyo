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
                // Out-of-range results are clamped by Settings::sanitize.
                this.edit(cx, |s| {
                    let v = field(s);
                    *v = v.saturating_add_signed(delta);
                });
            }))
        };
        let minus = button(0, "-", -step);
        let plus = button(1, "+", step);
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(minus)
            .child(
                div()
                    .w(px(44.))
                    .flex()
                    .justify_center()
                    .child(value.to_string()),
            )
            .child(plus)
    }

    /// Saves what was typed. Empty text keeps the old value.
    pub(super) fn commit(&mut self, cx: &mut Context<Self>, field: fn(&mut Settings) -> &mut u32) {
        if let Some((_, text)) = self.draft.take() {
            if let Ok(value) = text.parse() {
                self.edit(cx, |s| *field(s) = value);
            }
            cx.notify();
        }
    }

    /// A box to type a number in. Enter or clicking elsewhere saves it.
    pub(super) fn number_input(
        &self,
        cx: &mut Context<Self>,
        p: Palette,
        index: usize,
        value: u32,
        field: fn(&mut Settings) -> &mut u32,
    ) -> Div {
        let text = match &self.draft {
            Some((i, text)) if *i == index => text.clone(),
            _ => value.to_string(),
        };
        let input = div()
            .id(("number", index))
            .track_focus(&self.number_focus[index])
            .flex()
            .justify_center()
            .w(px(72.))
            .py_1()
            .rounded_lg()
            .border_1()
            .border_color(rgba(0x80808055))
            .bg(rgba(0x80808018))
            .cursor_text()
            .focus(|style| style.border_color(rgb(p.accent)))
            .child(text)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if key.modifiers.control || key.modifiers.platform {
                    return;
                }
                cx.stop_propagation();
                // Typing replaces the old number; backspace edits it.
                let typed = this
                    .draft
                    .as_ref()
                    .filter(|d| d.0 == index)
                    .map(|d| d.1.clone());
                match key.key.as_str() {
                    "enter" => this.commit(cx, field),
                    "escape" => this.draft = None,
                    "backspace" => {
                        let mut text = typed.unwrap_or_else(|| value.to_string());
                        text.pop();
                        this.draft = Some((index, text));
                    }
                    _ => {
                        let Some(c) = key.key_char.as_ref().and_then(|t| t.chars().next()) else {
                            return;
                        };
                        let mut text = typed.unwrap_or_default();
                        if c.is_ascii_digit() && text.len() < 3 {
                            text.push(c);
                            this.draft = Some((index, text));
                        }
                    }
                }
                cx.notify();
            }))
            .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                if this.draft.as_ref().is_some_and(|d| d.0 == index) {
                    this.commit(cx, field);
                }
            }));
        div().child(input)
    }
}
