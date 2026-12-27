//! The Settings page. Controls are built from gpui-kit components.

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

use gpui_kit::component::avatar::Avatar;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::Sizable;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use study_network::{self as update, Release, REPO, VERSION, WEBSITE};
use studyroom_core::{BackgroundKind, Mode, Palette, Settings};

use crate::features::discord::presence::DiscordPage;
use crate::features::wallpaper::image as wallpaper;
use crate::shared::settings::SettingsModel;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Timer,
    Discord,
    Changelog,
    About,
}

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
    pub discord: Option<Entity<DiscordPage>>,
    drawer: Option<Tab>,
    name_input: Entity<InputState>,
    number_inputs: [Entity<InputState>; 4],
    message: Option<String>,
    update: UpdateState,
}

impl SettingsPage {
    pub fn new(
        settings: Entity<SettingsModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut page = Self::build(settings, window, cx);
        page.check_updates(cx);
        page
    }

    pub fn drawer(
        settings: Entity<SettingsModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut page = Self::build(settings, window, cx);
        page.drawer = Some(Tab::Timer);
        page
    }

    fn build(settings: Entity<SettingsModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        load_fonts(cx);

        let name = settings.read(cx).settings.ui.name.clone();
        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder("Your name"));
        name_input.update(cx, |state, cx| state.set_value(name, window, cx));

        let timer = settings.read(cx).settings.timer.clone();
        let values = [
            timer.focus_minutes,
            timer.short_break_minutes,
            timer.long_break_minutes,
            timer.sessions_per_cycle,
        ];
        let number_inputs: [Entity<InputState>; 4] = std::array::from_fn(|i| {
            let value = values[i];
            let input = cx.new(|cx| InputState::new(window, cx));
            input.update(cx, |state, cx| {
                state.set_value(value.to_string(), window, cx)
            });
            input
        });

        let page = Self {
            settings,
            section: Section::General,
            discord: None,
            drawer: None,
            name_input,
            number_inputs,
            message: None,
            update: UpdateState::Idle,
        };

        let name_input = page.name_input.clone();
        cx.subscribe_in(&name_input, window, |this, input, event, window, cx| {
            if matches!(event, InputEvent::Change) {
                let value: String = input.read(cx).value().chars().take(32).collect();
                this.edit(cx, |s| s.ui.name = value.clone());
                let current = input.read(cx).value().to_string();
                if current != value {
                    input.update(cx, |state, cx| state.set_value(value, window, cx));
                }
            }
        })
        .detach();

        for (index, input) in page.number_inputs.iter().enumerate() {
            let input = input.clone();
            cx.subscribe_in(
                &input,
                window,
                move |this, input, event, window, cx| match event {
                    InputEvent::Change => {
                        let text = input.read(cx).value().to_string();
                        if let Ok(v) = text.parse::<u32>() {
                            this.edit(cx, |s| set_number_field(s, index, v));
                        }
                    }
                    InputEvent::PressEnter { .. } | InputEvent::Blur => {
                        let text = input.read(cx).value().to_string();
                        if text.is_empty() {
                            let current = get_number_field(&this.settings.read(cx).settings, index);
                            input.update(cx, |state, cx| {
                                state.set_value(current.to_string(), window, cx)
                            });
                        } else if let Ok(v) = text.parse::<u32>() {
                            this.edit(cx, |s| set_number_field(s, index, v));
                        }
                    }
                    _ => {}
                },
            )
            .detach();
        }

        page
    }

    fn drawer_body(&self, tab: Tab, cx: &mut Context<Self>, p: Palette, s: &Settings) -> Div {
        let mut tabs = h_flex().gap_1();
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
            Tab::Background => v_flex()
                .gap_6()
                .child(self.look(cx, p, s))
                .child(self.background(cx, p, s)),
        };
        column().size_full().p_4().child(tabs).child(
            v_flex()
                .id("drawer-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(body.w_full().flex_none()),
        )
    }

    fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        self.settings.update(cx, |model, cx| model.edit(cx, change));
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

        v_flex()
            .id("settings-scroll")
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
                Label::new(title)
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD),
            )
            .child(body.w_full().max_w(px(780.)).flex_none())
            .into_any_element()
    }
}

fn set_number_field(s: &mut Settings, index: usize, value: u32) {
    match index {
        0 => s.timer.focus_minutes = value,
        1 => s.timer.short_break_minutes = value,
        2 => s.timer.long_break_minutes = value,
        3 => s.timer.sessions_per_cycle = value,
        _ => {}
    }
}

fn get_number_field(s: &Settings, index: usize) -> u32 {
    match index {
        0 => s.timer.focus_minutes,
        1 => s.timer.short_break_minutes,
        2 => s.timer.long_break_minutes,
        3 => s.timer.sessions_per_cycle,
        _ => 0,
    }
}
