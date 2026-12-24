//! The Home page: the focus timer panel.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui_kit::*;
use studyroom_core::{format_mm_ss, BackgroundKind, PhaseEnd, Timer};

use crate::model::SettingsModel;
use crate::sessions_model::SessionsModel;
use crate::ui::{avatar, icon, round_button};
use crate::wallpaper;

pub struct TimerView {
    settings: Entity<SettingsModel>,
    sessions: Entity<SessionsModel>,
    timer: Timer,
    /// Clock epoch: the timer takes "time since app start" as `Duration`.
    epoch: Instant,
    /// Last text we rendered, so we only repaint when the display changes
    /// (about once per second) instead of on every tick. Keeps idle CPU low.
    shown: String,
    /// Processed wallpaper file currently on screen.
    wallpaper: Option<PathBuf>,
    /// (source image, blur) we last asked for.
    wallpaper_key: Option<(String, u32)>,
}

impl TimerView {
    pub fn new(
        settings: Entity<SettingsModel>,
        sessions: Entity<SessionsModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        // Apply new durations and repaint when settings change.
        cx.observe(&settings, |view, settings, cx| {
            let config = settings.read(cx).settings.timer.to_config();
            let auto_start = settings.read(cx).settings.timer.auto_start_next;
            view.timer.set_config(config);
            view.timer.set_auto_start(auto_start);
            view.refresh_wallpaper(cx);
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
        let auto_start = settings.read(cx).settings.timer.auto_start_next;
        let mut timer = Timer::new(config);
        timer.set_auto_start(auto_start);
        let mut view = Self {
            settings,
            sessions,
            timer,
            epoch: Instant::now(),
            shown: String::new(),
            wallpaper: None,
            wallpaper_key: None,
        };
        view.refresh_wallpaper(cx);
        view
    }

    /// Re-process the wallpaper in the background if image or blur changed.
    fn refresh_wallpaper(&mut self, cx: &mut Context<Self>) {
        let key = {
            let bg = &self.settings.read(cx).settings.background;
            match (bg.kind, &bg.image_path) {
                (BackgroundKind::Image, Some(path)) => Some((path.clone(), bg.blur)),
                _ => None,
            }
        };
        if key == self.wallpaper_key {
            return;
        }
        self.wallpaper_key = key.clone();
        let Some((source, blur)) = key.clone() else {
            self.wallpaper = None;
            return;
        };

        let job = cx
            .background_executor()
            .spawn(async move { wallpaper::prepare(source.as_ref(), blur) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |view, cx| {
                // Ignore results that a newer choice has replaced.
                if view.wallpaper_key != key {
                    return;
                }
                match result {
                    Ok(path) => view.wallpaper = Some(path),
                    Err(e) => {
                        eprintln!("wallpaper: {e}");
                        view.wallpaper = None;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn now(&self) -> Duration {
        self.epoch.elapsed()
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let now = self.now();
        if let Some(end) = self.timer.update(now) {
            self.on_phase_end(end, cx);
            cx.notify();
            return;
        }
        let label = format_mm_ss(self.timer.remaining(now));
        if label != self.shown {
            cx.notify();
        }
    }

    /// One place for everything that happens when a phase ends: log it, then
    /// chime if the user wants that. Auto-start is the timer's own business.
    fn on_phase_end(&mut self, end: PhaseEnd, cx: &mut Context<Self>) {
        self.sessions.update(cx, |model, cx| model.record(&end, cx));
        if self.settings.read(cx).settings.timer.sound {
            crate::sound::play_phase_end();
        }
    }
}

impl Render for TimerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (p, dim) = {
            let model = self.settings.read(cx);
            (model.palette(), model.settings.background.dim)
        };

        let now = self.now();
        let label = format_mm_ss(self.timer.remaining(now));
        self.shown = label.clone();

        let running = self.timer.is_running();
        let phase = self.timer.phase().label();
        let progress = self.timer.progress(now);

        // Main panel: surface color, then (optionally) wallpaper and scrim,
        // then the content. Later children paint on top.
        let mut panel = div()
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
            .gap_4();

        if let Some(path) = &self.wallpaper {
            // The scrim uses the theme's panel color, so it darkens dark
            // themes and lightens light ones, keeping text readable.
            let scrim = (p.surface << 8) | (dim * 255 / 100);
            panel = panel
                .child(
                    img(path.clone())
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded_xl()
                        .object_fit(ObjectFit::Cover),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded_xl()
                        .bg(rgba(scrim)),
                );
        }

        let controls = div()
            .flex()
            .items_center()
            .gap_5()
            .child(
                round_button("reset", "reset", 44., rgba(0x00000055), rgb(p.text)).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.timer.reset();
                        cx.notify();
                    }),
                ),
            )
            .child(
                round_button(
                    "toggle",
                    if running { "pause" } else { "play" },
                    68.,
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
                round_button("skip", "skip", 44., rgba(0x00000055), rgb(p.text)).on_click(
                    cx.listener(|this, _, _, cx| {
                        let now = this.now();
                        let end = this.timer.skip(now);
                        this.on_phase_end(end, cx);
                        cx.notify();
                    }),
                ),
            );

        panel
            // Phase badge.
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py_1()
                    .rounded_full()
                    .bg(rgba(0x00000055))
                    .child(div().size(px(8.)).rounded_full().bg(rgb(if running {
                        p.accent
                    } else {
                        p.muted_text
                    })))
                    .child(div().text_size(px(13.)).child(phase)),
            )
            .child(
                div()
                    .text_size(px(140.))
                    .font_weight(FontWeight::BOLD)
                    .child(label),
            )
            // Progress through the current phase.
            .child(
                div()
                    .w(px(360.))
                    .h(px(6.))
                    .rounded_full()
                    .bg(rgba(0x00000055))
                    .child(
                        div()
                            .h_full()
                            .w(px(360. * progress))
                            .rounded_full()
                            .bg(rgb(p.accent)),
                    ),
            )
            .child(controls)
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
            // Bottom-right: mini music card (not wired up yet).
            .child(
                div()
                    .absolute()
                    .right_4()
                    .bottom_4()
                    .flex()
                    .items_center()
                    .gap_3()
                    .p_3()
                    .rounded_xl()
                    .bg(rgba(0x00000088))
                    .child(
                        div()
                            .size(px(52.))
                            .rounded_lg()
                            .bg(rgb(p.accent))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("music", 24., rgb(p.on_accent()))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .text_color(rgb(0xffffff))
                            .child(div().text_size(px(13.)).child("Music coming soon"))
                            .child(
                                div()
                                    .flex()
                                    .gap_3()
                                    .child(icon("back", 16., rgb(0xaaaaaa)))
                                    .child(icon("play", 16., rgb(0xaaaaaa)))
                                    .child(icon("skip", 16., rgb(0xaaaaaa))),
                            ),
                    ),
            )
    }
}
