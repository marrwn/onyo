//! The Home page: the focus timer panel.

use std::path::PathBuf;
use std::time::{Duration, Instant};
use studyroom_core::Phase;

use gpui_kit::*;
use studyroom_core::{
    format_mm_ss, BackgroundKind, ClockAnchor, ClockStyle, Palette, PhaseEnd, Timer,
};

use crate::chime;
use crate::history::History;
use crate::model::SettingsModel;
use crate::music::{app_name, Player};
use crate::settings_view::SettingsPage;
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
    /// Timer settings, shown in the sidebar by the root view.
    drawer: Entity<SettingsPage>,
    /// For keyboard shortcuts.
    focus: FocusHandle,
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

        let drawer = cx.new(|cx| SettingsPage::drawer(settings.clone(), cx));

        let mut view = Self {
            drawer,
            settings,
            timer: Timer::new(config),
            epoch: Instant::now(),
            shown: String::new(),
            player: Player::new(),
            focus: cx.focus_handle(),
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

    pub fn settings_panel(&self) -> Entity<SettingsPage> {
        self.drawer.clone()
    }

    /// Jump to a phase from the tabs. It arrives paused at full length.
    fn select_phase(&mut self, target: Phase) {
        let now = self.now();
        // A long break can be a few skips away.
        for _ in 0..32 {
            if self.timer.phase() == target {
                break;
            }
            let end = self.timer.skip(now);
            self.on_phase_end(end);
        }
        self.timer.reset();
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
        let phase = self.timer.phase();

        // Main panel: surface color, then (optionally) wallpaper and scrim,
        // then the content. Later children paint on top.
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

        let square = |id: &'static str, name: &str| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .size(px(56.))
                .rounded_xl()
                .bg(rgba(0x00000055))
                .cursor_pointer()
                .hover(|s| s.bg(rgba(0x00000088)))
                .child(icon(name, 22., rgb(0xffffff)))
        };
        let controls = div()
            .flex()
            .gap_4()
            .child(
                square("toggle", if running { "pause" } else { "play" }).on_click(cx.listener(
                    |this, _, _, cx| {
                        let now = this.now();
                        this.timer.toggle(now);
                        cx.notify();
                    },
                )),
            )
            .child(
                square("reset", "reset").on_click(cx.listener(|this, _, _, cx| {
                    this.timer.reset();
                    cx.notify();
                })),
            );

        let mut tabs = div().flex().gap_5().text_size(px(15.));
        for (i, (label, target)) in [
            ("FOCUS", Phase::Focus),
            ("SHORT BREAK", Phase::ShortBreak),
            ("LONG BREAK", Phase::LongBreak),
        ]
        .into_iter()
        .enumerate()
        {
            tabs = tabs.child(
                div()
                    .id(("phase", i))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0xffffff))
                    .opacity(if phase == target { 1.0 } else { 0.5 })
                    .cursor_pointer()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_phase(target);
                        cx.notify();
                    })),
            );
        }

        let clock = self.settings.read(cx).settings.clock.clone();
        let scale = clock.effective_scale();
        let progress = self.timer.progress(now);

        // A tight line box keeps the tabs close to the digits.
        let mut digit_text = div()
            .font_weight(FontWeight::BOLD)
            .line_height(relative(1.0))
            .child(label);
        let custom = self.settings.read(cx).settings.ui.clock_family.clone();
        if !custom.is_empty() {
            digit_text = digit_text.font_family(custom.clone());
        } else if let Some(family) = clock.font.family() {
            digit_text = digit_text.font_family(family);
        }

        let digits = match clock.style {
            ClockStyle::TabularDigital => digit_text.text_size(px(140. * scale)),
            ClockStyle::DotMatrix => digit_text
                .font_family(if custom.is_empty() {
                    "Consolas".to_string()
                } else {
                    custom.clone()
                })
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
            .gap_2()
            .ml(px(clock.placement.offset_x as f32))
            .mt(px(clock.placement.offset_y as f32))
            .child(tabs)
            .child(digits)
            // The analog style already draws its own bar.
            .children(
                (self.settings.read(cx).settings.ui.show_progress
                    && clock.style != ClockStyle::AnalogCompact)
                    .then(|| {
                        div()
                            .w(px(260.))
                            .h(px(6.))
                            .rounded_full()
                            .bg(rgba(0xffffff28))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(progress.clamp(0.0, 1.0)))
                                    .rounded_full()
                                    .bg(rgb(p.accent)),
                            )
                    }),
            )
            .child(controls);

        panel = match clock.placement.anchor {
            ClockAnchor::TopCenter => panel.justify_start().items_center().pt_10(),
            ClockAnchor::TopLeft => panel.justify_start().items_start().pt_10().pl_10(),
            ClockAnchor::TopRight => panel.justify_start().items_end().pt_10().pr_10(),
            ClockAnchor::BottomCenter => panel.justify_end().items_center().pb_10(),
            ClockAnchor::FreeDock => panel.justify_center().items_center(),
        };

        panel = panel
            .child(timer_group)
            // Bottom-right: music card.
            .child(self.music_card(p, cx));

        panel
    }
}
