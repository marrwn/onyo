use super::*;

impl TimerView {
    /// The result to show: the picked provider's, or the best one.
    pub(super) fn chosen<'a>(&'a self, cx: &App) -> Option<&'a Lyrics> {
        let all = self.lyrics.as_ref()?;
        match self.settings.read(cx).lyrics_provider {
            // `rev`, so that an earlier provider wins a tie.
            0 => all.iter().rev().max_by_key(|l| l.rank()),
            n => all.get(n - 1),
        }
    }

    /// Looks up lyrics for a new track and follows the sung word.
    pub(super) fn update_lyrics(&mut self, cx: &mut Context<Self>) {
        let model = self.settings.read(cx);
        let wanted = model.music_visible && model.music_lyrics;
        let track = self
            .player
            .current
            .as_ref()
            .filter(|c| wanted && !c.title.is_empty())
            .map(|c| (c.title.clone(), c.artist.clone(), c.duration_ms));
        let key = track.as_ref().map(|t| (t.0.clone(), t.1.clone()));

        if key != self.lyrics_key {
            self.lyrics_key = key.clone();
            self.lyrics = None;
            self.sung = None;
            self.settings.update(cx, |model, cx| {
                model.lyrics_found.clear();
                cx.notify();
            });
            if let Some((title, artist, duration)) = track {
                let job = cx
                    .background_executor()
                    .spawn(async move { lyrics::fetch_all(&title, &artist, duration) });
                cx.spawn(async move |this, cx| {
                    let result = job.await;
                    this.update(cx, |view, cx| {
                        // The track may have changed while we waited.
                        if view.lyrics_key == key {
                            let found: Vec<_> = result.iter().map(Lyrics::kind).collect();
                            view.lyrics = Some(result);
                            view.settings.update(cx, |model, cx| {
                                model.lyrics_found = found;
                                cx.notify();
                            });
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .detach();
            }
            cx.notify();
        }

        let position = self.player.position_ms();
        let sung = self.chosen(cx).and_then(|l| l.at(position));
        if sung != self.sung {
            self.sung = sung;
            cx.notify();
        }
    }

    pub(super) fn lyrics_box(&self, p: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let k: f32 = [0.8, 1.0, 1.3][self.settings.read(cx).music_size];
        // A fixed height, so the card does not jump from line to line.
        let panel = div()
            .id("lyrics")
            .flex()
            .flex_col()
            .min_h(px(80. * k))
            .px(px(16. * k))
            .py(px(12. * k))
            .text_color(rgb(p.text));
        let note = |text: &'static str| {
            div()
                .text_size(px(14. * k))
                .text_color(rgb(p.muted_text))
                .child(text)
        };

        let glow = self.settings.read(cx).lyrics_glow;
        match self.chosen(cx) {
            None => panel
                .justify_center()
                .items_center()
                .child(note("Looking for lyrics...")),
            Some(Lyrics::None) => panel
                .justify_center()
                .items_center()
                .child(note("No lyrics found.")),
            Some(Lyrics::Plain(text)) => panel
                .h(px(160. * k))
                .overflow_y_scroll()
                .gap_1()
                .text_size(px(15. * k))
                .children(
                    text.lines()
                        .map(|line| div().flex_none().child(line.to_string())),
                ),
            Some(Lyrics::Synced(lines, _)) => {
                let now = self.player.position_ms();
                let current = self.chosen(cx).and_then(|l| l.at(now));
                let current = current.map_or(0, |s| s.0);
                // Only the line being sung.
                let shown = lines
                    .get(current)
                    .map(|line| lyric_line(line, current, now, k, glow, p));
                // Each new line glides up into place.
                let column = div()
                    .relative()
                    .flex()
                    .flex_col()
                    .children(shown)
                    .with_animation(
                        ("glide", current),
                        Animation::new(Duration::from_millis(950)).with_easing(ease_in_out),
                        move |el, t| el.top(px(16. * k * (1. - t))),
                    );
                panel.justify_center().overflow_hidden().child(column)
            }
        }
    }
}
