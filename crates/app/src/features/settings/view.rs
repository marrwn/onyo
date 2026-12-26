//! The Settings page. Controls are built from plain divs so they follow our
//! palette. Every change goes through `SettingsModel::edit`.

mod about;
mod appearance;
mod controls;
mod fonts;
mod general;
mod music;
mod timer;
mod widgets;

use fonts::*;
use widgets::*;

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

    fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        self.settings.update(cx, |model, cx| model.edit(cx, change));
    }

    // ------------------------------------------------------- appearance ----

    // ------------------------------------------------------- background ----

    // ------------------------------------------------- timer and reset ----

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

fn mode_of(p: Palette) -> Mode {
    if is_dark(p) {
        Mode::Dark
    } else {
        Mode::Light
    }
}
