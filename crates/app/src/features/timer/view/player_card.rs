use super::*;

impl TimerView {
    pub(super) fn music_card(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let text = rgb(p.text);
        let size = self.settings.read(cx).music_size;
        let k: f32 = [0.8, 1.0, 1.3][size];
        let button = |id: &'static str, name: &str| {
            div()
                .id(id)
                .p_1()
                .cursor_pointer()
                .hover(|s| s.opacity(0.7))
                .child(icon(name, 18. * k, text))
        };

        let cover = if let Some(path) = self
            .player
            .current
            .as_ref()
            .and_then(|c| c.artwork_path.as_ref())
        {
            div()
                .id("music-refresh")
                .flex()
                .flex_none()
                .size(px(72. * k))
                .rounded_lg()
                .overflow_hidden()
                .cursor_pointer()
                .child(
                    img(path.clone())
                        .size_full()
                        .rounded_lg()
                        .object_fit(ObjectFit::Cover),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.player.refresh();
                    cx.notify();
                }))
        } else {
            div()
                .id("music-refresh")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(72. * k))
                .rounded_lg()
                .bg(rgb(p.accent))
                .cursor_pointer()
                .child(icon("music", 30. * k, rgb(p.on_accent())))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.player.refresh();
                    cx.notify();
                }))
        };

        let controls = div()
            .flex()
            .gap_3()
            .child(
                button("music-prev", "back").on_click(cx.listener(|this, _, _, cx| {
                    this.player.step(-1);
                    cx.notify();
                })),
            )
            .child(
                button(
                    "music-play",
                    if self.player.is_playing() {
                        "pause"
                    } else {
                        "play"
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.player.toggle();
                    cx.notify();
                })),
            )
            .child(
                button("music-next", "skip").on_click(cx.listener(|this, _, _, cx| {
                    this.player.step(1);
                    cx.notify();
                })),
            );

        let app_label = self
            .player
            .current
            .as_ref()
            .map_or_else(|| "System Media".to_string(), |c| app_name(&c.app));

        div()
            .flex()
            .items_center()
            .gap_3()
            .p(px(12. * k))
            .child(cover)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_color(text)
                    .child(
                        div()
                            .w(px(174. * k))
                            .text_size(px(14. * k))
                            .truncate()
                            .child(self.player.title()),
                    )
                    .child(
                        div()
                            .w(px(174. * k))
                            .text_size(px(11. * k))
                            .opacity(0.75)
                            .truncate()
                            .child(app_label),
                    )
                    .child(controls),
            )
    }

    /// One card in its corner: the player, joined to the lyrics on the side
    /// facing the middle of the panel.
    pub(super) fn music_stack(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let (corner, size, show_lyrics, glass, dim) = {
            let model = self.settings.read(cx);
            (
                model.music_corner,
                model.music_size,
                model.music_lyrics,
                model.settings.ui.glass,
                model.settings.background.dim,
            )
        };
        let k: f32 = [0.8, 1.0, 1.3][size];
        // Same fill as the sidebar in app.rs.
        let alpha = if glass { 0xb0 } else { 0xff };
        let player = self.music_card(p, cx);
        let lyrics = (show_lyrics && self.lyrics_key.is_some()).then(|| self.lyrics_box(p, cx));
        let line = || div().h(px(1.)).mx(px(12. * k)).bg(rgba(0xffffff22));
        let card = div()
            .absolute()
            .flex()
            .flex_col()
            .w(px(300. * k))
            .rounded_xl()
            .border_1()
            .border_color(rgba(0xffffff30));
        // Glass on: crop the exact blurred wallpaper region behind the card
        // so `.rounded_xl()` clips all four corners cleanly inside the border.
        let panel_size = self.panel_size.get();
        let card_size = self.card_size.get();
        let (pw, ph) = (f32::from(panel_size.width), f32::from(panel_size.height));
        let (cw, ch) = (f32::from(card_size.width), f32::from(card_size.height));
        let cropped = if glass && pw > 0. && ph > 0. && cw > 0. && ch > 0. {
            if let (Some(frost_path), Some(frost_img)) = (&self.frost, &self.frost_img) {
                let key = (
                    frost_path.clone(),
                    pw.round() as u32,
                    ph.round() as u32,
                    cw.round() as u32,
                    ch.round() as u32,
                    corner,
                );
                let mut cache = self.frost_crop.borrow_mut();
                match cache.as_ref() {
                    Some((k, image)) if *k == key => Some(image.clone()),
                    _ => wallpaper::crop_card_bg(frost_img, pw, ph, cw, ch, corner).map(|crop| {
                        let image = Arc::new(RenderImage::new([image::Frame::new(crop)]));
                        *cache = Some((key, image.clone()));
                        image
                    }),
                }
            } else {
                None
            }
        } else {
            None
        };
        let card = match cropped {
            Some(cropped_img) => {
                let scrim = (p.surface << 8) | (dim * 255 / 100);
                card.child(
                    img(cropped_img)
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded_xl()
                        .object_fit(ObjectFit::Cover),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded_xl()
                        .bg(rgba(scrim)),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded_xl()
                        .bg(rgba((p.rail_bg << 8) | 0x80)),
                )
            }
            None => card.bg(rgba((p.rail_bg << 8) | alpha)),
        };
        let measure_size = self.card_size.clone();
        let entity_id = cx.entity_id();
        let card = card.child(
            canvas(
                move |bounds, _, cx| {
                    if measure_size.get() != bounds.size {
                        measure_size.set(bounds.size);
                        cx.notify(entity_id);
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        );
        let card = if corner % 2 == 0 {
            card.left_4()
        } else {
            card.right_4()
        };
        let joined = lyrics.is_some();
        if corner < 2 {
            card.top_4()
                .child(player)
                .children(joined.then(line))
                .children(lyrics)
        } else {
            card.bottom_4()
                .children(lyrics)
                .children(joined.then(line))
                .child(player)
        }
    }
}
