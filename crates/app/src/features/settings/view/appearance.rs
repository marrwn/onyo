use super::*;

impl SettingsPage {
    pub(super) fn look(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let mut modes = div().flex().gap_1();
        for (i, (label, mode)) in [
            ("Light", Mode::Light),
            ("Dark", Mode::Dark),
            ("System", Mode::System),
        ]
        .into_iter()
        .enumerate()
        {
            modes =
                modes.child(chip(("mode", i), label, s.ui.mode == mode, p).on_click(
                    cx.listener(move |this, _, _, cx| this.edit(cx, |s| s.ui.mode = mode)),
                ));
        }
        let current_font = s.ui.font.clone();
        let font_label = if current_font.is_empty() {
            "System Default".to_string()
        } else {
            current_font.clone()
        };
        let extra_fonts = load_fonts(cx);
        let settings_entity = self.settings.clone();
        let fonts = Button::new("app-font-menu")
            .label(font_label)
            .dropdown_menu(move |mut menu, _, _| {
                let choices: Vec<(String, String)> = [
                    ("System Default".to_string(), String::new()),
                    ("Mono (Consolas)".to_string(), "Consolas".to_string()),
                    ("Serif (Georgia)".to_string(), "Georgia".to_string()),
                ]
                .into_iter()
                .chain(extra_fonts.iter().map(|f| (f.clone(), f.clone())))
                .collect();
                for (label, value) in choices {
                    let settings = settings_entity.clone();
                    let checked = current_font == value;
                    menu = menu.item(PopupMenuItem::new(label).checked(checked).on_click(
                        move |_, _, cx| {
                            let font = value.clone();
                            settings.update(cx, |m, cx| m.edit(cx, move |s| s.ui.font = font));
                        },
                    ));
                }
                menu
            });
        let adaptive = switch("wallpaper-colors", s.ui.wallpaper_colors, p).on_click(cx.listener(
            |this, _, _, cx| this.edit(cx, |s| s.ui.wallpaper_colors = !s.ui.wallpaper_colors),
        ));
        let glass = switch("glass", s.ui.glass, p)
            .on_click(cx.listener(|this, _, _, cx| this.edit(cx, |s| s.ui.glass = !s.ui.glass)));
        let shown = switch("sidebar-shown", !s.ui.sidebar_collapsed, p).on_click(cx.listener(
            |this, _, _, cx| this.edit(cx, |s| s.ui.sidebar_collapsed = !s.ui.sidebar_collapsed),
        ));
        let size = self.stepper(cx, p, "size", s.ui.font_size, 1, |s| &mut s.ui.font_size);

        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(group(
                "Appearance",
                vec![
                    row(p, "Mode", "System follows Windows.", modes),
                    row(
                        p,
                        "Wallpaper colors",
                        "Tint the app with your wallpaper's main color.",
                        adaptive,
                    ),
                ],
            ))
            .child(group(
                "Window",
                vec![
                    row(p, "Glassy sidebar", "Off, the sidebar is solid.", glass),
                    row(p, "Show sidebar", "Also on the title bar button.", shown),
                ],
            ))
            .child(group(
                "Interface",
                vec![
                    row(p, "Font", "Used across the app.", fonts),
                    row(p, "Size", "Text size from 12 to 20.", size),
                ],
            ))
    }

    pub(super) fn appearance(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let a = &s.appearance;

        let mut presets = div().flex().flex_wrap().gap_3();
        for (i, preset) in ThemePreset::ALL.into_iter().enumerate() {
            let selected = a.active_custom.is_none() && a.theme == preset;
            presets = presets.child(
                theme_card(
                    ("preset", i),
                    preset.label(),
                    preset.palette(),
                    selected,
                    p.accent,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.confirm_delete = false;
                    this.edit(cx, |s| {
                        s.appearance.select_preset(preset);
                        s.ui.wallpaper_colors = false;
                        s.ui.mode = mode_of(preset.palette());
                    });
                })),
            );
        }

        let mut mine = div().flex().flex_wrap().gap_3();
        for theme in &a.custom_themes {
            let id = theme.id;
            let mode = mode_of(theme.palette());
            let selected = a.active_custom == Some(id);
            mine = mine.child(
                theme_card(
                    ("custom", id as usize),
                    &theme.name,
                    theme.palette(),
                    selected,
                    p.accent,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.confirm_delete = false;
                    this.edit(cx, |s| {
                        s.appearance.select_custom(id);
                        s.ui.wallpaper_colors = false;
                        s.ui.mode = mode;
                    });
                })),
            );
        }

        let fork =
            chip("fork", "Fork current theme", false, p).on_click(cx.listener(|this, _, _, cx| {
                this.confirm_delete = false;
                this.edit(cx, |s| {
                    s.appearance.fork_current();
                });
            }));

        let mut body = column()
            .child(heading("Themes", p))
            .child(presets)
            .child(heading("My themes", p))
            .child(mine)
            .child(div().flex().child(fork));

        if a.active_custom.is_none() {
            return body.child(heading(
                "Presets are fixed. Fork one to change its colors.",
                p,
            ));
        }

        let mut roles = div().flex().flex_wrap().gap_2();
        for (i, role) in ColorRole::ALL.into_iter().enumerate() {
            roles = roles.child(
                chip(("role", i), role.label(), self.role == role, p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.role = role;
                        cx.notify();
                    },
                )),
            );
        }

        let role = self.role;
        let current = role_of(p, role);
        let adjust = |cx: &mut Context<Self>, id: &'static str, label: &str, percent: i32| {
            chip(id, label, false, p).on_click(cx.listener(move |this, _, _, cx| {
                this.edit(cx, |s| s.appearance.shade_color(role, percent));
            }))
        };

        let mut grid = div().flex().flex_col().gap_1();
        for (r, row) in color_grid().into_iter().enumerate() {
            let mut line = div().flex().gap_1();
            for (c, color) in row.into_iter().enumerate() {
                line = line.child(
                    div()
                        .id(("swatch", r * 100 + c))
                        .size(px(22.))
                        .rounded_md()
                        .bg(rgb(color))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit(cx, |s| s.appearance.set_color(role, color));
                        })),
                );
            }
            grid = grid.child(line);
        }

        let delete_label = if self.confirm_delete {
            "Click again to delete"
        } else {
            "Delete this theme"
        };

        body = body
            .child(heading("Edit colors", p))
            .child(roles)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .size(px(28.))
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(p.text))
                            .bg(rgb(current)),
                    )
                    .child(format!("#{current:06x}"))
                    .child(adjust(cx, "darker", "Darker", -8))
                    .child(adjust(cx, "lighter", "Lighter", 8)),
            )
            .child(grid);

        if contrast_ratio(p.text, p.surface) < 4.5 {
            body = body.child("Heads up: the text color is hard to read on the panel color.");
        }

        body.child(div().flex().child(
            chip("delete", delete_label, self.confirm_delete, p).on_click(cx.listener(
                |this, _, _, cx| {
                    if this.confirm_delete {
                        this.edit(cx, |s| s.appearance.delete_active());
                    }
                    this.confirm_delete = !this.confirm_delete;
                    cx.notify();
                },
            )),
        ))
    }

    pub(super) fn choose_image(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let Some(file) = rfd::AsyncFileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
                .await
            else {
                return; // cancelled
            };
            let imported = wallpaper::import(file.path());
            this.update(cx, |page, cx| {
                match imported {
                    Ok(path) => {
                        page.message = None;
                        let path = path.to_string_lossy().into_owned();
                        page.edit(cx, move |s| {
                            s.background.kind = BackgroundKind::Image;
                            s.background.image_path = Some(path);
                        });
                    }
                    Err(e) => page.message = Some(format!("Could not use that image: {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn background(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let bg = &s.background;
        let has_image = bg.kind == BackgroundKind::Image && bg.image_path.is_some();
        let status = match &bg.image_path {
            _ if self.message.is_some() => self.message.clone().unwrap_or_default(),
            Some(path) if has_image && Path::new(path).exists() => "Wallpaper is on.".into(),
            Some(_) if has_image => "The image file is missing. Choose another.".into(),
            _ => "No wallpaper.".into(),
        };
        let choose = chip("choose", "Choose Image...", true, p)
            .on_click(cx.listener(|this, _, _, cx| this.choose_image(cx)));
        let remove = chip("remove", "Remove", false, p).on_click(cx.listener(|this, _, _, cx| {
            this.edit(cx, |s| {
                s.background.kind = BackgroundKind::Solid;
                s.background.image_path = None;
            });
        }));
        let dim = self.stepper(cx, p, "dim", bg.dim, 5, |s| &mut s.background.dim);
        let blur = self.stepper(cx, p, "blur", bg.blur, 4, |s| &mut s.background.blur);
        group(
            "Wallpaper",
            vec![
                row(
                    p,
                    "Image",
                    status,
                    div().flex().gap_2().child(choose).child(remove),
                ),
                row(p, "Dim", "Higher is easier to read.", dim),
                row(p, "Blur", "Softens the picture.", blur),
            ],
        )
    }
}
