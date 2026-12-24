//! The Home page: the focus timer panel.

use std::path::PathBuf;
use std::time::{Duration, Instant};
use studyroom_core::Phase;

use gpui_kit::*;
use studyroom_core::{
    format_mm_ss, BackgroundKind, ClockAnchor, ClockStyle, Palette, PhaseEnd, Timer,
};

use crate::chime;
use crate::history::{day_number, History};
use crate::model::SettingsModel;
use crate::music::{app_name, Player};
use crate::ui::{icon, round_button};
use crate::wallpaper;

pub struct TimerView {
    settings: Entity<SettingsModel>,
    timer: Timer,
    /// Clock epoch: the timer takes "time since app start" as `Duration`.
    epoch: Instant,
    /// Last text we rendered, so we only repaint when the display changes
    /// (about once per second) instead of on every tick. Keeps idle CPU low.
    shown: String,
    player: Player,
    /// For keyboard shortcuts.
    focus: FocusHandle,
    /// (day, seconds focused that day), for the daily goal.
    today: (i64, u64),
    /// Processed wallpaper file currently on screen.
    wallpaper: Option<PathBuf>,
    /// (source image, blur) we last asked for.
    wallpaper_key: Option<(String, u32)>,
}

impl TimerView {
    pub fn new(settings: Entity<SettingsModel>, cx: &mut Context<Self>) -> Self {
        // Apply new durations and repaint when settings change.
        cx.observe(&settings, |view, settings, cx| {
            let config = settings.read(cx).settings.timer.to_config();
            view.timer.set_config(config);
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

        let mut view = Self {
            settings,
            timer: Timer::new(config),
            epoch: Instant::now(),
            shown: String::new(),
            player: Player::new(),
            focus: cx.focus_handle(),
            today: load_today(),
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

        let job = cx.background_executor().spawn(async move {
            wallpaper::prepare(source.as_ref(), blur).map(|path| {
                let color = wallpaper::dominant(&path);
                (path, color)
            })
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |view, cx| {
                // Ignore results that a newer choice has replaced.
                if view.wallpaper_key != key {
                    return;
                }
                match result {
                    Ok((path, color)) => {
                        view.wallpaper = Some(path);
                        view.settings.update(cx, |model, cx| {
                            model.wallpaper_color = color;
                            cx.notify();
                        });
                    }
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
        if self.player.tick() {
            cx.notify();
        }
        let now = self.now();
        if let Some(end) = self.timer.update(now) {
            self.on_phase_end(end);
            let timer = &self.settings.read(cx).settings.timer;
            let (ring, auto_start) = (timer.chime, timer.auto_start);
            if ring {
                chime::play();
            }
            if auto_start {
                self.timer.start(now);
            }
            cx.notify();
            return;
        }
        let label = format_mm_ss(self.timer.remaining(now));
        if label != self.shown {
            cx.notify();
        }
    }

    fn music_card(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let white = rgb(0xffffff);
        let button = |id: &'static str, name: &str| {
            div()
                .id(id)
                .p_1()
                .cursor_pointer()
                .hover(|s| s.opacity(0.7))
                .child(icon(name, 18., white))
        };

        let cover = if let Some(path) = self
            .player
            .current
            .as_ref()
            .and_then(|c| c.artwork_path.as_ref())
        {
            div()
                .id("music-refresh")
                .flex()
                .flex_none()
                .size(px(56.))
                .rounded_lg()
                .overflow_hidden()
                .cursor_pointer()
                .child(
                    img(path.clone())
                        .size_full()
                        .rounded_lg()
                        .object_fit(ObjectFit::Cover),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.player.refresh();
                    cx.notify();
                }))
        } else {
            div()
                .id("music-refresh")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(56.))
                .rounded_lg()
                .bg(rgb(p.accent))
                .cursor_pointer()
                .child(icon("music", 24., rgb(p.on_accent())))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.player.refresh();
                    cx.notify();
                }))
        };

        let controls = div()
            .flex()
            .gap_3()
            .child(
                button("music-prev", "back").on_click(cx.listener(|this, _, _, cx| {
                    this.player.step(-1);
                    cx.notify();
                })),
            )
            .child(
                button(
                    "music-play",
                    if self.player.is_playing() {
                        "pause"
                    } else {
                        "play"
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.player.toggle();
                    cx.notify();
                })),
            )
            .child(
                button("music-next", "skip").on_click(cx.listener(|this, _, _, cx| {
                    this.player.step(1);
                    cx.notify();
                })),
            );

        let app_label = self
            .player
            .current
            .as_ref()
            .map_or_else(|| "System Media".to_string(), |c| app_name(&c.app));

        // Frosted look: soft tint, thin light edge, shadow.
        div()
            .absolute()
            .right_4()
            .bottom_4()
            .flex()
            .items_center()
            .gap_3()
            .p_3()
            .rounded_xl()
            .border_1()
            .border_color(rgba(0xffffff40))
            .bg(rgba(0x3a3a3a66))
            .shadow_lg()
            .child(cover)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_color(white)
                    .child(
                        div()
                            .w(px(170.))
                            .text_size(px(14.))
                            .truncate()
                            .child(self.player.title()),
                    )
                    .child(
                        div()
                            .w(px(170.))
                            .text_size(px(11.))
                            .opacity(0.75)
                            .truncate()
                            .child(app_label),
                    )
                    .child(controls),
            )
    }

    fn on_phase_end(&mut self, end: PhaseEnd) {
        // Ignore breaks and focus phases skipped within the first minute.
        if end.phase == Phase::Focus && end.focused.as_secs() >= 60 {
            if let Some(history) = History::open() {
                history.add(end.focused.as_secs(), end.completed);
            }
            self.today = load_today();
        }
    }
}

fn load_today() -> (i64, u64) {
    let day = day_number(chrono::Local::now());
    let seconds = History::open().and_then(|h| h.all().ok()).map_or(0, |all| {
        all.iter()
            .filter(|s| s.day == day)
            .map(|s| s.focused_secs)
            .sum()
    });
    (day, seconds)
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

        // Main panel: surface color, then (optionally) wallpaper and scrim,
        // then the content. Later children paint on top.
        let goal = u64::from(self.settings.read(cx).settings.timer.daily_goal_minutes);
        // A total from an earlier day counts as zero.
        let done = if self.today.0 == day_number(chrono::Local::now()) {
            self.today.1 / 60
        } else {
            0
        };
        let goal_line = format!("Today {done} of {goal} min");

        // Shortcuts work once the panel has been clicked.
        let mut panel = div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
                    return;
                }
                let now = this.now();
                match key.key.as_str() {
                    "space" => this.timer.toggle(now),
                    "s" => {
                        let end = this.timer.skip(now);
                        this.on_phase_end(end);
                    }
                    "r" => this.timer.reset(),
                    _ => return,
                }
                cx.notify();
            }))
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .mx_2()
            .mb_2()
            .rounded_xl()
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
                round_button("reset", "reset", 44., rgba(0x00000000), rgb(0xffffff)).on_click(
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
                    rgba(0x00000000),
                    rgb(0xffffff),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let now = this.now();
                    this.timer.toggle(now);
                    cx.notify();
                })),
            )
            .child(
                round_button("skip", "skip", 44., rgba(0x00000000), rgb(0xffffff)).on_click(
                    cx.listener(|this, _, _, cx| {
                        let now = this.now();
                        let end = this.timer.skip(now);
                        this.on_phase_end(end);
                        cx.notify();
                    }),
                ),
            );

        let badge_color = rgb(if running { p.accent } else { p.muted_text });

        let clock = self.settings.read(cx).settings.clock.clone();
        let scale = clock.effective_scale();
        let progress = self.timer.progress(now);

        let mut digit_text = div().font_weight(FontWeight::BOLD).child(label);
        if let Some(family) = clock.font.family() {
            digit_text = digit_text.font_family(family);
        }

        let digits = match clock.style {
            ClockStyle::TabularDigital => digit_text.mt(px(-24.)).text_size(px(140. * scale)),
            ClockStyle::DotMatrix => digit_text
                .font_family("Consolas")
                .px_8()
                .py_3()
                .rounded_2xl()
                .border_2()
                .border_color(rgba(0xffffff33))
                .bg(rgba(0x00000066))
                .text_size(px(116. * scale)),
            ClockStyle::MinimalPill => digit_text
                .px_8()
                .py_2()
                .rounded_full()
                .border_1()
                .border_color(rgba(0xffffff38))
                .bg(rgba(0x00000066))
                .text_size(px(80. * scale)),
            ClockStyle::ProgressRing => div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(280. * scale))
                .rounded_full()
                .border_4()
                .border_color(rgb(p.accent))
                .bg(rgba(0x00000044))
                .child(digit_text.text_size(px(72. * scale))),
            ClockStyle::AnalogCompact => div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .child(digit_text.text_size(px(96. * scale)))
                .child(
                    div()
                        .w(px(220. * scale))
                        .h(px(6.))
                        .rounded_full()
                        .bg(rgba(0xffffff28))
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(progress.clamp(0.0, 1.0)))
                                .rounded_full()
                                .bg(rgb(p.accent)),
                        ),
                ),
        };

        let timer_group = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .ml(px(clock.placement.offset_x as f32))
            .mt(px(clock.placement.offset_y as f32))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py_1()
                    .rounded_full()
                    .bg(rgba(0x00000055))
                    .child(div().size(px(8.)).rounded_full().bg(badge_color))
                    .child(div().text_size(px(13.)).child(phase)),
            )
            .child(digits)
            .child(controls)
            .child(
                div()
                    .px_4()
                    .py_1()
                    .rounded_full()
                    .bg(rgba(0x00000055))
                    .text_color(rgb(0xffffff))
                    .text_size(px(13.))
                    .child(goal_line),
            );

        panel = match clock.placement.anchor {
            ClockAnchor::TopCenter => panel.justify_start().items_center().pt_10(),
            ClockAnchor::TopLeft => panel.justify_start().items_start().pt_10().pl_10(),
            ClockAnchor::TopRight => panel.justify_start().items_end().pt_10().pr_10(),
            ClockAnchor::BottomCenter => panel.justify_end().items_center().pb_10(),
            ClockAnchor::FreeDock => panel.justify_center().items_center(),
        };

        panel
            .child(timer_group)
            // Bottom-right: music card.
            .child(self.music_card(p, cx))
    }
}
