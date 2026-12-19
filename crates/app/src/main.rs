//! Milestone 1+2: the Figma layout with a working local timer.
//!
//! NOTE: written against the gpui-kit 1.x README example. GPUI's API moves
//! fast; if something doesn't compile, the fix is usually a small signature
//! change. Compare with the `hello_world` example in the gpui-kit repo.

use std::time::{Duration, Instant};

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;
use studyroom_core::{format_mm_ss, LoadOutcome, PhaseEnd, Settings, Timer};

/// Where the settings file lives: the OS config directory.
/// Linux: ~/.config/studyroom/settings.toml
fn settings_path() -> Option<std::path::PathBuf> {
    directories::ProjectDirs::from("", "", "studyroom")
        .map(|dirs| dirs.config_dir().join("settings.toml"))
}

struct TimerView {
    /// Step B will read colors, font and background from here.
    #[allow(dead_code)]
    settings: Settings,
    timer: Timer,
    /// Clock epoch: the timer takes "time since app start" as `Duration`.
    epoch: Instant,
    /// Last text we rendered, so we only repaint when the display changes
    /// (about once per second) instead of on every tick. Keeps idle CPU low.
    shown: String,
}

impl TimerView {
    fn new(cx: &mut Context<Self>) -> Self {
        // Background loop: poll 5x per second, repaint only when needed.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            if this.update(cx, |view, cx| view.tick(cx)).is_err() {
                break; // the view was dropped (window closed)
            }
        })
        .detach();

        let settings = match settings_path() {
            Some(path) => {
                let (settings, outcome) = Settings::load(&path);
                println!("settings: {:?} ({})", outcome, path.display());
                if outcome == LoadOutcome::Missing {
                    // First run: write the defaults so the file exists to edit.
                    if let Err(e) = settings.save(&path) {
                        eprintln!("could not save settings: {e}");
                    }
                }
                settings
            }
            None => Settings::default(),
        };

        Self {
            timer: Timer::new(settings.timer.to_config()),
            settings,
            epoch: Instant::now(),
            shown: String::new(),
        }
    }

    fn now(&self) -> Duration {
        self.epoch.elapsed()
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let now = self.now();
        if let Some(end) = self.timer.update(now) {
            self.on_phase_end(end);
            cx.notify();
            return;
        }
        let label = format_mm_ss(self.timer.remaining(now));
        if label != self.shown {
            cx.notify();
        }
    }

    fn on_phase_end(&mut self, end: PhaseEnd) {
        // Milestone 4: write focus phases to the local SQLite sessions table.
        println!("phase ended: {:?}", end);
    }
}

impl Render for TimerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = self.now();
        let label = format_mm_ss(self.timer.remaining(now));
        self.shown = label.clone();

        let running = self.timer.is_running();
        let phase = self.timer.phase().label();

        // Outer shell: dark background, slim side rail + main panel.
        div()
            .flex()
            .size_full()
            .bg(rgb(0x1e1e1e))
            .text_color(rgb(0xffffff))
            .child(side_rail())
            .child(
                // Main panel. The wallpaper (milestone 3) will go behind the
                // children; for now it's a flat color with the gold border.
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .m_2()
                    .rounded_xl()
                    .border_4()
                    .border_color(rgb(0x5c4a1e))
                    .bg(rgb(0x3a2f1e))
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .child(div().text_size(px(14.)).child(phase))
                    .child(
                        div()
                            .text_size(px(120.))
                            .font_weight(FontWeight::BOLD)
                            .child(label),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(
                                Button::new("toggle")
                                    .primary()
                                    .label(if running { "Pause" } else { "Start" })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let now = this.now();
                                        this.timer.toggle(now);
                                        cx.notify();
                                    })),
                            )
                            .child(Button::new("skip").label("Skip").on_click(cx.listener(
                                |this, _, _, cx| {
                                    let now = this.now();
                                    let end = this.timer.skip(now);
                                    this.on_phase_end(end);
                                    cx.notify();
                                },
                            ))),
                    )
                    // Bottom-left: avatar roster placeholder (solo for now).
                    .child(
                        div()
                            .absolute()
                            .left_4()
                            .bottom_4()
                            .flex()
                            .gap_2()
                            .child(avatar(0x888888))
                            .child(avatar(0xaa5555)),
                    )
                    // Bottom-right: mini music player placeholder.
                    .child(
                        div()
                            .absolute()
                            .right_4()
                            .bottom_4()
                            .w(px(240.))
                            .h(px(72.))
                            .rounded_lg()
                            .bg(rgb(0x00000066))
                            .p_2()
                            .child("Music (milestone 8)"),
                    ),
            )
    }
}

fn side_rail() -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .w(px(56.))
        .h_full()
        .items_center()
        .gap_4()
        .py_4()
        .bg(rgb(0x111111))
        .child("Home")
        .child("Friends")
}

fn avatar(color: u32) -> impl IntoElement {
    div().size(px(32.)).rounded_full().bg(rgb(color))
}

fn main() {
    gpui_kit::application().run(move |cx| {
        // Must run before any component is used.
        gpui_kit::init(cx);

        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| TimerView::new(cx))
        })
        .detach_and_log_err(cx);
    });
}
