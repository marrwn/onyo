//! The Settings page. Controls are built from plain divs so they follow our
//! palette. Every change goes through `SettingsModel::edit`.

use gpui_kit::*;
use studyroom_core::{contrast_ratio, parse_hex_color, Palette, Settings, ThemePreset};

use crate::model::SettingsModel;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Appearance,
    Timer,
    Interface,
}

/// Which color override a swatch row edits.
#[derive(Clone, Copy)]
enum Slot {
    Accent,
    Surface,
    Text,
}

impl Slot {
    fn key(self) -> &'static str {
        match self {
            Slot::Accent => "accent",
            Slot::Surface => "surface",
            Slot::Text => "text",
        }
    }

    fn value(self, s: &mut Settings) -> &mut Option<String> {
        match self {
            Slot::Accent => &mut s.appearance.accent,
            Slot::Surface => &mut s.appearance.surface,
            Slot::Text => &mut s.appearance.text,
        }
    }
}

const ACCENTS: &[&str] = &[
    "#e8b04a", "#ff6b6b", "#7aa2f7", "#9ece6a", "#bb9af7", "#ffffff",
];
const SURFACES: &[&str] = &[
    "#3a2f1e", "#1f2430", "#2c3a2f", "#2d2433", "#161616", "#f6f1e7",
];
const TEXTS: &[&str] = &["#ffffff", "#f6f1e7", "#c9d1d9", "#2b2620"];

pub struct SettingsPage {
    settings: Entity<SettingsModel>,
    section: Section,
    /// Reset needs a second click.
    confirm_reset: bool,
}

impl SettingsPage {
    pub fn new(settings: Entity<SettingsModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        Self {
            settings,
            section: Section::Appearance,
            confirm_reset: false,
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
                cx.notify();
            },
        ))
    }

    fn theme_cards(&self, cx: &mut Context<Self>, p: Palette, current: ThemePreset) -> Div {
        let mut row = div().flex().flex_wrap().gap_3();
        for (i, preset) in ThemePreset::ALL.into_iter().enumerate() {
            let look = preset.palette();
            let border = if preset == current {
                p.accent
            } else {
                look.panel_border
            };
            row = row.child(
                div()
                    .id(("theme-card", i))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w(px(150.))
                    .p_3()
                    .rounded_lg()
                    .border_2()
                    .border_color(rgb(border))
                    .bg(rgb(look.surface))
                    .text_color(rgb(look.text))
                    .cursor_pointer()
                    .child(preset.label())
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(dot(look.accent))
                            .child(dot(look.muted_text))
                            .child(dot(look.window_bg)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit(cx, |s| s.appearance.theme = preset);
                    })),
            );
        }
        row
    }

    fn color_row(
        &self,
        cx: &mut Context<Self>,
        p: Palette,
        slot: Slot,
        choices: &'static [&'static str],
        current: Option<&str>,
    ) -> Div {
        let mut row = div().flex().flex_wrap().items_center().gap_2().child(
            chip(
                (slot.key(), 100usize),
                "Theme default",
                current.is_none(),
                p,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit(cx, |s| *slot.value(s) = None);
            })),
        );
        for (i, &hex) in choices.iter().enumerate() {
            let selected = current == Some(hex);
            row = row.child(
                div()
                    .id((slot.key(), i))
                    .size(px(28.))
                    .rounded_full()
                    .border_2()
                    .border_color(rgb(if selected { p.text } else { p.panel_border }))
                    .bg(rgb(parse_hex_color(hex).unwrap_or(0)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit(cx, |s| *slot.value(s) = Some(hex.to_string()));
                    })),
            );
        }
        row
    }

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
        let mut button = |index: usize, text: &'static str, delta: i32| {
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

    fn appearance(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let a = &s.appearance;
        let mut body = column()
            .child(heading("Theme", p))
            .child(self.theme_cards(cx, p, a.theme))
            .child(heading("Accent color", p))
            .child(self.color_row(cx, p, Slot::Accent, ACCENTS, a.accent.as_deref()))
            .child(heading("Panel color", p))
            .child(self.color_row(cx, p, Slot::Surface, SURFACES, a.surface.as_deref()))
            .child(heading("Text color", p))
            .child(self.color_row(cx, p, Slot::Text, TEXTS, a.text.as_deref()));
        if contrast_ratio(p.text, p.surface) < 4.5 {
            body = body.child("Heads up: this text color is hard to read on this panel color.");
        }
        body.child(heading("Coming next: fonts and wallpaper", p))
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
            .child(heading("A phase already in progress keeps its length.", p))
    }

    fn interface(&self, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let collapsed = s.ui.sidebar_collapsed;
        let reset_label = if self.confirm_reset {
            "Click again to reset everything"
        } else {
            "Reset all settings"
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
                                this.edit(cx, |s| *s = Settings::default());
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
            .child(self.tab(cx, p, "Timer", Section::Timer))
            .child(self.tab(cx, p, "Interface", Section::Interface));

        let body = match self.section {
            Section::Appearance => self.appearance(cx, p, &s),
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
