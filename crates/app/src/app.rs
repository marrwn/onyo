//! Root view: the collapsible sidebar plus the current page.

use gpui_kit::component::*;
use gpui_kit::*;
use studyroom_core::Palette;

use crate::model::SettingsModel;
use crate::settings_view::SettingsPage;
use crate::timer_view::TimerView;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Settings,
}

const SIDEBAR_EXPANDED: f32 = 200.0;
const SIDEBAR_COLLAPSED: f32 = 56.0;

pub struct AppView {
    settings: Entity<SettingsModel>,
    page: Page,
    timer: Entity<TimerView>,
    settings_page: Entity<SettingsPage>,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = cx.new(|_| SettingsModel::load());
        // Re-render (sidebar width, colors) whenever settings change.
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();

        let timer = cx.new(|cx| TimerView::new(settings.clone(), cx));
        // The settings page owns text inputs, which need a window to exist.
        let settings_page = cx.new(|cx| SettingsPage::new(settings.clone(), window, cx));

        Self {
            settings,
            page: Page::Home,
            timer,
            settings_page,
        }
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (p, collapsed) = {
            let model = self.settings.read(cx);
            (model.palette(), model.settings.ui.sidebar_collapsed)
        };
        let page = self.page;

        let content = match page {
            Page::Home => self.timer.clone().into_any_element(),
            Page::Settings => self.settings_page.clone().into_any_element(),
        };

        let sidebar = div()
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .w(px(if collapsed { SIDEBAR_COLLAPSED } else { SIDEBAR_EXPANDED }))
            .py_3()
            .gap_1()
            .bg(rgb(p.rail_bg))
            .child(
                nav_item(
                    "nav-toggle",
                    if collapsed { IconName::PanelLeftOpen } else { IconName::PanelLeftClose },
                    "Collapse",
                    false,
                    collapsed,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.update(cx, |model, cx| model.toggle_sidebar(cx));
                })),
            )
            .child(
                // NOTE: Moon is a placeholder icon for the timer page; swap in
                // a clock/house icon if your gpui-kit version has one.
                nav_item("nav-home", IconName::Moon, "Timer", page == Page::Home, collapsed, p)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.page = Page::Home;
                        cx.notify();
                    })),
            )
            .child(div().flex_1()) // spacer: push Settings to the bottom
            .child(
                nav_item(
                    "nav-settings",
                    IconName::Settings,
                    "Settings",
                    page == Page::Settings,
                    collapsed,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.page = Page::Settings;
                    cx.notify();
                })),
            );

        div()
            .flex()
            .size_full()
            .bg(rgb(p.window_bg))
            .text_color(rgb(p.text))
            .child(sidebar)
            .child(div().flex().flex_1().h_full().child(content))
    }
}

/// One sidebar row: icon always, label only when expanded.
fn nav_item(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    active: bool,
    collapsed: bool,
    p: Palette,
) -> Stateful<Div> {
    let (bg, fg) = if active {
        (rgb(p.surface), rgb(p.text))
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
        .h(px(40.))
        .rounded_lg()
        .cursor_pointer()
        .bg(bg)
        .text_color(fg) // the icon inherits this color
        .hover(|style| style.opacity(0.85))
        .child(Icon::new(icon));

    if collapsed {
        row = row.justify_center();
    } else {
        row = row.child(label);
    }
    row
}
