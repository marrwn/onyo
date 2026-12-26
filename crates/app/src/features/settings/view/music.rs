use super::*;

impl SettingsPage {
    pub(super) fn music_options(&self, cx: &mut Context<Self>, p: Palette) -> Div {
        let (corner, size) = {
            let model = self.settings.read(cx);
            (model.music_corner, model.music_size)
        };
        const CORNERS: [&str; 4] = ["Top left", "Top right", "Bottom left", "Bottom right"];
        let model = self.settings.clone();
        let corners = Button::new("music-corner")
            .label(CORNERS[corner])
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                CORNERS
                    .into_iter()
                    .enumerate()
                    .fold(menu, |menu, (i, label)| {
                        let model = model.clone();
                        menu.item(PopupMenuItem::new(label).checked(corner == i).on_click(
                            move |_, _, cx| {
                                model.update(cx, |m, cx| m.set_music_card(i, m.music_size, cx));
                            },
                        ))
                    })
            });
        let visible = self.settings.read(cx).music_visible;
        let show = switch("music-visible", visible, p).on_click(cx.listener(|this, _, _, cx| {
            this.settings.update(cx, |m, cx| m.toggle_music_card(cx));
        }));
        let mut sizes = div().flex().gap_1();
        for (i, label) in ["Small", "Medium", "Large"].into_iter().enumerate() {
            sizes = sizes.child(chip(("music-size", i), label, size == i, p).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.settings
                        .update(cx, |m, cx| m.set_music_card(m.music_corner, i, cx));
                }),
            ));
        }
        let lyrics_on = self.settings.read(cx).music_lyrics;
        let lyrics =
            switch("music-lyrics", lyrics_on, p).on_click(cx.listener(|this, _, _, cx| {
                this.settings.update(cx, |m, cx| m.toggle_lyrics(cx));
            }));
        let model = self.settings.read(cx);
        let (chosen, glow_on) = (model.lyrics_provider, model.lyrics_glow);
        let found = model.lyrics_found.clone();
        let glow = switch("lyrics-glow", glow_on, p).on_click(cx.listener(|this, _, _, cx| {
            this.settings.update(cx, |m, cx| m.toggle_glow(cx));
        }));
        let mut providers = div().flex().flex_col().gap_1().p_2();
        let names = std::iter::once("Auto").chain(crate::features::music::lyrics::PROVIDERS);
        for (i, name) in names.enumerate() {
            // What this provider has for the song that is playing.
            let badge = i.checked_sub(1).and_then(|n| found.get(n)).map(|&kind| {
                div()
                    .px_3()
                    .rounded_full()
                    .bg(rgba(0x80808040))
                    .text_size(px(12.))
                    .child(kind)
            });
            providers = providers.child(
                div()
                    .id(("provider", i))
                    .flex()
                    .justify_between()
                    .items_center()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .cursor_pointer()
                    .bg(rgba(if chosen == i { 0x80808030 } else { 0x00000000 }))
                    .hover(|s| s.bg(rgba(0x80808040)))
                    .child(name)
                    .children(badge)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings
                            .update(cx, |m, cx| m.set_lyrics_provider(i, cx));
                    })),
            );
        }
        group(
            "Music card",
            vec![
                row(p, "Show", "On the timer page.", show),
                row(p, "Lyrics", "Looked up online.", lyrics),
                row(p, "Lyrics glow", "A soft light around sung words.", glow),
                titled("Lyrics provider", providers),
                row(p, "Position", "Corner of the timer panel.", corners),
                row(p, "Size", "How big the card is.", sizes),
            ],
        )
    }
}
