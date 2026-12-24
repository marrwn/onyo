//! The Settings page. Controls are built from plain divs so they follow our
//! palette. Every change goes through `SettingsModel::edit`.

use std::path::Path;

use gpui_kit::*;
use studyroom_core::{
    color_grid, contrast_ratio, role_of, BackgroundKind, ColorRole, Palette, Settings, ThemePreset,
};

use crate::fonts;
use crate::model::SettingsModel;
use crate::wallpaper;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Appearance,
    Background,
    Timer,
    Interface,
}

pub struct SettingsPage {
    settings: Entity<SettingsModel>,
    section: Section,
    /// Which color of the custom theme the picker edits.
    role: ColorRole,
    /// Destructive actions need a second click.
    confirm_reset: bool,
    confirm_delete: bool,
    message: Option<String>,
}

impl SettingsPage {
    pub fn new(settings: Entity<SettingsModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        Self {
            settings,
            section: Section::Appearance,
            role: ColorRole::Accent,
            confirm_reset: false,
            confirm_delete: false,
            message: None,
        }
    }

    fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        self.settings.update(cx, |model, cx| model.edit(cx, change));
    }

    fn tab(
        &self,
        cx: &mut Context<Self>,
        p: Palette,
        label: &'static str,
        section: Section,
    ) -> Stateful<Div> {
        chip(label, label, self.section == section, p).on_click(cx.listener(
            move |this, _, _, cx| {
                this.section = section;
                this.confirm_reset = false;
                this.confirm_delete = false;
                cx.notify();
            },
        ))
    }

    // ------------------------------------------------------- appearance ----

    fn appearance(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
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
                    this.edit(cx, |s| s.appearance.select_preset(preset));
                })),
            );
        }

        let mut mine = div().flex().flex_wrap().gap_3();
        for theme in &a.custom_themes {
            let id = theme.id;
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
                    this.edit(cx, |s| s.appearance.select_custom(id));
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

        let mut font_row = div().flex().flex_wrap().gap_2();
        for (index, (choice, label)) in fonts::CHOICES.into_iter().enumerate() {
            font_row = font_row.child(chip(("font", index), label, a.font == choice, p).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.edit(cx, |s| s.appearance.font = choice);
                }),
            ));
        }

        let mut body = column()
            .child(heading("Themes", p))
            .child(presets)
            .child(heading("My themes", p))
            .child(mine)
            .child(div().flex().child(fork))
            .child(heading("Font", p))
            .child(font_row);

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

    // ------------------------------------------------------- background ----

    fn choose_image(&mut self, cx: &mut Context<Self>) {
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

    fn background(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let bg = &s.background;
        let has_image = bg.kind == BackgroundKind::Image && bg.image_path.is_some();
        let status = match &bg.image_path {
            Some(path) if has_image && Path::new(path).exists() => "Wallpaper is on.",
            Some(_) if has_image => "The image file is missing. Choose another.",
            _ => "No wallpaper.",
        };

        let choose = chip("choose", "Choose image", false, p)
            .on_click(cx.listener(|this, _, _, cx| this.choose_image(cx)));
        let remove = chip("remove", "Remove", false, p).on_click(cx.listener(|this, _, _, cx| {
            this.edit(cx, |s| {
                s.background.kind = BackgroundKind::Solid;
                s.background.image_path = None;
            });
        }));

        let mut body = column()
            .child(heading("Wallpaper", p))
            .child(status)
            .child(div().flex().gap_2().child(choose).child(remove))
            .child(heading("Readability", p))
            .child(self.stepper(cx, p, "dim", "Dim (%)", bg.dim, 5, |s| {
                &mut s.background.dim
            }))
            .child(self.stepper(cx, p, "blur", "Blur", bg.blur, 4, |s| {
                &mut s.background.blur
            }));
        if let Some(message) = &self.message {
            body = body.child(message.clone());
        }
        body
    }

    // ------------------------------------------------- timer, interface ----

    #[allow(clippy::too_many_arguments)]
    fn stepper(
        &self,
        cx: &mut Context<Self>,
        p: Palette,
        key: &'static str,
        label: &'static str,
        value: u32,
        step: i32,
        field: fn(&mut Settings) -> &mut u32,
    ) -> Div {
        let button = |index: usize, text: &'static str, delta: i32| {
            chip((key, index), text, false, p).on_click(cx.listener(move |this, _, _, cx| {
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
            .gap_3()
            .child(div().w(px(200.)).child(label))
            .child(minus)
            .child(
                div()
                    .w(px(48.))
                    .flex()
                    .justify_center()
                    .child(value.to_string()),
            )
            .child(plus)
    }

    fn timer(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let t = &s.timer;
        column()
            .child(heading("Lengths in minutes", p))
            .child(
                self.stepper(cx, p, "focus", "Focus", t.focus_minutes, 5, |s| {
                    &mut s.timer.focus_minutes
                }),
            )
            .child(self.stepper(
                cx,
                p,
                "short",
                "Short break",
                t.short_break_minutes,
                1,
                |s| &mut s.timer.short_break_minutes,
            ))
            .child(
                self.stepper(cx, p, "long", "Long break", t.long_break_minutes, 5, |s| {
                    &mut s.timer.long_break_minutes
                }),
            )
            .child(self.stepper(
                cx,
                p,
                "cycle",
                "Sessions before long break",
                t.sessions_per_cycle,
                1,
                |s| &mut s.timer.sessions_per_cycle,
            ))
            .child(heading("Between phases", p))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        chip(
                            "auto-start",
                            if t.auto_start_next {
                                "Auto-start next phase: on"
                            } else {
                                "Auto-start next phase: off"
                            },
                            t.auto_start_next,
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.edit(cx, |s| s.timer.auto_start_next = !s.timer.auto_start_next);
                        })),
                    )
                    .child(
                        chip(
                            "sound",
                            if t.sound { "Chime: on" } else { "Chime: off" },
                            t.sound,
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.edit(cx, |s| s.timer.sound = !s.timer.sound);
                        })),
                    ),
            )
            .child(heading("A phase already in progress keeps its length.", p))
    }

    fn interface(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let collapsed = s.ui.sidebar_collapsed;
        let reset_label = if self.confirm_reset {
            "Click again to reset"
        } else {
            "Reset settings (keeps my themes)"
        };
        column()
            .child(heading("Sidebar", p))
            .child(
                div().flex().child(
                    chip(
                        "collapsed",
                        if collapsed { "Collapsed" } else { "Expanded" },
                        false,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.edit(cx, |s| s.ui.sidebar_collapsed = !s.ui.sidebar_collapsed);
                    })),
                ),
            )
            .child(heading("Defaults", p))
            .child(
                div()
                    .flex()
                    .child(chip("reset", reset_label, self.confirm_reset, p).on_click(
                        cx.listener(|this, _, _, cx| {
                            if this.confirm_reset {
                                this.edit(cx, |s| {
                                    let mine = std::mem::take(&mut s.appearance.custom_themes);
                                    *s = Settings::default();
                                    s.appearance.custom_themes = mine;
                                });
                            }
                            this.confirm_reset = !this.confirm_reset;
                            cx.notify();
                        }),
                    )),
            )
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (p, s) = {
            let model = self.settings.read(cx);
            (model.palette(), model.settings.clone())
        };

        let tabs = div()
            .flex()
            .gap_2()
            .child(self.tab(cx, p, "Appearance", Section::Appearance))
            .child(self.tab(cx, p, "Background", Section::Background))
            .child(self.tab(cx, p, "Timer", Section::Timer))
            .child(self.tab(cx, p, "Interface", Section::Interface));

        let body = match self.section {
            Section::Appearance => self.appearance(cx, p, &s),
            Section::Background => self.background(cx, p, &s),
            Section::Timer => self.timer(cx, p, &s),
            Section::Interface => self.interface(cx, p, &s),
        };

        div()
            .id("settings-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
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
            .child(tabs)
            .child(body)
    }
}

fn column() -> Div {
    div().flex().flex_col().gap_3()
}

fn heading(text: &'static str, p: Palette) -> Div {
    div().mt_2().text_color(rgb(p.muted_text)).child(text)
}

fn dot(color: u32) -> Div {
    div().size(px(14.)).rounded_full().bg(rgb(color))
}

fn theme_card(
    id: impl Into<ElementId>,
    name: &str,
    look: Palette,
    selected: bool,
    highlight: u32,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap_2()
        .w(px(150.))
        .p_3()
        .rounded_lg()
        .border_2()
        .border_color(rgb(if selected {
            highlight
        } else {
            look.panel_border
        }))
        .bg(rgb(look.surface))
        .text_color(rgb(look.text))
        .cursor_pointer()
        .child(name.to_string())
        .child(
            div()
                .flex()
                .gap_2()
                .child(dot(look.accent))
                .child(dot(look.muted_text))
                .child(dot(look.window_bg)),
        )
}

/// A small selectable button. Attach `.on_click(...)` at the call site.
fn chip(id: impl Into<ElementId>, label: &str, selected: bool, p: Palette) -> Stateful<Div> {
    let (bg, fg) = if selected {
        (rgb(p.accent), rgb(p.on_accent()))
    } else {
        (rgba(0x00000040), rgb(p.text))
    };
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_lg()
        .bg(bg)
        .text_color(fg)
        .cursor_pointer()
        .hover(|style| style.opacity(0.85))
        .child(label.to_string())
}
