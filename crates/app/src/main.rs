//! Boot only. Everything else lives in the modules below.
#![windows_subsystem = "windows"]

mod app;
mod assets;
mod chime;
mod discord;
mod friends;
mod history;
mod lyrics;
mod model;
mod music;
mod rooms;
mod settings_view;
mod stats_view;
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

            // Opened directly (not through the kit's wrapper, which paints an
            // opaque background and would hide the glass effect).
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Onyo".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),

                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1200.), px(900.)),
                    cx,
                ))),

                window_min_size: Some(size(px(900.), px(600.))),
                ..Default::default()
            };
            cx.open_window(options, |_, cx| cx.new(|cx| app::AppView::new(cx)))
                .detach_and_log_err(cx);
        });
}
