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
            // Must run before any component or window is created.
            gpui_kit::init(cx);

            // Opened directly rather than through `gpui_kit::open_window`:
            // that helper mounts a Root with the theme background, and an
            // opaque Root hides the glass effect. `Root` implements `Styled`,
            // so a transparent Root is supported — the docs say to construct
            // Root yourself when the window needs to configure it.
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
                // Root must stay the first-level view. Transparent keeps the
                // glass effect; dialogs, sheets and notifications still render
                // above the app view.
                cx.new(|cx| Root::new(view, window, cx).bg(rgba(0x00000000)))
            })
            .detach_and_log_err(cx);
        });
}
