use super::*;

impl SettingsPage {
    pub(super) fn timer(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let t = &s.timer;
        let focus = self.number_input(cx, p, 0, t.focus_minutes, |s| &mut s.timer.focus_minutes);
        let short = self.number_input(cx, p, 1, t.short_break_minutes, |s| {
            &mut s.timer.short_break_minutes
        });
        let long = self.number_input(cx, p, 2, t.long_break_minutes, |s| {
            &mut s.timer.long_break_minutes
        });
        let cycle = self.number_input(cx, p, 3, t.sessions_per_cycle, |s| {
            &mut s.timer.sessions_per_cycle
        });
        let length = |title: &'static str, control: Div| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .p_2()
                .w(px(100.))
                .rounded_lg()
                .bg(rgba(0x80808020))
                .child(div().text_size(px(12.)).child(title))
                .child(control)
        };
        let lengths = group(
            "Lengths (minutes)",
            vec![
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .p_2()
                    .child(length("Focus", focus))
                    .child(length("Short break", short))
                    .child(length("Long break", long)),
                row(p, "Sessions", "Focus sessions before a long break.", cycle),
            ],
        );

        let auto = switch("auto-start", t.auto_start, p).on_click(cx.listener(|this, _, _, cx| {
            this.edit(cx, |s| s.timer.auto_start = !s.timer.auto_start);
        }));
        let sound = switch("chime", t.chime, p).on_click(cx.listener(|this, _, _, cx| {
            this.edit(cx, |s| s.timer.chime = !s.timer.chime);
        }));
        let goal = self.stepper(cx, p, "goal", t.daily_goal_minutes, 15, |s| {
            &mut s.timer.daily_goal_minutes
        });
        let behavior = group(
            "Behavior",
            vec![
                row(p, "Auto-start", "Begin the next phase by itself.", auto),
                row(p, "Chime", "Play a sound when a phase ends.", sound),
                row(p, "Daily goal", "Minutes of focus per day.", goal),
            ],
        );
        let shortcuts = group(
            "Shortcuts",
            vec![
                row(
                    p,
                    "Start or pause",
                    "On the timer page.",
                    div().child("Space"),
                ),
                row(p, "Skip phase", "On the timer page.", div().child("S")),
                row(p, "Reset phase", "On the timer page.", div().child("R")),
            ],
        );
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(lengths)
            .child(behavior)
            .child(self.music_options(cx, p))
            // The panel has its own Clock tab.
            .children(self.drawer.is_none().then(|| self.clock_section(cx, p, s)))
            .child(shortcuts)
    }

    pub(super) fn clock_section(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let clock = &s.clock;

        let mut styles = div().flex().flex_wrap().gap_2().p_2();
        for (i, style) in ClockStyle::ALL.into_iter().enumerate() {
            let preview = match style {
                ClockStyle::TabularDigital => div().text_size(px(24.)).child("25:00"),
                ClockStyle::DotMatrix => div().text_size(px(24.)).child("∷∷∷∷"),
                ClockStyle::MinimalPill => div()
                    .px_3()
                    .rounded_full()
                    .border_1()
                    .border_color(rgba(0x808080aa))
                    .child("25:00"),
                ClockStyle::ProgressRing => div()
                    .size(px(34.))
                    .rounded_full()
                    .border_4()
                    .border_color(rgb(p.accent)),
                ClockStyle::AnalogCompact => div()
                    .w(px(70.))
                    .h(px(6.))
                    .rounded_full()
                    .bg(rgba(0x80808055))
                    .child(div().w(px(44.)).h_full().rounded_full().bg(rgb(p.accent))),
            };
            styles = styles.child(
                card(
                    ("clock-style", i),
                    preview,
                    style.label(),
                    clock.style == style,
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(cx, |s| s.clock.apply(ClockCommand::SetClockStyle(style)));
                })),
            );
        }

        let mut sizes = div().flex().flex_wrap().gap_2().p_2();
        for (i, size) in ClockSize::ALL.into_iter().enumerate() {
            let preview = div()
                .font_weight(FontWeight::BOLD)
                .text_size(px(14. + 6. * i as f32))
                .child("25:00");
            sizes = sizes.child(
                card(
                    ("clock-size", i),
                    preview,
                    size.label(),
                    clock.size == size,
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(cx, |s| s.clock.apply(ClockCommand::SetClockSize(size)));
                })),
            );
        }

        // Built-in presets first, then the files in the fonts folder.
        let custom = s.ui.clock_family.clone();
        let mut fonts = div().flex().flex_wrap().gap_2().p_2();
        for (i, font) in ClockFont::ALL.into_iter().enumerate() {
            let selected = custom.is_empty() && clock.font == font;
            let mut preview = div().text_size(px(26.)).child("25:00");
            if let Some(family) = font.family() {
                preview = preview.font_family(family);
            }
            fonts = fonts.child(
                card(("clock-font", i), preview, font.label(), selected, p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.edit(cx, |s| {
                            s.ui.clock_family.clear();
                            s.clock.apply(ClockCommand::SetClockFont(font));
                        });
                    },
                )),
            );
        }
        for (i, name) in load_fonts(cx).iter().enumerate() {
            let preview = div()
                .font_family(name.clone())
                .text_size(px(26.))
                .child("25:00");
            let selected = &custom == name;
            let name = name.clone();
            fonts = fonts.child(
                card(("file-font", i), preview, &name.clone(), selected, p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let name = name.clone();
                        this.edit(cx, move |s| s.ui.clock_family = name);
                    },
                )),
            );
        }

        let progress_switch = switch("show-progress", s.ui.show_progress, p).on_click(cx.listener(
            |this, _, _, cx| {
                this.edit(cx, |s| s.ui.show_progress = !s.ui.show_progress);
            },
        ));

        let mut anchors = div().flex().flex_wrap().gap_1();
        for (i, anchor) in ClockAnchor::ALL.into_iter().enumerate() {
            let selected = clock.placement.anchor == anchor;
            anchors = anchors.child(
                chip(("clock-anchor", i), anchor.label(), selected, p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.edit(cx, |s| {
                            let mut next = s.clock.placement.clone();
                            next.anchor = anchor;
                            if anchor == ClockAnchor::TopCenter {
                                next.offset_y = 0;
                            }
                            s.clock.apply(ClockCommand::SetClockPlacement(next));
                        });
                    },
                )),
            );
        }

        let mut preview_text = div()
            .font_weight(FontWeight::BOLD)
            .text_size(px(32. * clock.effective_scale()))
            .child("25:00");
        if !s.ui.clock_family.is_empty() {
            preview_text = preview_text.font_family(s.ui.clock_family.clone());
        } else if let Some(family) = clock.font.family() {
            preview_text = preview_text.font_family(family);
        }
        let preview = div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .px_5()
            .py_3()
            .rounded_xl()
            .bg(rgb(0x050505))
            .text_color(rgb(0xffffff))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(0x9ca3af))
                    .child(format!(
                        "{} · {} · {}",
                        clock.style.label(),
                        clock.font.label(),
                        clock.placement.anchor.label()
                    )),
            )
            .child(preview_text);

        let offset_x = signed_stepper(cx, p, "clock-ox", clock.placement.offset_x, 8, |s| {
            &mut s.clock.placement.offset_x
        });
        let offset_y = signed_stepper(cx, p, "clock-oy", clock.placement.offset_y, 4, |s| {
            &mut s.clock.placement.offset_y
        });

        let reset_btn = chip("clock-reset", "Reset Clock Defaults", false, p).on_click(
            cx.listener(|this, _, _, cx| {
                this.edit(cx, |s| {
                    s.ui.clock_family.clear();
                    s.clock.apply(ClockCommand::ResetClockCustomization);
                });
            }),
        );

        group(
            "Clock",
            vec![
                div().p_4().child(preview),
                titled("Style", styles),
                row(
                    p,
                    "Progress bar",
                    "Show one under the clock.",
                    progress_switch,
                ),
                titled("Size", sizes),
                titled("Font", fonts),
                row(p, "Anchor", "Position inside the timer panel.", anchors),
                row(
                    p,
                    "Nudge X / Y",
                    "Offset in pixels inside the timer panel.",
                    div().flex().gap_3().child(offset_x).child(offset_y),
                ),
                row(
                    p,
                    "Defaults",
                    "Reset style, font, size, and position.",
                    reset_btn,
                ),
            ],
        )
    }
}
