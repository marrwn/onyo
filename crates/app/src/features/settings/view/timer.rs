use super::*;
use studyroom_core::{
    AlertSound, ClockAnchor, ClockCommand, ClockFont, ClockSize, TallyStyle, TimerMode,
};

impl SettingsPage {
    pub(super) fn timer(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let t = &s.timer;

        let mode_button = {
            let settings = self.settings.clone();
            let current = t.mode;
            Button::new("timer-mode")
                .label(current.label())
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    TimerMode::ALL.into_iter().fold(menu, |menu, mode| {
                        let settings = settings.clone();
                        menu.item(
                            PopupMenuItem::new(mode.label())
                                .checked(current == mode)
                                .on_click(move |_, _, cx| {
                                    settings.update(cx, |m, cx| {
                                        m.edit(cx, |s| {
                                            s.timer.mode = mode;
                                            s.timer.apply_mode_defaults();
                                        });
                                    });
                                }),
                        )
                    })
                })
        };

        let length = |title: &'static str, control: Div| {
            v_flex()
                .items_start()
                .gap_1()
                .child(
                    Label::new(title)
                        .text_size(px(13.))
                        .font_weight(FontWeight::BOLD),
                )
                .child(control)
        };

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

        let lengths = group(
            "Timer",
            vec![
                row(p, "Mode", "Choose how the timer behaves.", mode_button),
                h_flex()
                    .gap_4()
                    .px_5()
                    .py_4()
                    .child(length("Focus", focus))
                    .child(length("Short break", short))
                    .child(length("Long break", long)),
                row(p, "Sessions", "Focus sessions before a long break.", cycle),
            ],
        );

        let auto = switch("auto-start", t.auto_start, p).on_click(cx.listener(|this, _, _, cx| {
            this.edit(cx, |s| s.timer.auto_start = !s.timer.auto_start);
        }));
        let celebrate =
            switch("celebrate", t.celebrate, p).on_click(cx.listener(|this, _, _, cx| {
                this.edit(cx, |s| s.timer.celebrate = !s.timer.celebrate);
            }));
        let notification =
            switch("notification", t.notification, p).on_click(cx.listener(|this, _, _, cx| {
                this.edit(cx, |s| s.timer.notification = !s.timer.notification);
            }));

        let alert_sound = {
            let settings = self.settings.clone();
            let current = t.alert_sound;
            Button::new("alert-sound")
                .label(current.label())
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    AlertSound::ALL.into_iter().fold(menu, |menu, sound| {
                        let settings = settings.clone();
                        menu.item(
                            PopupMenuItem::new(sound.label())
                                .checked(current == sound)
                                .on_click(move |_, _, cx| {
                                    settings.update(cx, |m, cx| {
                                        m.edit(cx, |s| s.timer.alert_sound = sound)
                                    });
                                }),
                        )
                    })
                })
        };

        let vol = t.volume as f32 / 100.0;
        let volume = h_flex()
            .items_center()
            .gap_3()
            .child(
                h_flex()
                    .w(px(160.))
                    .h(px(6.))
                    .rounded_full()
                    .bg(rgba(0x80808055))
                    .child(
                        h_flex()
                            .h_full()
                            .rounded_full()
                            .bg(rgb(p.accent))
                            .w(relative(vol)),
                    ),
            )
            .child(Label::new(format!("{}%", t.volume)).text_size(px(12.)));

        let behavior = group(
            "When a timer ends",
            vec![
                row(
                    p,
                    "Auto-start",
                    "Goes straight into the next focus or break.",
                    auto,
                ),
                row(
                    p,
                    "Celebrate",
                    "Shows confetti and today's focus total.",
                    celebrate,
                ),
                row(
                    p,
                    "Notification",
                    "Shows a browser notification.",
                    notification,
                ),
                row(p, "Alert sound", "Played when a phase ends.", alert_sound),
                row(p, "Volume", "How loud the alert is.", volume),
            ],
        );

        let streak =
            switch("show-streak", t.show_streak, p).on_click(cx.listener(|this, _, _, cx| {
                this.edit(cx, |s| s.timer.show_streak = !s.timer.show_streak);
            }));
        let pip = switch("show-pip", t.show_pip_task, p).on_click(cx.listener(|this, _, _, cx| {
            this.edit(cx, |s| s.timer.show_pip_task = !s.timer.show_pip_task);
        }));
        let dashboard = group(
            "Dashboard",
            vec![
                row(
                    p,
                    "Show streak counter",
                    "Days in a row with focus.",
                    streak,
                ),
                row(
                    p,
                    "Show task in picture-in-picture",
                    "Keep the current task visible.",
                    pip,
                ),
            ],
        );

        let tally_button = {
            let settings = self.settings.clone();
            let current = t.tally_style;
            Button::new("tally-style")
                .label(format!("Selected: {}", current.label()))
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    TallyStyle::ALL.into_iter().fold(menu, |menu, style| {
                        let settings = settings.clone();
                        menu.item(
                            PopupMenuItem::new(style.label())
                                .checked(current == style)
                                .on_click(move |_, _, cx| {
                                    settings.update(cx, |m, cx| {
                                        m.edit(cx, |s| s.timer.tally_style = style)
                                    });
                                }),
                        )
                    })
                })
        };
        let tallies = group(
            "Timer tallies",
            vec![row(
                p,
                "Tally style",
                "One tally per finished focus timer.",
                tally_button,
            )],
        );

        let goal = self.stepper(cx, p, "goal", t.daily_goal_minutes, 15, |s| {
            &mut s.timer.daily_goal_minutes
        });

        v_flex()
            .gap_6()
            .child(lengths)
            .child(behavior)
            .child(dashboard)
            .child(tallies)
            .child(group(
                "Goals",
                vec![row(p, "Daily goal", "Minutes of focus per day.", goal)],
            ))
            .child(self.music_options(cx, p))
            .children(self.drawer.is_none().then(|| self.clock_section(cx, p, s)))
            .child(self.shortcuts(p))
    }

    fn shortcuts(&self, p: Palette) -> Div {
        group(
            "Shortcuts",
            vec![
                row(
                    p,
                    "Start or pause",
                    "On the timer page.",
                    Label::new("Space"),
                ),
                row(p, "Skip phase", "On the timer page.", Label::new("S")),
                row(p, "Reset phase", "On the timer page.", Label::new("R")),
            ],
        )
    }

    pub(super) fn clock_section(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let clock = &s.clock;

        let mut hour_modes = h_flex().gap_1();
        for (i, (label, use_24h)) in [("12-hour", false), ("24-hour", true)]
            .into_iter()
            .enumerate()
        {
            hour_modes = hour_modes.child(
                chip(("hour-mode", i), label, clock.use_24h == use_24h, p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.edit(cx, |s| s.clock.use_24h = use_24h);
                    },
                )),
            );
        }

        let mut sizes = h_flex().flex_wrap().gap_2().p_2();
        for (i, size) in ClockSize::ALL.into_iter().enumerate() {
            let preview = Label::new("25:00")
                .font_weight(FontWeight::BOLD)
                .text_size(px(14. + 6. * i as f32));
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

        let show_seconds = switch("show-seconds", clock.show_seconds, p).on_click(cx.listener(
            |this, _, _, cx| {
                this.edit(cx, |s| s.clock.show_seconds = !s.clock.show_seconds);
            },
        ));

        let display = group(
            "Display",
            vec![
                row(p, "Time format", "12-hour or 24-hour display.", hour_modes),
                titled("Size", sizes),
                row(
                    p,
                    "Show seconds",
                    "Add seconds to the display.",
                    show_seconds,
                ),
            ],
        );

        let show_greeting = switch("show-greeting", clock.show_greeting, p).on_click(cx.listener(
            |this, _, _, cx| {
                this.edit(cx, |s| s.clock.show_greeting = !s.clock.show_greeting);
            },
        ));
        let dynamic_greeting = switch("dynamic-greeting", clock.dynamic_greeting, p).on_click(
            cx.listener(|this, _, _, cx| {
                this.edit(cx, |s| s.clock.dynamic_greeting = !s.clock.dynamic_greeting);
            }),
        );
        let greeting = group(
            "Greeting",
            vec![
                row(
                    p,
                    "Show greeting",
                    "The line under the clock on Home.",
                    show_greeting,
                ),
                row(
                    p,
                    "Dynamic greetings",
                    "A new greeting each morning, afternoon and evening.",
                    dynamic_greeting,
                ),
            ],
        );

        let custom = s.ui.clock_family.clone();
        let mut fonts = h_flex().flex_wrap().gap_2().p_2();
        for (i, font) in ClockFont::ALL.into_iter().enumerate() {
            let selected = custom.is_empty() && clock.font == font;
            let mut preview = Label::new("2:24").text_size(px(26.));
            if let Some(family) = font.family() {
                preview = preview.font_family(family);
            }
            if font.is_bold() {
                preview = preview.font_weight(FontWeight::BOLD);
            }
            if font.is_italic() {
                preview = preview.italic();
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

        let mut preview_text = Label::new("25:00")
            .font_weight(FontWeight::BOLD)
            .text_size(px(32. * clock.effective_scale()));
        if !s.ui.clock_family.is_empty() {
            preview_text = preview_text.font_family(s.ui.clock_family.clone());
        } else if let Some(family) = clock.font.family() {
            preview_text = preview_text.font_family(family);
        }
        let preview = h_flex()
            .items_center()
            .justify_between()
            .w_full()
            .px_5()
            .py_3()
            .rounded_xl()
            .bg(rgb(0x050505))
            .text_color(rgb(0xffffff))
            .child(
                Label::new(format!(
                    "{} · {} · {}",
                    clock.style.label(),
                    clock.font.label(),
                    clock.placement.anchor.label()
                ))
                .text_size(px(12.))
                .text_color(rgb(0x9ca3af)),
            )
            .child(preview_text);

        let progress_switch = switch("show-progress", s.ui.show_progress, p).on_click(cx.listener(
            |this, _, _, cx| {
                this.edit(cx, |s| s.ui.show_progress = !s.ui.show_progress);
            },
        ));

        let mut anchors = h_flex().flex_wrap().gap_1();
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

        v_flex().gap_6().child(display).child(greeting).child(group(
            "Clock",
            vec![
                h_flex().p_4().child(preview),
                row(
                    p,
                    "Progress bar",
                    "Show one under the clock.",
                    progress_switch,
                ),
                titled("Font", fonts),
                row(p, "Anchor", "Position inside the timer panel.", anchors),
                row(
                    p,
                    "Nudge X / Y",
                    "Offset in pixels inside the timer panel.",
                    h_flex().gap_3().child(offset_x).child(offset_y),
                ),
                row(
                    p,
                    "Defaults",
                    "Reset style, font, size, and position.",
                    reset_btn,
                ),
            ],
        ))
    }
}
