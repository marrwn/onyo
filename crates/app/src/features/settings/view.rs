//! The Settings page. Controls are built from plain divs so they follow our
//! palette. Every change goes through `SettingsModel::edit`.

use std::path::{Path, PathBuf};

use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::*;
use study_network::{self as update, Release, REPO, VERSION, WEBSITE};
use studyroom_core::{
    color_grid, contrast_ratio, role_of, BackgroundKind, ClockAnchor, ClockCommand, ClockFont,
    ClockSize, ClockStyle, ColorRole, Mode, Palette, Settings, ThemePreset,
};

use crate::features::discord::presence::DiscordPage;
use crate::features::wallpaper::image as wallpaper;
use crate::shared::settings::{is_dark, SettingsModel};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Timer,
    Discord,
    Changelog,
    About,
}

/// Tabs of the slide-in panel on the Timer page.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Timer,
    Clock,
    Background,
}

enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading,
    Failed(String),
}

pub struct SettingsPage {
    settings: Entity<SettingsModel>,
    pub section: Section,
    /// The Discord tab; only the full page gets one.
    pub discord: Option<Entity<DiscordPage>>,
    /// `Some` when this view is the Timer page panel, not the full page.
    drawer: Option<Tab>,
    name_focus: FocusHandle,
    /// Number fields: focus, short break, long break, sessions.
    number_focus: [FocusHandle; 4],
    /// (field, typed text) not yet saved.
    draft: Option<(usize, String)>,
    /// Which color of the custom theme the picker edits.
    role: ColorRole,
    /// Destructive actions need a second click.
    confirm_reset: bool,
    confirm_delete: bool,
    message: Option<String>,
    update: UpdateState,
}

impl SettingsPage {
    pub fn new(settings: Entity<SettingsModel>, cx: &mut Context<Self>) -> Self {
        let mut page = Self::build(settings, cx);
        // Quiet check at startup; the result shows on the About tab.
        page.check_updates(cx);
        page
    }

    /// The panel shown on the Timer page. It skips the update check.
    pub fn drawer(settings: Entity<SettingsModel>, cx: &mut Context<Self>) -> Self {
        let mut page = Self::build(settings, cx);
        page.drawer = Some(Tab::Timer);
        page
    }

    fn build(settings: Entity<SettingsModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        load_fonts(cx);
        Self {
            settings,
            section: Section::General,
            discord: None,
            drawer: None,
            name_focus: cx.focus_handle(),
            number_focus: std::array::from_fn(|_| cx.focus_handle()),
            draft: None,
            role: ColorRole::Accent,
            confirm_reset: false,
            confirm_delete: false,
            message: None,
            update: UpdateState::Idle,
        }
    }

    fn drawer_body(&self, tab: Tab, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let mut tabs = div().flex().gap_1();
        for (i, (label, t)) in [
            ("Timer", Tab::Timer),
            ("Clock", Tab::Clock),
            ("Background", Tab::Background),
        ]
        .into_iter()
        .enumerate()
        {
            tabs = tabs.child(
                chip(("drawer-tab", i), label, tab == t, p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.drawer = Some(t);
                        cx.notify();
                    },
                )),
            );
        }
        let body = match tab {
            Tab::Timer => self.timer(cx, p, s),
            Tab::Clock => self.clock_section(cx, p, s),
            Tab::Background => column()
                .gap_6()
                .child(self.look(cx, p, s))
                .child(self.background(cx, p, s)),
        };
        column().size_full().p_4().child(tabs).child(
            div()
                .id("drawer-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(body.w_full().flex_none()),
        )
    }

    fn check_updates(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.update,
            UpdateState::Checking | UpdateState::Downloading
        ) {
            return;
        }
        self.update = UpdateState::Checking;
        cx.notify();
        let task = cx.background_executor().spawn(async { update::check() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |page, cx| {
                page.update = match result {
                    Ok(Some(release)) => UpdateState::Available(release),
                    Ok(None) => UpdateState::UpToDate,
                    Err(e) => UpdateState::Failed(format!("Could not check: {e}")),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn install_update(&mut self, cx: &mut Context<Self>) {
        let UpdateState::Available(release) = &self.update else {
            return;
        };
        let release = release.clone();
        self.update = UpdateState::Downloading;
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { update::download_and_launch(&release) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |page, cx| match result {
                // The installer replaces our files, so get out of its way.
                Ok(()) => cx.quit(),
                Err(e) => {
                    page.update = UpdateState::Failed(format!("Update failed: {e}"));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn changelog(&self, p: Palette) -> Div {
        let mut body = div().flex().flex_col().gap_6();
        for entry in update::changelog() {
            let mut card = column()
                .p_5()
                .rounded_xl()
                .border_1()
                .border_color(rgba(0x80808033))
                .child(div().font_weight(FontWeight::BOLD).child(entry.title));
            for line in entry.lines {
                card = match line.strip_prefix("### ") {
                    Some(title) => {
                        card.child(div().text_color(rgb(p.muted_text)).child(title.to_string()))
                    }
                    None => card.child(div().child(line)),
                };
            }
            body = body.child(card);
        }
        body
    }

    fn about(&self, cx: &mut Context<Self>, p: Palette) -> Div {
        let status: String = match &self.update {
            UpdateState::Idle => "Not checked yet.".into(),
            UpdateState::Checking => "Checking...".into(),
            UpdateState::UpToDate => "You have the latest version.".into(),
            UpdateState::Available(r) => format!("Version {} is available.", r.version),
            UpdateState::Downloading => "Downloading...".into(),
            UpdateState::Failed(e) => e.clone(),
        };
        let mut buttons = div().flex().gap_2().child(
            chip("check", "Check for updates", true, p)
                .on_click(cx.listener(|this, _, _, cx| this.check_updates(cx))),
        );
        if matches!(self.update, UpdateState::Available(_)) {
            buttons = buttons.child(
                chip("install", "Install and restart", true, p)
                    .on_click(cx.listener(|this, _, _, cx| this.install_update(cx))),
            );
        }
        let website = chip("website", "Website", true, p).on_click(|_, _, cx| cx.open_url(WEBSITE));
        let github = chip("github", "GitHub", true, p)
            .on_click(|_, _, cx| cx.open_url(&format!("https://github.com/{REPO}")));
        column()
            .gap_6()
            .child(
                column()
                    .items_center()
                    .child(img("studyroom/logo.png").size(px(96.)))
                    .child(div().text_size(px(24.)).child("Onyo"))
                    .child(
                        div()
                            .text_color(rgb(p.muted_text))
                            .child(format!("Version {VERSION}")),
                    ),
            )
            .child(group(
                "About",
                vec![
                    row(p, "Updates", status, buttons),
                    row(
                        p,
                        "Links",
                        "Project pages.",
                        div().flex().gap_2().child(website).child(github),
                    ),
                ],
            ))
    }

    fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        self.settings.update(cx, |model, cx| model.edit(cx, change));
    }

    fn choose_avatar(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let Some(file) = rfd::AsyncFileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
                .await
            else {
                return;
            };
            if let Ok(path) = wallpaper::import(file.path()) {
                let path = path.to_string_lossy().into_owned();
                this.update(cx, |page, cx| {
                    page.edit(cx, move |s| s.ui.avatar = Some(path))
                })
                .ok();
            }
        })
        .detach();
    }

    fn general(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let picture = match &s.ui.avatar {
            Some(path) => img(PathBuf::from(path))
                .size(px(50.))
                .rounded_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            // Without a picture: the first letter of the name.
            None => div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(50.))
                .rounded_full()
                .bg(rgb(p.accent))
                .text_color(rgb(p.on_accent()))
                .child(
                    s.ui.name
                        .chars()
                        .next()
                        .map_or("?".into(), |c| c.to_uppercase().to_string()),
                )
                .into_any_element(),
        };
        let upload = chip("upload", "Choose Picture...", true, p)
            .on_click(cx.listener(|this, _, _, cx| this.choose_avatar(cx)));
        let remove = chip("remove-avatar", "Remove", false, p)
            .on_click(cx.listener(|this, _, _, cx| this.edit(cx, |s| s.ui.avatar = None)));
        let name = if s.ui.name.is_empty() {
            "Your name"
        } else {
            &s.ui.name
        };
        let field = div()
            .id("name")
            .track_focus(&self.name_focus)
            .w(px(250.))
            .px_3()
            .py_2()
            .rounded_lg()
            .border_1()
            .border_color(rgba(0x80808055))
            .bg(rgba(0x80808018))
            .focus(|style| style.border_color(rgb(p.accent)))
            .child(name.to_string())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if key.modifiers.control || key.modifiers.platform {
                    return;
                }
                if key.key == "backspace" {
                    this.edit(cx, |s| {
                        s.ui.name.pop();
                    });
                } else if let Some(text) = key.key_char.clone() {
                    if text.chars().all(|c| !c.is_control()) {
                        this.edit(cx, |s| {
                            if s.ui.name.chars().count() < 32 {
                                s.ui.name.push_str(&text);
                            }
                        });
                    }
                }
            }));
        group(
            "Profile",
            vec![
                row(
                    p,
                    "Picture",
                    "Without one, the first letter of your name.",
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(picture)
                        .child(upload)
                        .child(remove),
                ),
                row(p, "Name", "How friends will see you in rooms.", field),
            ],
        )
    }

    fn look(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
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

    // ------------------------------------------------- timer and reset ----

    fn stepper(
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
    fn commit(&mut self, cx: &mut Context<Self>, field: fn(&mut Settings) -> &mut u32) {
        if let Some((_, text)) = self.draft.take() {
            if let Ok(value) = text.parse() {
                self.edit(cx, |s| *field(s) = value);
            }
            cx.notify();
        }
    }

    /// A box to type a number in. Enter or clicking elsewhere saves it.
    fn number_input(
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

    fn music_options(&self, cx: &mut Context<Self>, p: Palette) -> Div {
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

    fn timer(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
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

    fn clock_section(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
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

    fn reset(&self, cx: &mut Context<Self>, p: Palette) -> Div {
        let label = if self.confirm_reset {
            "Click again to reset"
        } else {
            "Reset"
        };
        let button = chip("reset", label, true, p).on_click(cx.listener(|this, _, _, cx| {
            if this.confirm_reset {
                this.edit(cx, |s| {
                    let mine = std::mem::take(&mut s.appearance.custom_themes);
                    let ui = s.ui.clone();
                    *s = Settings::default();
                    s.ui.name = ui.name;
                    s.ui.avatar = ui.avatar;
                    s.appearance.custom_themes = mine;
                });
            }
            this.confirm_reset = !this.confirm_reset;
            cx.notify();
        }));
        group(
            "Defaults",
            vec![row(
                p,
                "Reset settings",
                "Keeps your profile and themes.",
                button,
            )],
        )
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (p, s) = {
            let model = self.settings.read(cx);
            (model.palette(), model.settings.clone())
        };

        if let Some(tab) = self.drawer {
            return self.drawer_body(tab, cx, p, &s).into_any_element();
        }

        // The Discord tab draws its own panel.
        if self.section == Section::Discord {
            if let Some(discord) = &self.discord {
                return discord.clone().into_any_element();
            }
        }

        let (title, body) = match self.section {
            Section::General => ("General", self.general(cx, p, &s)),
            Section::Timer => ("Timer", self.timer(cx, p, &s)),
            Section::Discord => ("Discord", div()),
            Section::Changelog => ("Changelog", self.changelog(p)),
            Section::About => ("About", self.about(cx, p)),
        };

        div()
            .id("settings-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .mx_2()
            .mb_2()
            .p_8()
            .gap_4()
            .rounded_xl()
            .bg(rgb(p.surface))
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .child(body.w_full().max_w(px(780.)).flex_none())
            .into_any_element()
    }
}

/// Embedded font files from assets/fonts so they are always available.
const BUNDLED_FONTS: &[&[u8]] = &[
    include_bytes!("../../../../../assets/fonts/MochiyPopOne-Regular.ttf"),
    include_bytes!("../../../../../assets/fonts/Monoton-Regular.ttf"),
    include_bytes!("../../../../../assets/fonts/PixelifySans[wght].ttf"),
    include_bytes!("../../../../../assets/fonts/ReggaeOne-Regular.ttf"),
    include_bytes!("../../../../../assets/fonts/RockSalt-Regular.ttf"),
    include_bytes!("../../../../../assets/fonts/RuslanDisplay-Regular.ttf"),
    include_bytes!("../../../../../assets/fonts/SedgwickAveDisplay-Regular.ttf"),
];

/// Loads the bundled fonts (plus any extra .ttf/.otf in the fonts folder),
/// once, and returns the new family names.
fn load_fonts(cx: &App) -> &'static [String] {
    static FONTS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    FONTS.get_or_init(|| {
        let mut files: Vec<std::borrow::Cow<'static, [u8]>> = BUNDLED_FONTS
            .iter()
            .map(|bytes| std::borrow::Cow::Borrowed(*bytes))
            .collect();
        let beside_exe = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("fonts")));
        let dirs = beside_exe
            .into_iter()
            .chain([PathBuf::from("assets/fonts")]);
        for dir in dirs {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                let is_font = path.extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf")
                });
                if let (true, Ok(bytes)) = (is_font, std::fs::read(&path)) {
                    files.push(std::borrow::Cow::Owned(bytes));
                }
            }
        }
        let before = cx.text_system().all_font_names();
        if let Err(e) = cx.text_system().add_fonts(files) {
            eprintln!("fonts: {e}");
        }
        let mut names = cx.text_system().all_font_names();
        names.retain(|name| !before.contains(name));
        names
    })
}

fn mode_of(p: Palette) -> Mode {
    if is_dark(p) {
        Mode::Dark
    } else {
        Mode::Light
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

/// A heading above a grid of cards.
fn titled(title: &'static str, grid: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .pt_3()
        .child(div().px_3().child(title))
        .child(grid)
}

/// A clickable preview with its name under it.
fn card(
    id: impl Into<ElementId>,
    preview: Div,
    label: &str,
    selected: bool,
    p: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .items_center()
        .gap_1()
        .w(px(112.))
        .cursor_pointer()
        .hover(|s| s.opacity(0.8))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .h(px(72.))
                .overflow_hidden()
                .rounded_lg()
                .border_2()
                .border_color(if selected {
                    rgb(p.text)
                } else {
                    rgb(p.panel_border)
                })
                .bg(rgba(0x80808020))
                .child(preview),
        )
        .child(
            div()
                .w_full()
                .flex()
                .justify_center()
                .text_size(px(12.))
                .text_color(rgb(if selected { p.text } else { p.muted_text }))
                .child(label.to_string()),
        )
}

/// A titled card whose rows are separated by thin lines.
fn group(title: &'static str, rows: Vec<Div>) -> Div {
    let mut card = div()
        .flex()
        .flex_col()
        .rounded_xl()
        .border_1()
        .border_color(rgba(0x80808033))
        .bg(rgba(0x80808014));
    for (i, row) in rows.into_iter().enumerate() {
        card = card.child(if i == 0 {
            row
        } else {
            row.border_t_1().border_color(rgba(0x80808033))
        });
    }
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_3()
        .child(div().font_weight(FontWeight::BOLD).child(title))
        .child(card)
}

/// Title and description on the left, the control on the right.
fn row(
    p: Palette,
    title: &'static str,
    about: impl Into<SharedString>,
    control: impl IntoElement,
) -> Div {
    div()
        .flex()
        .items_center()
        .flex_wrap()
        .justify_between()
        .gap_4()
        .px_5()
        .py_4()
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(200.))
                .gap_1()
                .child(title)
                .child(div().text_color(rgb(p.muted_text)).child(about.into())),
        )
        .child(div().flex_none().max_w_full().child(control))
}

/// An on/off switch. Attach `.on_click(...)` at the call site.
fn switch(id: &'static str, on: bool, p: Palette) -> Stateful<Div> {
    let knob = div()
        .size(px(18.))
        .rounded_full()
        .bg(rgb(if on { p.surface } else { p.text }));
    let track = div()
        .id(id)
        .flex()
        .items_center()
        .w(px(40.))
        .h(px(22.))
        .px(px(2.))
        .rounded_full()
        .cursor_pointer()
        .bg(if on { rgb(p.text) } else { rgba(0x80808066) })
        .child(knob);
    if on {
        track.justify_end()
    } else {
        track
    }
}

/// A quiet button: outlined when `selected`, plain otherwise.
fn signed_stepper(
    cx: &mut Context<SettingsPage>,
    p: Palette,
    key: &'static str,
    value: i32,
    step: i32,
    field: fn(&mut Settings) -> &mut i32,
) -> Div {
    let minus = chip((key, 0usize), "-", true, p).on_click(cx.listener(move |this, _, _, cx| {
        this.edit(cx, |s| {
            let v = field(s);
            *v = v.saturating_sub(step);
        });
    }));
    let plus = chip((key, 1usize), "+", true, p).on_click(cx.listener(move |this, _, _, cx| {
        this.edit(cx, |s| {
            let v = field(s);
            *v = v.saturating_add(step);
        });
    }));
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(minus)
        .child(
            div()
                .w(px(40.))
                .flex()
                .justify_center()
                .child(value.to_string()),
        )
        .child(plus)
}

fn chip(id: impl Into<ElementId>, label: &str, selected: bool, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_lg()
        .border_1()
        .border_color(rgba(if selected { 0x80808066 } else { 0x00000000 }))
        .bg(rgba(if selected { 0x80808030 } else { 0x00000000 }))
        .text_color(rgb(if selected { p.text } else { p.muted_text }))
        .cursor_pointer()
        .hover(|style| style.bg(rgba(0x80808040)))
        .child(label.to_string())
}
