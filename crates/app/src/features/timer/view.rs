//! The Home page: the focus timer panel.

mod lyrics_panel;
mod player_card;
mod room_sync;
mod wallpaper_state;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use studyroom_core::Phase;

use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use studyroom_core::{
    format_mm_ss, BackgroundKind, ClockAnchor, ClockStyle, Palette, PhaseEnd, Timer,
};

use crate::design::icons::icon;
use crate::design::widgets::avatar;
use crate::features::music::lyrics::{self, Lyrics};
use crate::features::music::view::{app_name, Player};
use crate::features::rooms::view::{Corner, Guest, Scene};
use crate::features::settings::view::SettingsPage;
use crate::features::timer::chime;
use crate::features::wallpaper::image as wallpaper;
use crate::services::history::History;
use crate::shared::settings::SettingsModel;

pub struct TimerView {
    /// The room being shown, if any.
    room: Option<Scene>,
    /// Focus time collected as a guest, and the time left when last looked.
    earned: Duration,
    guest_left: Duration,
    ticked: Instant,
    settings: Entity<SettingsModel>,
    timer: Timer,
    /// Clock epoch: the timer takes "time since app start" as `Duration`.
    epoch: Instant,
    /// Last text we rendered, so we only repaint when the display changes
    /// (about once per second) instead of on every tick. Keeps idle CPU low.
    shown: String,
    player: Player,
    /// (title, artist) the lyrics belong to.
    lyrics_key: Option<(String, String)>,
    /// `None` while loading.
    lyrics: Option<Vec<Lyrics>>,
    /// A heavily blurred wallpaper, for the frosted music card.
    frost: Option<PathBuf>,
    /// Decoded BGRA pixels of `frost` for fast rounded cropping behind the card.
    frost_img: Option<image::RgbaImage>,
    /// Cached cropped region of `frost_img` aligned behind the music card.
    frost_crop: RefCell<Option<((PathBuf, u32, u32, u32, u32, usize), Arc<RenderImage>)>>,
    /// Highlighted (line, word).
    sung: Option<(usize, usize)>,
    /// Timer settings, shown in the sidebar by the root view.
    drawer: Entity<SettingsPage>,
    /// For keyboard shortcuts.
    focus: FocusHandle,
    /// Processed wallpaper file currently on screen.
    wallpaper: Option<PathBuf>,
    /// (source image, blur) we last asked for.
    wallpaper_key: Option<(String, u32)>,
    /// Rendered size of the main panel, used to align the frosted music card.
    panel_size: Rc<Cell<Size<Pixels>>>,
    /// Rendered size of the music card, used to crop its rounded frosted bg.
    card_size: Rc<Cell<Size<Pixels>>>,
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

        // Background loop: poll 10x per second, repaint only when needed.
        // It keeps running while another page is showing, so the timer
        // never pauses just because you opened Settings.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            if this.update(cx, |view, cx| view.tick(cx)).is_err() {
                break; // the view was dropped (window closed)
            }
        })
        .detach();

        let config = settings.read(cx).settings.timer.to_config();

        let drawer = cx.new(|cx| SettingsPage::drawer(settings.clone(), cx));

        let mut view = Self {
            room: None,
            earned: Duration::ZERO,
            guest_left: Duration::ZERO,
            ticked: Instant::now(),
            drawer,
            settings,
            timer: Timer::new(config),
            epoch: Instant::now(),
            shown: String::new(),
            player: Player::new(),
            lyrics_key: None,
            lyrics: None,
            frost: None,
            frost_img: None,
            frost_crop: RefCell::new(None),
            sung: None,
            focus: cx.focus_handle(),
            wallpaper: None,
            wallpaper_key: None,
            panel_size: Rc::new(Cell::new(Size::default())),
            card_size: Rc::new(Cell::new(Size::default())),
        };
        view.refresh_wallpaper(cx);
        view
    }

    /// What friends see: "focus", "break" or "idle".
    pub fn status(&self) -> &'static str {
        let (running, phase) = match self.guest() {
            Some(g) => (g.running, g.phase),
            None => (self.timer.is_running(), self.timer.phase()),
        };
        if !running {
            "idle"
        } else if phase == Phase::Focus {
            "focus"
        } else {
            "break"
        }
    }

    /// Phase name, whether it is running and the time left, for Discord.
    pub fn presence(&self) -> (&'static str, bool, Duration) {
        let guest = self.guest();
        let phase = guest.map_or_else(|| self.timer.phase(), |g| g.phase);
        let running = guest.map_or_else(|| self.timer.is_running(), |g| g.running);
        let left = guest.map_or_else(|| self.timer.remaining(self.now()), |g| g.left());
        let name = match phase {
            Phase::Focus => "Focus",
            Phase::ShortBreak => "Short break",
            Phase::LongBreak => "Long break",
        };
        (name, running, left)
    }

    pub fn settings_panel(&self) -> Entity<SettingsPage> {
        self.drawer.clone()
    }

    fn save_earned(&mut self, completed: bool) {
        let earned = std::mem::take(&mut self.earned);
        if earned.as_secs() >= 60 {
            if let Some(history) = History::open() {
                history.add(earned.as_secs(), completed);
            }
        }
    }

    fn select_phase(&mut self, target: Phase) {
        if self.guest().is_some() || self.timer.phase() == target {
            return;
        }
        let end = self.timer.skip(self.now());
        self.on_phase_end(end);
        self.timer.set_phase(target);
    }

    fn now(&self) -> Duration {
        // Offset so a taken-over timer can have started before the app did.
        self.epoch.elapsed() + Duration::from_secs(86_400)
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if self.player.tick() {
            cx.notify();
        }
        self.update_lyrics(cx);
        if let Some(guest) = self.guest() {
            self.tick_guest(guest, cx);
            return;
        }
        self.ticked = Instant::now();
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

    fn on_phase_end(&mut self, end: PhaseEnd) {
        // Ignore breaks and focus phases skipped within the first minute.
        if end.phase == Phase::Focus && end.focused.as_secs() >= 60 {
            if let Some(history) = History::open() {
                history.add(end.focused.as_secs(), end.completed);
            }
        }
    }
}

// The letter sweep below follows Mochy Desktop's
// lyrics_anim.rs and lyrics.rs (GPL-3.0),
// https://github.com/ryukeicii/Mochy-Desktop

/// How wide the soft edge of the sweep is, in letters.
const SOFT: f32 = 0.60;
const UNSUNG_ALPHA: f32 = 0.58;

fn lyric_line(
    line: &lyrics::Line,
    _current: usize,
    now: u64,
    k: f32,
    glow: bool,
    p: Palette,
) -> Div {
    let size = 21. * k;
    let right_to_left = line
        .words
        .iter()
        .any(|w| w.text.chars().any(|c| matches!(c, '\u{0590}'..='\u{08FF}')));
    let row = div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_start()
        .font_weight(FontWeight::BOLD)
        .text_size(px(size))
        .line_height(relative(1.24))
        .justify_center();
    let row = if right_to_left {
        row.flex_row_reverse()
    } else {
        row
    };

    row.children(line.words.iter().map(|word| {
        let length = word.end.saturating_sub(word.start).max(10) as f32;
        let progress = (now.saturating_sub(word.start) as f32 / length).clamp(0.0, 1.0);
        let text = word.text.trim();
        // Three dots fill one by one through an instrumental break.
        let text = if text == "♪" { "•••" } else { text };
        let letters = text.chars().count().max(1) as f32;
        let head = -SOFT + progress * (letters + 2.0 * SOFT);
        let shade = |lit: f32| UNSUNG_ALPHA + (1.0 - UNSUNG_ALPHA) * lit;

        let drawn = if right_to_left {
            // Joined scripts break if split into letters: light whole words.
            div().opacity(shade(progress)).child(text.to_string())
        } else {
            div()
                .flex()
                .children(text.chars().enumerate().map(|(n, c)| {
                    let n = n as f32;
                    let lit = ((head + SOFT - n) / (2.0 * SOFT)).clamp(0.0, 1.0);
                    // Letters sit a little low and rise as they are reached.
                    let rise = ((head - n + 0.5) / 2.5).clamp(0.0, 1.0);
                    let letter = div()
                        .relative()
                        .top(px(0.094 * size * (1.0 - rise)))
                        .opacity(shade(lit));
                    // The glow: faint copies of the letter just around it.
                    let halo = (glow && lit > 0.0).then(|| {
                        [(1.5, 0.16), (3.0, 0.06)]
                            .into_iter()
                            .flat_map(move |(far, strength)| {
                                [(-far, 0.), (far, 0.), (0., -far), (0., far)].map(|(x, y)| {
                                    div()
                                        .absolute()
                                        .left(px(x * k))
                                        .top(px(y * k))
                                        .text_color(rgb(p.accent))
                                        .opacity(strength * lit)
                                        .child(c.to_string())
                                })
                            })
                    });
                    letter
                        .children(halo.into_iter().flatten())
                        .child(c.to_string())
                }))
        };
        let space = if word.text.ends_with(' ') { 0.26 } else { 0. };
        div()
            .flex()
            .flex_col()
            .items_center()
            .mr(px(size * space))
            .text_color(rgb(p.text))
            .child(drawn)
            .children(word.roman.clone().map(|roman| {
                div()
                    .px(px(2.))
                    .font_weight(FontWeight::NORMAL)
                    .text_size(px((size * 0.44).max(11.)))
                    .opacity(shade(progress))
                    .child(roman)
            }))
    }))
}

impl Render for TimerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The letter sweep needs every frame, but only while a song plays.
        let model = self.settings.read(cx);
        if model.music_visible
            && model.music_lyrics
            && self.player.is_playing()
            && matches!(self.chosen(cx), Some(Lyrics::Synced(..)))
        {
            window.request_animation_frame();
        }
        let (p, dim) = {
            let model = self.settings.read(cx);
            (model.palette(), model.settings.background.dim)
        };

        let now = self.now();
        let guest = self.guest();
        let left = guest.map_or_else(|| self.timer.remaining(now), |g| g.left());
        let label = format_mm_ss(left);
        self.shown = label.clone();

        let running = guest.map_or_else(|| self.timer.is_running(), |g| g.running);
        let phase = guest.map_or_else(|| self.timer.phase(), |g| g.phase);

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
                // Only the host runs a room's timer.
                if this.guest().is_some() {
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
        let progress = match guest {
            Some(g) => 1. - left.as_secs_f32() / g.total.as_secs_f32().max(1.),
            None => self.timer.progress(now),
        };

        let mut digit_text = div().font_weight(FontWeight::BOLD).child(label);
        let custom = self.settings.read(cx).settings.ui.clock_family.clone();
        if !custom.is_empty() {
            digit_text = digit_text.font_family(custom.clone());
        } else if let Some(family) = clock.font.family() {
            digit_text = digit_text.font_family(family);
        }

        let digits = match clock.style {
            ClockStyle::TabularDigital => {
                digit_text.mt(px(-56. * scale)).text_size(px(140. * scale))
            }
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
            .gap_4()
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
            .child(if guest.is_some() {
                div()
                    .px_4()
                    .py_1()
                    .rounded_full()
                    .bg(rgba(0x00000055))
                    .text_color(rgb(0xffffff))
                    .child("The host controls the timer")
            } else {
                controls
            });

        panel = match clock.placement.anchor {
            ClockAnchor::TopCenter => panel.justify_start().items_center().pt_10(),
            ClockAnchor::TopLeft => panel.justify_start().items_start().pt_10().pl_10(),
            ClockAnchor::TopRight => panel.justify_start().items_end().pt_10().pr_10(),
            ClockAnchor::BottomCenter => panel.justify_end().items_center().pb_10(),
            ClockAnchor::FreeDock => panel.justify_center().items_center(),
        };

        let panel_size = self.panel_size.clone();
        let entity_id = cx.entity_id();
        panel = panel
            .child(
                canvas(
                    move |bounds, _, cx| {
                        if panel_size.get() != bounds.size {
                            panel_size.set(bounds.size);
                            cx.notify(entity_id);
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(timer_group)
            // The music card, in its chosen corner.
            .children(
                self.settings
                    .read(cx)
                    .music_visible
                    .then(|| self.music_stack(p, cx)),
            )
            .children(self.crowd());

        panel
    }
}
