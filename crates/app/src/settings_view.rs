//! The Settings page.
//!
//! Every option of `settings.toml` is editable here and saved immediately
//! through [`SettingsModel::edit`]. Numeric values use steppers; colors and
//! the wallpaper path use text inputs. Blank color inputs mean "use the
//! preset color" (the file omits the key).

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::*;
use studyroom_core::{BackgroundKind, FontChoice, Palette, Settings, ThemePreset};

use crate::model::SettingsModel;

pub struct SettingsPage {
    settings: Entity<SettingsModel>,
    inputs: TextInputs,
}

struct TextInputs {
    accent: Entity<InputState>,
    text: Entity<InputState>,
    surface: Entity<InputState>,
    background_color: Entity<InputState>,
    gradient_from: Entity<InputState>,
    gradient_to: Entity<InputState>,
    image_path: Entity<InputState>,
}

impl SettingsPage {
    pub fn new(
        settings: Entity<SettingsModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();

        let snapshot = settings.read(cx).settings.clone();
        let text = |value: &Option<String>| value.clone().unwrap_or_default();

        let inputs = TextInputs {
            accent: text_input(
                window,
                cx,
                text(&snapshot.appearance.accent),
                "#e8b04a (blank = preset)",
            ),
            text: text_input(
                window,
                cx,
                text(&snapshot.appearance.text),
                "#ffffff (blank = preset)",
            ),
            surface: text_input(
                window,
                cx,
                text(&snapshot.appearance.surface),
                "#3a2f1e (blank = preset)",
            ),
            background_color: text_input(window, cx, text(&snapshot.background.color), "#1e1e1e"),
            gradient_from: text_input(
                window,
                cx,
                text(&snapshot.background.gradient_from),
                "#1e1e1e",
            ),
            gradient_to: text_input(
                window,
                cx,
                text(&snapshot.background.gradient_to),
                "#3a2f1e",
            ),
            image_path: text_input(
                window,
                cx,
                text(&snapshot.background.image_path),
                "C:\\Pictures\\wallpaper.png",
            ),
        };

        bind_input(settings.clone(), &inputs.accent, cx, |s, v| {
            s.appearance.accent = v
        });
        bind_input(settings.clone(), &inputs.text, cx, |s, v| {
            s.appearance.text = v
        });
        bind_input(settings.clone(), &inputs.surface, cx, |s, v| {
            s.appearance.surface = v
        });
        bind_input(settings.clone(), &inputs.background_color, cx, |s, v| {
            s.background.color = v
        });
        bind_input(settings.clone(), &inputs.gradient_from, cx, |s, v| {
            s.background.gradient_from = v
        });
        bind_input(settings.clone(), &inputs.gradient_to, cx, |s, v| {
            s.background.gradient_to = v
        });
        bind_input(settings.clone(), &inputs.image_path, cx, |s, v| {
            s.background.image_path = v
        });

        Self { settings, inputs }
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (p, settings) = {
            let model = self.settings.read(cx);
            (model.palette(), model.settings.clone())
        };

        let accent_swatch = parse_or(settings.appearance.accent.as_deref(), p.accent);
        let text_swatch = parse_or(settings.appearance.text.as_deref(), p.text);
        let surface_swatch = parse_or(settings.appearance.surface.as_deref(), p.surface);
        let bg_swatch = parse_or(settings.background.color.as_deref(), p.window_bg);
        let gradient_from_swatch =
            parse_or(settings.background.gradient_from.as_deref(), p.window_bg);
        let gradient_to_swatch = parse_or(settings.background.gradient_to.as_deref(), p.accent);

        let timer_rows = vec![
            setting_row(
                "Focus length",
                "1-240 minutes",
                stepper(
                    "focus-minutes",
                    settings.timer.focus_minutes,
                    "min",
                    5,
                    1,
                    240,
                    p,
                    self.settings.clone(),
                    |s, v| s.timer.focus_minutes = v,
                ),
                p,
            )
            .into_any_element(),
            setting_row(
                "Short break",
                "1-240 minutes",
                stepper(
                    "short-break",
                    settings.timer.short_break_minutes,
                    "min",
                    1,
                    1,
                    240,
                    p,
                    self.settings.clone(),
                    |s, v| s.timer.short_break_minutes = v,
                ),
                p,
            )
            .into_any_element(),
            setting_row(
                "Long break",
                "1-240 minutes",
                stepper(
                    "long-break",
                    settings.timer.long_break_minutes,
                    "min",
                    5,
                    1,
                    240,
                    p,
                    self.settings.clone(),
                    |s, v| s.timer.long_break_minutes = v,
                ),
                p,
            )
            .into_any_element(),
            setting_row(
                "Sessions per cycle",
                "1-12 focus sessions before a long break",
                stepper(
                    "sessions-per-cycle",
                    settings.timer.sessions_per_cycle,
                    "",
                    1,
                    1,
                    12,
                    p,
                    self.settings.clone(),
                    |s, v| s.timer.sessions_per_cycle = v,
                ),
                p,
            )
            .into_any_element(),
        ];

        let appearance_rows = vec![
            setting_row(
                "Theme",
                "Base preset for every color",
                theme_picker(settings.appearance.theme, self.settings.clone(), p),
                p,
            )
            .into_any_element(),
            setting_row(
                "Font",
                "Bundled font family",
                font_picker(settings.appearance.font, self.settings.clone(), p),
                p,
            )
            .into_any_element(),
            color_row(
                "Accent color",
                "Buttons and highlights (hex)",
                self.inputs.accent.clone(),
                accent_swatch,
                p,
                self.settings.clone(),
                |s| s.appearance.accent = None,
            )
            .into_any_element(),
            color_row(
                "Text color",
                "Primary text (hex)",
                self.inputs.text.clone(),
                text_swatch,
                p,
                self.settings.clone(),
                |s| s.appearance.text = None,
            )
            .into_any_element(),
            color_row(
                "Surface color",
                "Panels and cards (hex)",
                self.inputs.surface.clone(),
                surface_swatch,
                p,
                self.settings.clone(),
                |s| s.appearance.surface = None,
            )
            .into_any_element(),
        ];

        let background_rows = vec![
            setting_row(
                "Kind",
                "Solid color, gradient or wallpaper image",
                kind_picker(settings.background.kind, self.settings.clone(), p),
                p,
            )
            .into_any_element(),
            color_row(
                "Solid color",
                "Used when kind = solid (hex)",
                self.inputs.background_color.clone(),
                bg_swatch,
                p,
                self.settings.clone(),
                |s| s.background.color = None,
            )
            .into_any_element(),
            color_row(
                "Gradient from",
                "Top/left stop (hex)",
                self.inputs.gradient_from.clone(),
                gradient_from_swatch,
                p,
                self.settings.clone(),
                |s| s.background.gradient_from = None,
            )
            .into_any_element(),
            color_row(
                "Gradient to",
                "Bottom/right stop (hex)",
                self.inputs.gradient_to.clone(),
                gradient_to_swatch,
                p,
                self.settings.clone(),
                |s| s.background.gradient_to = None,
            )
            .into_any_element(),
            setting_row(
                "Wallpaper image",
                "Local file path (used when kind = image)",
                Input::new(&self.inputs.image_path)
                    .w(px(220.))
                    .text_size(px(13.))
                    .text_color(rgb(p.text))
                    .bg(rgb(p.rail_bg))
                    .border_color(rgb(p.panel_border)),
                p,
            )
            .into_any_element(),
            setting_row(
                "Dim",
                "Darkening layer, 0-100%",
                stepper(
                    "dim",
                    settings.background.dim,
                    "%",
                    5,
                    0,
                    100,
                    p,
                    self.settings.clone(),
                    |s, v| s.background.dim = v,
                ),
                p,
            )
            .into_any_element(),
            setting_row(
                "Blur",
                "Blur radius, 0-40 px",
                stepper(
                    "blur",
                    settings.background.blur,
                    "px",
                    1,
                    0,
                    40,
                    p,
                    self.settings.clone(),
                    |s, v| s.background.blur = v,
                ),
                p,
            )
            .into_any_element(),
        ];

        let ui_rows = vec![setting_row(
            "Collapse sidebar",
            "Remembered between launches",
            Switch::new("sidebar-collapsed")
                .checked(settings.ui.sidebar_collapsed)
                .on_click({
                    let settings = self.settings.clone();
                    move |checked, _, cx| {
                        let checked = *checked;
                        settings.update(cx, |model, cx| {
                            model.edit(cx, |s| s.ui.sidebar_collapsed = checked)
                        });
                    }
                }),
            p,
        )
        .into_any_element()];

        div()
            .flex()
            .flex_col()
            .flex_1()
            .m_2()
            .overflow_hidden()
            .rounded_xl()
            .border_4()
            .border_color(rgb(p.panel_border))
            .bg(rgb(p.surface))
            .child(
                div()
                    .p_6()
                    .pb_3()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(28.))
                            .font_weight(FontWeight::BOLD)
                            .child("Settings"),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(p.muted_text))
                            .child("Changes are saved to settings.toml immediately."),
                    ),
            )
            .child(
                div()
                    .id("settings-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .p_6()
                    .pt_0()
                    .gap_5()
                    .child(card(
                        "Timer",
                        "Durations used by the focus timer.",
                        p,
                        timer_rows,
                    ))
                    .child(card(
                        "Appearance",
                        "Theme preset, font and optional color overrides.",
                        p,
                        appearance_rows,
                    ))
                    .child(card(
                        "Background",
                        "Wallpaper layer behind the timer.",
                        p,
                        background_rows,
                    ))
                    .child(card("Interface", "Window chrome and layout.", p, ui_rows)),
            )
    }
}

// ------------------------------------------------------------------ inputs ----

fn text_input(
    window: &mut Window,
    cx: &mut Context<SettingsPage>,
    value: String,
    placeholder: &'static str,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(value)
            .placeholder(placeholder)
    })
}

/// Write the input's text back to the settings on every change.
/// Blank text clears the option (the key is then omitted from the file).
fn bind_input(
    settings: Entity<SettingsModel>,
    input: &Entity<InputState>,
    cx: &mut Context<SettingsPage>,
    apply: fn(&mut Settings, Option<String>),
) {
    cx.subscribe(input, move |_this, state, event: &InputEvent, cx| {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        let raw = state.read(cx).value().to_string();
        let trimmed = raw.trim();
        let value = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
        settings.update(cx, |model, cx| model.edit(cx, |s| apply(s, value)));
    })
    .detach();
}

// -------------------------------------------------------------------- rows ----

fn card(
    title: &'static str,
    description: &'static str,
    p: Palette,
    rows: Vec<AnyElement>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded_xl()
        .border_1()
        .border_color(rgb(p.panel_border))
        .bg(rgb(p.window_bg))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::BOLD)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(p.muted_text))
                        .child(description),
                ),
        )
        .children(rows)
}

fn setting_row(
    label: &'static str,
    hint: &'static str,
    control: impl IntoElement,
    p: Palette,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .py_1()
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap_1()
                .child(div().text_size(px(14.)).child(label))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(p.muted_text))
                        .child(hint),
                ),
        )
        .child(control)
}

fn color_row(
    label: &'static str,
    hint: &'static str,
    input: Entity<InputState>,
    swatch: u32,
    p: Palette,
    settings: Entity<SettingsModel>,
    clear: fn(&mut Settings),
) -> impl IntoElement {
    let reset_input = input.clone();
    let reset_settings = settings.clone();
    let control = div()
        .flex()
        .items_center()
        .gap_2()
        .child(div().size(px(22.)).rounded_md().bg(rgb(swatch)))
        .child(
            Input::new(&input)
                .w(px(150.))
                .text_size(px(13.))
                .text_color(rgb(p.text))
                .bg(rgb(p.rail_bg))
                .border_color(rgb(p.panel_border)),
        )
        .child(
            mini_button(format!("{label}-reset"), "Reset", p).on_click(move |_, window, cx| {
                reset_input.update(cx, |state, cx| state.set_value("", window, cx));
                reset_settings.update(cx, |model, cx| model.edit(cx, clear));
            }),
        );

    setting_row(label, hint, control, p)
}

fn stepper(
    id: &'static str,
    value: u32,
    unit: &'static str,
    step: u32,
    min: u32,
    max: u32,
    p: Palette,
    settings: Entity<SettingsModel>,
    apply: fn(&mut Settings, u32),
) -> impl IntoElement {
    let dec = settings.clone();
    let inc = settings;
    let shown = match unit {
        "" => value.to_string(),
        "%" => format!("{value}%"),
        _ => format!("{value} {unit}"),
    };

    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            mini_button(format!("{id}-dec"), "-", p).on_click(move |_, _, cx| {
                let next = value.saturating_sub(step).max(min);
                dec.update(cx, |model, cx| model.edit(cx, |s| apply(s, next)));
            }),
        )
        .child(
            div()
                .w(px(78.))
                .text_size(px(14.))
                .text_align(TextAlign::Center)
                .child(shown),
        )
        .child(
            mini_button(format!("{id}-inc"), "+", p).on_click(move |_, _, cx| {
                let next = value.saturating_add(step).min(max);
                inc.update(cx, |model, cx| model.edit(cx, |s| apply(s, next)));
            }),
        )
}

// --------------------------------------------------------------- pickers ----

fn theme_picker(
    current: ThemePreset,
    settings: Entity<SettingsModel>,
    p: Palette,
) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .justify_end()
        .gap_2()
        .children(ThemePreset::ALL.iter().map(move |&theme| {
            let settings = settings.clone();
            choice(theme_id(theme), theme.label(), theme == current, p).on_click(move |_, _, cx| {
                settings.update(cx, |model, cx| {
                    model.edit(cx, |s| s.appearance.theme = theme)
                });
            })
        }))
}

fn font_picker(
    current: FontChoice,
    settings: Entity<SettingsModel>,
    p: Palette,
) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .justify_end()
        .gap_2()
        .children(FONT_CHOICES.iter().map(move |&(font, label)| {
            let settings = settings.clone();
            choice(font_id(font), label, font == current, p).on_click(move |_, _, cx| {
                settings.update(cx, |model, cx| model.edit(cx, |s| s.appearance.font = font));
            })
        }))
}

fn kind_picker(
    current: BackgroundKind,
    settings: Entity<SettingsModel>,
    p: Palette,
) -> impl IntoElement {
    div()
        .flex()
        .justify_end()
        .gap_2()
        .children(BACKGROUND_KINDS.iter().map(move |&(kind, label)| {
            let settings = settings.clone();
            choice(kind_id(kind), label, kind == current, p).on_click(move |_, _, cx| {
                settings.update(cx, |model, cx| model.edit(cx, |s| s.background.kind = kind));
            })
        }))
}

const FONT_CHOICES: [(FontChoice, &str); 4] = [
    (FontChoice::Pixel, "Pixel"),
    (FontChoice::Mono, "Mono"),
    (FontChoice::Rounded, "Rounded"),
    (FontChoice::Serif, "Serif"),
];

const BACKGROUND_KINDS: [(BackgroundKind, &str); 3] = [
    (BackgroundKind::Solid, "Solid"),
    (BackgroundKind::Gradient, "Gradient"),
    (BackgroundKind::Image, "Image"),
];

fn theme_id(theme: ThemePreset) -> &'static str {
    match theme {
        ThemePreset::WarmDark => "theme-warm-dark",
        ThemePreset::SoftPaper => "theme-soft-paper",
        ThemePreset::MutedSage => "theme-muted-sage",
        ThemePreset::CrispMono => "theme-crisp-mono",
    }
}

fn font_id(font: FontChoice) -> &'static str {
    match font {
        FontChoice::Pixel => "font-pixel",
        FontChoice::Mono => "font-mono",
        FontChoice::Rounded => "font-rounded",
        FontChoice::Serif => "font-serif",
    }
}

fn kind_id(kind: BackgroundKind) -> &'static str {
    match kind {
        BackgroundKind::Solid => "kind-solid",
        BackgroundKind::Gradient => "kind-gradient",
        BackgroundKind::Image => "kind-image",
    }
}

// --------------------------------------------------------------- controls ----

fn choice(id: &'static str, label: &'static str, active: bool, p: Palette) -> Stateful<Div> {
    let (bg, fg) = if active {
        (rgb(p.accent), rgb(p.on_accent()))
    } else {
        (rgba(0x80808040), rgb(p.text))
    };
    div()
        .id(id)
        .px_3()
        .py_2()
        .rounded_lg()
        .bg(bg)
        .text_color(fg)
        .text_size(px(13.))
        .cursor_pointer()
        .hover(|style| style.opacity(0.85))
        .child(label)
}

fn mini_button(id: impl Into<ElementId>, label: impl Into<String>, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px_2()
        .py_1()
        .min_w(px(28.))
        .rounded_md()
        .border_1()
        .border_color(rgb(p.panel_border))
        .bg(rgba(0x80808026))
        .text_color(rgb(p.text))
        .text_size(px(12.))
        .cursor_pointer()
        .hover(|style| style.opacity(0.85))
        .child(label.into())
}

// ----------------------------------------------------------------- helpers ----

fn parse_or(value: Option<&str>, fallback: u32) -> u32 {
    value
        .and_then(studyroom_core::parse_hex_color)
        .unwrap_or(fallback)
}
