use super::*;

struct GradientPreset {
    id: &'static str,
    name: &'static str,
    #[allow(dead_code)]
    category: &'static str,
    from: u32,
    to: u32,
}

const GRADIENTS: &[GradientPreset] = &[
    GradientPreset {
        id: "thermal",
        name: "Thermal",
        category: "Gradients",
        from: 0xf97316,
        to: 0xa855f7,
    },
    GradientPreset {
        id: "cotton",
        name: "Cotton",
        category: "Gradients",
        from: 0xf9a8d4,
        to: 0xa5b4fc,
    },
    GradientPreset {
        id: "autumn",
        name: "Autumn",
        category: "Gradients",
        from: 0xf59e0b,
        to: 0x7c2d12,
    },
    GradientPreset {
        id: "mint",
        name: "Mint",
        category: "Gradients",
        from: 0x6ee7b7,
        to: 0x0ea5e9,
    },
    GradientPreset {
        id: "sunset",
        name: "Sunset",
        category: "Gradients",
        from: 0xfb7185,
        to: 0xfbbf24,
    },
    GradientPreset {
        id: "aurora",
        name: "Aurora",
        category: "Nature",
        from: 0x34d399,
        to: 0x6366f1,
    },
    GradientPreset {
        id: "ocean",
        name: "Ocean",
        category: "Nature",
        from: 0x0ea5e9,
        to: 0x1e3a8a,
    },
    GradientPreset {
        id: "forest",
        name: "Forest",
        category: "Nature",
        from: 0x166534,
        to: 0x4ade80,
    },
    GradientPreset {
        id: "neon",
        name: "Neon",
        category: "Urban",
        from: 0xf0abfc,
        to: 0x22d3ee,
    },
    GradientPreset {
        id: "dust",
        name: "Dust",
        category: "Abstract",
        from: 0xd6d3d1,
        to: 0x57534e,
    },
];

impl SettingsPage {
    pub(super) fn look(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let mut modes = h_flex().gap_1();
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

        v_flex()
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

    pub(super) fn choose_image(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let Some(file) = rfd::AsyncFileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
                .await
            else {
                return;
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

        let mut library = h_flex().flex_wrap().gap_3();
        for preset in GRADIENTS {
            let selected = bg.kind == BackgroundKind::Gradient
                && bg.gradient_from.as_deref() == Some(&format!("#{:06x}", preset.from))
                && bg.gradient_to.as_deref() == Some(&format!("#{:06x}", preset.to));
            let from_hex = format!("#{:06x}", preset.from);
            let to_hex = format!("#{:06x}", preset.to);

            let mut preview = h_flex().w_full().h(px(64.)).rounded_lg().overflow_hidden();
            for i in 0..20 {
                let t = i as f32 / 19.0;
                let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u32;
                let r = lerp((preset.from >> 16) as u8, (preset.to >> 16) as u8);
                let g = lerp(
                    ((preset.from >> 8) & 0xff) as u8,
                    ((preset.to >> 8) & 0xff) as u8,
                );
                let b = lerp((preset.from & 0xff) as u8, (preset.to & 0xff) as u8);
                preview = preview.child(div().flex_1().h_full().bg(rgb((r << 16) | (g << 8) | b)));
            }

            let from_clone = from_hex.clone();
            let to_clone = to_hex.clone();
            let card = v_flex()
                .id(preset.id)
                .gap_2()
                .w(px(150.))
                .p_2()
                .rounded_lg()
                .border_2()
                .border_color(if selected {
                    rgb(p.text)
                } else {
                    rgba(0x00000000)
                })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let from_hex = from_clone.clone();
                    let to_hex = to_clone.clone();
                    this.edit(cx, move |s| {
                        s.background.kind = BackgroundKind::Gradient;
                        s.background.gradient_from = Some(from_hex);
                        s.background.gradient_to = Some(to_hex);
                        s.background.image_path = None;
                    });
                }))
                .child(preview)
                .child(
                    Label::new(preset.name)
                        .text_size(px(12.))
                        .text_color(rgb(if selected { p.text } else { p.muted_text })),
                );
            library = library.child(card);
        }

        v_flex()
            .gap_6()
            .child(group(
                "Wallpaper",
                vec![
                    row(
                        p,
                        "Image",
                        status,
                        h_flex().gap_2().child(choose).child(remove),
                    ),
                    row(p, "Dim", "Higher is easier to read.", dim),
                    row(p, "Blur", "Softens the picture.", blur),
                ],
            ))
            .child(group("Theme library", vec![h_flex().p_4().child(library)]))
    }
}
