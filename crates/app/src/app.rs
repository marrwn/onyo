//! Root view: the animated, collapsible sidebar plus the current page.

use std::time::Duration;

use gpui_kit::*;
use studyroom_core::Palette;

use crate::analytics_view::AnalyticsView;
use crate::fonts;
use crate::model::SettingsModel;
use crate::sessions_model::SessionsModel;
use crate::settings_view::SettingsPage;
use crate::timer_view::TimerView;
use crate::ui::icon;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Analytics,
    Settings,
}

const SIDEBAR_EXPANDED: f32 = 200.0;
const SIDEBAR_COLLAPSED: f32 = 60.0;

pub struct AppView {
    settings: Entity<SettingsModel>,
    sessions: Entity<SessionsModel>,
    page: Page,
    timer: Entity<TimerView>,
    analytics: Entity<AnalyticsView>,
    settings_page: Entity<SettingsPage>,
}

impl AppView {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = cx.new(|_| SettingsModel::load());
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();

        // The session log is shared: the timer writes, Analytics reads.
        let sessions = cx.new(|_| SessionsModel::open());
        let timer = cx.new(|cx| TimerView::new(settings.clone(), sessions.clone(), cx));
        let analytics = cx.new(|cx| AnalyticsView::new(settings.clone(), sessions.clone(), cx));
        // The settings page owns text inputs, which need a window to exist.
        let settings_page = cx.new(|cx| SettingsPage::new(settings.clone(), cx));

        Self {
            settings,
            sessions,
            page: Page::Home,
            timer,
            analytics,
            settings_page,
        }
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (p, collapsed, font) = {
            let model = self.settings.read(cx);
            (
                model.palette(),
                model.settings.ui.sidebar_collapsed,
                fonts::family(model.settings.appearance.font),
            )
        };
        let page = self.page;

        let content = match page {
            Page::Home => self.timer.clone().into_any_element(),
            Page::Analytics => self.analytics.clone().into_any_element(),
            Page::Settings => self.settings_page.clone().into_any_element(),
        };

        let (from, to) = if collapsed {
            (SIDEBAR_EXPANDED, SIDEBAR_COLLAPSED)
        } else {
            (SIDEBAR_COLLAPSED, SIDEBAR_EXPANDED)
        };

        let sidebar = div()
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .overflow_hidden()
            .py_3()
            .gap_2()
            .bg(rgb(p.rail_bg))
            .child(
                nav_item(
                    "nav-toggle",
                    if collapsed { "expand" } else { "collapse" },
                    "Collapse",
                    false,
                    collapsed,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings
                        .update(cx, |model, cx| model.toggle_sidebar(cx));
                })),
            )
            .child(
                nav_item(
                    "nav-home",
                    "clock",
                    "Timer",
                    page == Page::Home,
                    collapsed,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.page = Page::Home;
                    cx.notify();
                })),
            )
            .child(
                nav_item(
                    "nav-analytics",
                    "chart",
                    "Analytics",
                    page == Page::Analytics,
                    collapsed,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.page = Page::Analytics;
                    this.sessions.update(cx, |model, cx| model.refresh(cx));
                    cx.notify();
                })),
            )
            .child(div().flex_1())
            .child(
                nav_item(
                    "nav-settings",
                    "sliders",
                    "Settings",
                    page == Page::Settings,
                    collapsed,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.page = Page::Settings;
                    cx.notify();
                })),
            )
            // Slide the width. The id changes on toggle, which replays it.
            .with_animation(
                ("sidebar", collapsed as usize),
                Animation::new(Duration::from_millis(180)).with_easing(ease_in_out),
                move |el, t| el.w(px(from + (to - from) * t)),
            );

        // Fade the page in whenever you switch.
        let body = div()
            .flex()
            .flex_1()
            .h_full()
            .child(content)
            .with_animation(
                ("page", page as usize),
                Animation::new(Duration::from_millis(220)).with_easing(ease_in_out),
                |el, t| el.opacity(t),
            );

        div()
            .flex()
            .size_full()
            .font_family(font)
            .bg(rgb(p.window_bg))
            .text_color(rgb(p.text))
            .child(sidebar)
            .child(body)
    }
}

/// One sidebar row: icon always, label only when expanded.
fn nav_item(
    id: &'static str,
    name: &str,
    label: &'static str,
    active: bool,
    collapsed: bool,
    p: Palette,
) -> Stateful<Div> {
    let (bg, fg) = if active {
        (rgb(p.surface), rgb(p.accent))
    } else {
        (rgba(0x00000000), rgb(p.muted_text))
    };

    let mut row = div()
        .id(id)
        .flex()
        .items_center()
        .gap_3()
        .mx_2()
        .px_3()
        .h(px(44.))
        .rounded_xl()
        .cursor_pointer()
        .bg(bg)
        .text_color(fg)
        .hover(|style| style.opacity(0.75))
        .child(icon(name, 20., fg));

    if collapsed {
        row = row.justify_center();
    } else {
        row = row.child(label);
    }
    row
}
