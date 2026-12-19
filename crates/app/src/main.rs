//! Milestones 1-3B: Figma layout, working timer, settings file, theme presets.
//!
//! NOTE: written against the gpui-kit 1.x README example. GPUI's API moves
//! fast; if something doesn't compile, the fix is usually a small signature
//! change.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui_kit::component::*;
use gpui_kit::*;
use studyroom_core::{format_mm_ss, LoadOutcome, Palette, PhaseEnd, Settings, Timer};

/// Where the settings file lives: the OS config directory.
/// Linux: ~/.config/studyroom/settings.toml
fn settings_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "studyroom")
        .map(|dirs| dirs.config_dir().join("settings.toml"))
}

struct TimerView {
    settings: Settings,
    settings_path: Option<PathBuf>,
    /// Resolved from settings.appearance (preset + overrides).
    palette: Palette,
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

        let path = settings_path();
        let settings = match &path {
            Some(path) => {
                let (settings, outcome) = Settings::load(path);
                println!("settings: {:?} ({})", outcome, path.display());
                if outcome == LoadOutcome::Missing {
                    // First run: write the defaults so the file exists to edit.
                    if let Err(e) = settings.save(path) {
                        eprintln!("could not save settings: {e}");
                    }
                }
                settings
            }
            None => Settings::default(),
        };

        Self {
            palette: Palette::resolve(&settings.appearance),
            timer: Timer::new(settings.timer.to_config()),
            settings,
            settings_path: path,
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

    /// Temporary dev control until the settings screen exists.
    fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        let next = self.settings.appearance.theme.next();
        self.settings.appearance.theme = next;
        self.palette = Palette::resolve(&self.settings.appearance);
        if let Some(path) = &self.settings_path {
            if let Err(e) = self.settings.save(path) {
                eprintln!("could not save settings: {e}");
            }
        }
        cx.notify();
    }
}

impl Render for TimerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = self.now();
        let label = format_mm_ss(self.timer.remaining(now));
        self.shown = label.clone();

        let p = self.palette;
        let running = self.timer.is_running();
        let phase = self.timer.phase().label();
        let theme_label = format!("Theme: {}", self.settings.appearance.theme.label());

        div()
            .flex()
            .size_full()
            .bg(rgb(p.window_bg))
            .text_color(rgb(p.text))
            .child(side_rail(p))
            .child(
                // Main panel. The wallpaper (step D) will go behind the
                // children; for now it's the preset's surface color.
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .m_2()
                    .rounded_xl()
                    .border_4()
                    .border_color(rgb(p.panel_border))
                    .bg(rgb(p.surface))
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(rgb(p.muted_text))
                            .child(phase),
                    )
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
                                pill(
                                    "toggle",
                                    if running { "Pause" } else { "Start" },
                                    rgb(p.accent),
                                    rgb(p.on_accent()),
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        let now = this.now();
                                        this.timer.toggle(now);
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                pill("skip", "Skip", rgba(0x00000040), rgb(p.text)).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        let now = this.now();
                                        let end = this.timer.skip(now);
                                        this.on_phase_end(end);
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(
                                pill("theme", &theme_label, rgba(0x00000040), rgb(p.text))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cycle_theme(cx);
                                    })),
                            ),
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
                            .bg(rgba(0x00000066))
                            .text_color(rgb(p.muted_text))
                            .p_2()
                            .child("Music (milestone 8)"),
                    ),
            )
    }
}

/// A themed button. Attach `.on_click(...)` at the call site.
fn pill(id: &'static str, label: &str, bg: Rgba, fg: Rgba) -> Stateful<Div> {
    div()
        .id(id)
        .px_4()
        .py_2()
        .rounded_lg()
        .bg(bg)
        .text_color(fg)
        .cursor_pointer()
        .hover(|style| style.opacity(0.85))
        .child(label.to_string())
}

fn side_rail(p: Palette) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .w(px(56.))
        .h_full()
        .items_center()
        .gap_4()
        .py_4()
        .bg(rgb(p.rail_bg))
        .text_color(rgb(p.muted_text))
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
