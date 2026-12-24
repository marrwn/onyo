//! Boot only. Everything else lives in the modules below.

mod analytics_view;
mod app;
mod assets;
mod fonts;
mod model;
mod sessions_model;
mod settings_view;
mod sound;
mod timer_view;
mod ui;
mod wallpaper;

use gpui_kit::*;

fn main() {
    gpui_kit::application()
        // Our own icons, falling back to the kit's bundled ones.
        .with_assets(assets::Assets)
        .run(move |cx| {
            // Must run before any component is used.
            gpui_kit::init(cx);
            // Our bundled fonts, so the window looks the same everywhere.
            fonts::install(cx);

            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| app::AppView::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
