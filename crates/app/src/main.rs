//! Boot only. Everything else lives in the modules below.

mod app;
mod model;
mod settings_view;
mod timer_view;
mod ui;

use gpui_kit::*;

fn main() {
    gpui_kit::application()
        // Bundles the Lucide icon set used by the sidebar.
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            // Must run before any component is used.
            gpui_kit::init(cx);

            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| app::AppView::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
