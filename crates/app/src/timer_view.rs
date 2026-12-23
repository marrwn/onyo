//! The Home page: the focus timer panel.

use std::time::{Duration, Instant};

use gpui_kit::*;
use studyroom_core::{format_mm_ss, PhaseEnd, Timer};

use crate::model::SettingsModel;
use crate::ui::{avatar, pill};

pub struct TimerView {
    settings: Entity<SettingsModel>,
    timer: Timer,
    /// Clock epoch: the timer takes "time since app start" as `Duration`.
    epoch: Instant,
    /// Last text we rendered, so we only repaint when the display changes
    /// (about once per second) instead of on every tick. Keeps idle CPU low.
    shown: String,
}

impl TimerView {
    pub fn new(settings: Entity<SettingsModel>, cx: &mut Context<Self>) -> Self {
        // Apply new durations and repaint when settings change.
        cx.observe(&settings, |view, settings, cx| {
            let config = settings.read(cx).settings.timer.to_config();
            view.timer.set_config(config);
            cx.notify();
        })
        .detach();

        // Background loop: poll 5x per second, repaint only when needed.
        // It keeps running while another page is showing, so the timer
        // never pauses just because you opened Settings.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            if this.update(cx, |view, cx| view.tick(cx)).is_err() {
                break; // the view was dropped (window closed)
            }
        })
        .detach();

        let config = settings.read(cx).settings.timer.to_config();
        Self {
            settings,
            timer: Timer::new(config),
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
        let p = self.settings.read(cx).palette();

        let now = self.now();
        let label = format_mm_ss(self.timer.remaining(now));
        self.shown = label.clone();

        let running = self.timer.is_running();
        let phase = self.timer.phase().label();

        // Main panel. The wallpaper (step D) will go behind the children;
        // for now it's the preset's surface color.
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
                        .on_click(cx.listener(|this, _, _, cx| {
                            let now = this.now();
                            this.timer.toggle(now);
                            cx.notify();
                        })),
                    )
                    .child(
                        pill("skip", "Skip", rgba(0x00000040), rgb(p.text)).on_click(cx.listener(
                            |this, _, _, cx| {
                                let now = this.now();
                                let end = this.timer.skip(now);
                                this.on_phase_end(end);
                                cx.notify();
                            },
                        )),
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
            )
    }
}
