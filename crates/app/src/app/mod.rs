//! Root view: in-app title bar, glassy hideable sidebar, current page.

use std::time::Duration;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;
use studyroom_core::{best_text_on, Palette};

use crate::design::icons::icon;
use crate::features::discord::presence::DiscordPage;
use crate::features::friends::view::FriendsPage;
use crate::features::rooms::view::RoomsPage;
use crate::features::settings::view::{Section, SettingsPage};
use crate::features::stats::view::StatsPage;
use crate::features::timer::view::TimerView;
use crate::shared::settings::{is_dark, SettingsModel};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Stats,
    Friends,
    Rooms,
    Settings,
}

const SIDEBAR_WIDTH: f32 = 220.0;
const PANEL_WIDTH: f32 = 420.0;

// Title bar: a thin top edge with two tabs hanging from it.
const EDGE: f32 = 8.0; // same thickness as the other sides of the frame
const TAB_H: f32 = 40.0;
const LEFT_TAB: f32 = 76.0;
const RIGHT_TAB: f32 = 120.0;
const TAB_RADIUS: f32 = 14.0;

pub struct AppView {
    settings: Entity<SettingsModel>,
    page: Page,
    timer: Entity<TimerView>,
    settings_page: Entity<SettingsPage>,
    stats_page: Entity<StatsPage>,
    friends_page: Entity<FriendsPage>,
    rooms_page: Entity<RoomsPage>,
    /// Glass setting last sent to the OS window.
    applied_glass: Option<bool>,
    /// Light or dark last given to the kit's own components (menus).
    applied_dark: Option<bool>,
    /// The sidebar is showing the timer settings instead of the pages.
    customize: bool,
    /// Sidebar width before and after the latest change, for the animation.
    width_from: f32,
    width_to: f32,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = cx.new(|_| SettingsModel::load());
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        let timer = cx.new(|cx| TimerView::new(settings.clone(), cx));
        let settings_page = cx.new(|cx| SettingsPage::new(settings.clone(), cx));
        let stats_page = cx.new(|cx| StatsPage::new(settings.clone(), cx));
        let friends_page = cx.new(|cx| FriendsPage::new(settings.clone(), timer.clone(), cx));
        let rooms_page = cx.new(|cx| RoomsPage::new(settings.clone(), timer.clone(), window, cx));
        // It also sends the presence; the settings page keeps it alive.
        let discord = cx.new(|cx| DiscordPage::new(settings.clone(), timer.clone(), cx));
        settings_page.update(cx, |page, _| page.discord = Some(discord));
        let width = if settings.read(cx).settings.ui.sidebar_collapsed {
            0.
        } else {
            SIDEBAR_WIDTH
        };
        Self {
            customize: false,
            width_from: width,
            width_to: width,
            stats_page,
            friends_page,
            rooms_page,
            settings,
            page: Page::Home,
            timer,
            settings_page,
            applied_glass: None,
            applied_dark: None,
        }
    }

    /// The two title bar tabs, drawn over the top of the page area.
    fn title_bar(&self, frame: Rgba, text: Rgba, cx: &mut Context<Self>) -> Div {
        let left = div()
            .absolute()
            .top_0()
            .left_0()
            .flex()
            .items_center()
            .justify_center()
            .gap_3()
            .w(px(LEFT_TAB))
            .h(px(TAB_H))
            .child(
                div()
                    .id("toggle-sidebar")
                    .occlude()
                    .cursor_pointer()
                    .tooltip(|window, cx| Tooltip::new("Toggle sidebar").build(window, cx))
                    .child(icon("panel", 18., text))
                    .on_click(cx.listener(|this, _, _, cx| {
                        // While customizing, this button just closes the panel.
                        if this.customize && this.page == Page::Home {
                            this.customize = false;
                            cx.notify();
                        } else {
                            this.settings.update(cx, |m, cx| m.toggle_sidebar(cx));
                        }
                    })),
            )
            .child(
                div()
                    .id("toggle-customize")
                    .occlude()
                    .cursor_pointer()
                    .tooltip(|window, cx| Tooltip::new("Timer settings").build(window, cx))
                    .child(icon("brush", 18., text))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.customize = !(this.customize && this.page == Page::Home);
                        this.page = Page::Home;
                        cx.notify();
                    })),
            );
        let right = div()
            .absolute()
            .top_0()
            .right_0()
            .flex()
            .w(px(RIGHT_TAB))
            .h(px(TAB_H))
            .child(window_button("shrink", WindowControlArea::Min, text))
            .child(window_button("fullscreen", WindowControlArea::Max, text))
            .child(window_button("win-close", WindowControlArea::Close, text));

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        paint_tab(bounds, LEFT_TAB, false, frame, window);
                        paint_tab(bounds, RIGHT_TAB, true, frame, window);
                    },
                )
                .absolute()
                .size_full(),
            )
            // Drag strip between the tabs.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(LEFT_TAB))
                    .right(px(RIGHT_TAB))
                    .h(px(20.))
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(left)
            .child(right)
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let system_dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        self.settings.update(cx, |m, _| m.system_dark = system_dark);
        let (font, font_size) = {
            let ui = &self.settings.read(cx).settings.ui;
            (ui.font.clone(), ui.font_size as f32)
        };
        let (p, hidden, glass) = {
            let ui = &self.settings.read(cx).settings.ui;
            let p = self.settings.read(cx).palette();
            (p, ui.sidebar_collapsed, ui.glass)
        };
        if self.applied_glass != Some(glass) {
            window.set_background_appearance(if glass {
                WindowBackgroundAppearance::Blurred
            } else {
                WindowBackgroundAppearance::Opaque
            });
            self.applied_glass = Some(glass);
        }

        let dark = is_dark(p);
        if self.applied_dark != Some(dark) {
            let mode = if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            };
            Theme::change(mode, Some(window), cx);
            self.applied_dark = Some(dark);
        }

        let page = self.page;
        let content = match page {
            Page::Home => self.timer.clone().into_any_element(),
            Page::Settings => self.settings_page.clone().into_any_element(),
            Page::Stats => self.stats_page.clone().into_any_element(),
            Page::Friends => self.friends_page.clone().into_any_element(),
            Page::Rooms => self.rooms_page.clone().into_any_element(),
        };
        let frame = p.panel_border;
        let frame_text = rgb(best_text_on(frame));

        // Translucent when glassy, so the OS blur shows through.
        let alpha = if glass { 0xb0 } else { 0xff };
        let customize = self.customize && page == Page::Home;
        let target = if customize {
            PANEL_WIDTH
        } else if hidden {
            0.
        } else {
            SIDEBAR_WIDTH
        };
        if target != self.width_to {
            self.width_from = self.width_to;
            self.width_to = target;
        }
        let (from, to) = (self.width_from, self.width_to);
        let mut sidebar = div()
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .overflow_hidden()
            .py_3()
            .gap_1()
            .bg(rgba((p.rail_bg << 8) | alpha));
        if customize {
            let panel = self.timer.read(cx).settings_panel();
            sidebar = sidebar.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .w(px(PANEL_WIDTH))
                    .child(panel),
            );
        } else if page == Page::Settings {
            let current = self.settings_page.read(cx).section;
            sidebar = sidebar.child(nav_item("nav-back", "back", "Back", false, p).on_click(
                cx.listener(|this, _, _, cx| {
                    this.page = Page::Home;
                    cx.notify();
                }),
            ));
            for (id, icon_name, label, section) in [
                ("nav-general", "sliders", "General", Section::General),
                ("nav-timer", "timer", "Timer", Section::Timer),
                ("nav-discord", "discord", "Discord", Section::Discord),
                ("nav-changelog", "notepad", "Changelog", Section::Changelog),
                ("nav-about", "info", "About", Section::About),
            ] {
                sidebar = sidebar.child(
                    nav_item(id, icon_name, label, current == section, p).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.settings_page.update(cx, |page, cx| {
                                page.section = section;
                                cx.notify();
                            });
                            cx.notify();
                        },
                    )),
                );
            }
        } else {
            sidebar =
                sidebar
                    .child(
                        nav_item("nav-home", "timer", "Timer", page == Page::Home, p).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.page = Page::Home;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        nav_item("nav-stats", "user-check", "Profile", page == Page::Stats, p)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.page = Page::Stats;
                                this.stats_page.update(cx, |stats, cx| stats.refresh(cx));
                                cx.notify();
                            })),
                    )
                    .child(
                        nav_item("nav-friends", "users", "Friends", page == Page::Friends, p)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.page = Page::Friends;
                                this.friends_page.update(cx, |friends, cx| friends.sync(cx));
                                cx.notify();
                            })),
                    )
                    .child(
                        nav_item("nav-rooms", "confetti", "Rooms", page == Page::Rooms, p)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.page = Page::Rooms;
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        nav_item("nav-settings", "gear", "Settings", false, p).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.page = Page::Settings;
                                cx.notify();
                            }),
                        ),
                    );
        }
        let sidebar = sidebar.with_animation(
            ("sidebar", to as usize),
            Animation::new(Duration::from_millis(180)).with_easing(ease_in_out),
            move |el, t| el.w(px(from + (to - from) * t)),
        );

        // Hidden in fullscreen, leaving only the thin top edge.
        let title_bar =
            (!window.is_fullscreen()).then(|| self.title_bar(rgb(frame), frame_text, cx));

        let page_area = div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(content)
            .with_animation(
                ("page", page as usize),
                Animation::new(Duration::from_millis(220)).with_easing(ease_in_out),
                |el, t| el.opacity(t),
            );

        let mut root = div();
        if !font.is_empty() {
            root = root.font_family(font);
        }
        root.text_size(px(font_size))
            .on_key_down(cx.listener(|_, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.key.as_str() == "f11"
                    && !key.modifiers.control
                    && !key.modifiers.alt
                    && !key.modifiers.platform
                {
                    window.toggle_fullscreen();
                    cx.notify();
                }
            }))
            .flex()
            .size_full()
            .text_color(rgb(p.text))
            .child(sidebar)
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .bg(rgb(frame))
                    .child(div().flex_none().h(px(EDGE)))
                    .child(page_area)
                    // Last, so it draws over the page.
                    .children(title_bar),
            )
    }
}

/// One tab with inverse curves into the frame. `mirror` puts it on the right.
fn paint_tab(bounds: Bounds<Pixels>, width: f32, mirror: bool, color: Rgba, window: &mut Window) {
    const K: f32 = 0.5523; // cubic approximation of a quarter circle
    let at = |x: f32, y: f32| {
        let x = if mirror {
            bounds.size.width - px(x)
        } else {
            px(x)
        };
        point(bounds.origin.x + x, bounds.origin.y + px(y))
    };
    let turn = |p: &mut PathBuilder, a: Point<Pixels>, c: Point<Pixels>, b: Point<Pixels>| {
        p.line_to(a);
        p.cubic_bezier_to(b, a + (c - a) * K, b + (c - b) * K);
    };
    let (e, h, r, w) = (EDGE, TAB_H, TAB_RADIUS, width);

    let mut p = PathBuilder::fill();
    p.move_to(at(0., 0.));
    p.line_to(at(w + r, 0.));
    turn(&mut p, at(w + r, e), at(w, e), at(w, e + r));
    turn(&mut p, at(w, h - r), at(w, h), at(w - r, h));
    turn(&mut p, at(e + r, h), at(e, h), at(e, h + r));
    p.line_to(at(0., h + r));
    p.close();

    if let Ok(path) = p.build() {
        window.paint_path(path, color);
    }
}

/// On Windows the OS performs these from the control area (with snap
/// layouts). Elsewhere we handle the click ourselves.
fn window_button(name: &'static str, area: WindowControlArea, color: Rgba) -> Stateful<Div> {
    let button = div()
        .id(name)
        .flex()
        .items_center()
        .justify_center()
        .w(px(RIGHT_TAB / 3.))
        .h_full()
        .window_control_area(area)
        .tooltip(move |window, cx| {
            let label = match name {
                "win-min" => "Minimize",
                "win-max" if window.is_maximized() => "Restore",
                "win-max" => "Maximize",
                _ => "Close",
            };
            Tooltip::new(label).build(window, cx)
        })
        .child(icon(name, 16., color));
    if cfg!(target_os = "windows") {
        return button;
    }
    button.on_click(move |_, window, _| match name {
        "win-min" => window.minimize_window(),
        "win-max" => window.zoom_window(),
        _ => window.remove_window(),
    })
}

fn nav_item(
    id: &'static str,
    name: &str,
    label: &'static str,
    active: bool,
    p: Palette,
) -> Stateful<Div> {
    let fg = rgb(if active { p.text } else { p.muted_text });
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_3()
        .mx_2()
        .px_3()
        .h(px(38.))
        .rounded_lg()
        .cursor_pointer()
        .bg(rgba(if active { 0xffffff1c } else { 0x00000000 }))
        .text_color(fg)
        .hover(|s| s.bg(rgba(0xffffff12)))
        .child(icon(name, 18., fg))
        .child(label)
}
