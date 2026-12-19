//! The Settings page. Slice 1: a placeholder that still hosts the temporary
//! theme button. Slice 2 replaces this with the real sections.

use gpui_kit::*;

use crate::model::SettingsModel;
use crate::ui::pill;

pub struct SettingsPage {
    settings: Entity<SettingsModel>,
}

impl SettingsPage {
    pub fn new(settings: Entity<SettingsModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        Self { settings }
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (p, theme_label) = {
            let model = self.settings.read(cx);
            (
                model.palette(),
                format!("Theme: {}", model.settings.appearance.theme.label()),
            )
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .m_2()
            .p_8()
            .gap_4()
            .rounded_xl()
            .border_4()
            .border_color(rgb(p.panel_border))
            .bg(rgb(p.surface))
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child("Settings"),
            )
            .child(
                div()
                    .text_color(rgb(p.muted_text))
                    .child("More options are coming here (timer lengths, colors, fonts, wallpaper)."),
            )
            .child(
                div().flex().child(
                    pill("theme", &theme_label, rgb(p.accent), rgb(p.on_accent())).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.settings.update(cx, |model, cx| model.cycle_theme(cx));
                        }),
                    ),
                ),
            )
    }
}
