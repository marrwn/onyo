//! Boot only. Everything else lives in the modules below.
#![windows_subsystem = "windows"]

mod app;
mod assets;
mod design;
mod features;
mod services;
mod shared;

use gpui_kit::component::Root;
use gpui_kit::*;

fn main() {
    // Before anything reads settings, the session or history.
    if let Err(e) = shared::paths::migrate_legacy() {
        eprintln!("could not migrate old files: {e}");
    }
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
            cx.open_window(options, |window, cx| {
                let view = cx.new(|cx| app::AppView::new(window, cx));
                // Kit inputs need a Root; transparent keeps the glass effect.
                cx.new(|cx| Root::new(view, window, cx).bg(transparent_black()))
            })
            .detach_and_log_err(cx);
        });
}
