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

use chrono::Timelike;
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use studyroom_core::{
    format_mm_ss, BackgroundKind, ClockAnchor, Palette, Phase, PhaseEnd, TallyStyle, Timer,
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
    room: Option<Scene>,
    earned: Duration,
    guest_left: Duration,
    ticked: Instant,
    settings: Entity<SettingsModel>,
    timer: Timer,
    epoch: Instant,
    shown: String,
    player: Player,
    lyrics_key: Option<(String, String)>,
    lyrics: Option<Vec<Lyrics>>,
    frost: Option<PathBuf>,
    frost_img: Option<image::RgbaImage>,
    frost_crop: RefCell<Option<((PathBuf, u32, u32, u32, u32, usize), Arc<RenderImage>)>>,
    sung: Option<(usize, usize)>,
    drawer: Entity<SettingsPage>,
    focus: FocusHandle,
    wallpaper: Option<PathBuf>,
    wallpaper_key: Option<(String, u32)>,
    panel_size: Rc<Cell<Size<Pixels>>>,
    card_size: Rc<Cell<Size<Pixels>>>,
}

impl TimerView {
    pub fn new(
        settings: Entity<SettingsModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&settings, |view, settings, cx| {
            let config = settings.read(cx).settings.timer.to_config();
            view.timer.set_config(config);
            view.refresh_wallpaper(cx);
            cx.notify();
        })
        .detach();

        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            if this.update(cx, |view, cx| view.tick(cx)).is_err() {
                break;
            }
        })
        .detach();

        let config = settings.read(cx).settings.timer.to_config();
        let drawer = cx.new(|cx| SettingsPage::drawer(settings.clone(), window, cx));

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
            let (ring, auto_start, sound, volume) = {
                let t = &self.settings.read(cx).settings.timer;
                (t.chime, t.auto_start, t.alert_sound, t.volume)
            };
            if ring {
                chime::play_sound(sound, volume);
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
        if end.phase == Phase::Focus && end.focused.as_secs() >= 60 {
            if let Some(history) = History::open() {
                history.add(end.focused.as_secs(), end.completed);
            }
        }
    }

    fn greeting(&self, cx: &App) -> Option<String> {
        let clock = &self.settings.read(cx).settings.clock;
        if !clock.show_greeting {
            return None;
        }
        let prefix = if clock.dynamic_greeting {
            let hour = chrono::Local::now().hour();
            match hour {
                5..=11 => "Good morning",
                12..=17 => "Good afternoon",
                18..=21 => "Good evening",
                _ => "Good night",
            }
        } else {
            "Welcome back"
        };
        let name = &self.settings.read(cx).settings.ui.name;
        Some(if name.is_empty() {
            prefix.to_string()
        } else {
            format!("{prefix}, {name}")
        })
    }

    fn tallies(&self, cx: &App, p: Palette) -> Option<Div> {
        let style = self.settings.read(cx).settings.timer.tally_style;
        if style == TallyStyle::None {
            return None;
        }
        let count = self.timer.completed_focus().min(12) as usize;
        if count == 0 {
            return None;
        }
        let mut marks = h_flex().gap_1();
        for _ in 0..count {
            let mark: AnyElement = match style {
                TallyStyle::Dots => div()
                    .size(px(8.))
                    .rounded_full()
                    .bg(rgb(p.accent))
                    .into_any_element(),
                TallyStyle::Stars => Label::new("★")
                    .text_size(px(14.))
                    .text_color(rgb(p.accent))
                    .into_any_element(),
                TallyStyle::Bars => div()
                    .w(px(4.))
                    .h(px(14.))
                    .rounded(px(2.))
                    .bg(rgb(p.accent))
                    .into_any_element(),
                TallyStyle::None => div().into_any_element(),
            };
            marks = marks.child(mark);
        }
        Some(marks)
    }
}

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
    let row = h_flex()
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
        let text = if text == "♪" { "•••" } else { text };
        let letters = text.chars().count().max(1) as f32;
        let head = -SOFT + progress * (letters + 2.0 * SOFT);
        let shade = |lit: f32| UNSUNG_ALPHA + (1.0 - UNSUNG_ALPHA) * lit;

        let drawn = if right_to_left {
            div().opacity(shade(progress)).child(text.to_string())
        } else {
            h_flex().children(text.chars().enumerate().map(|(n, c)| {
                let n = n as f32;
                let lit = ((head + SOFT - n) / (2.0 * SOFT)).clamp(0.0, 1.0);
                let rise = ((head - n + 0.5) / 2.5).clamp(0.0, 1.0);
                let letter = div()
                    .relative()
                    .top(px(0.094 * size * (1.0 - rise)))
                    .opacity(shade(lit));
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
        v_flex()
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
        let mode = self.timer.config().mode;

        let mut panel = v_flex()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
                    return;
                }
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
            .flex_1()
            .mx_2()
            .mb_2()
            .rounded_xl()
            .bg(rgb(p.surface))
            .items_center()
            .justify_center()
            .gap_4();

        if let Some(path) = &self.wallpaper {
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
            h_flex()
                .id(id)
                .items_center()
                .justify_center()
                .size(px(56.))
                .rounded_xl()
                .bg(rgba(0x00000055))
                .cursor_pointer()
                .hover(|s| s.bg(rgba(0x00000088)))
                .child(icon(name, 22., rgb(0xffffff)))
        };
        let controls = h_flex()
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

        let show_tabs = !mode.is_stopwatch() && !mode.is_one_shot();
        let tabs = show_tabs.then(|| {
            let mut tabs = h_flex().gap_5().text_size(px(15.));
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
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_phase(target);
                            cx.notify();
                        }))
                        .child(Label::new(label)),
                );
            }
            tabs
        });

        let clock = self.settings.read(cx).settings.clock.clone();
        let scale = clock.effective_scale();
        let progress = match guest {
            Some(g) => 1. - left.as_secs_f32() / g.total.as_secs_f32().max(1.),
            None => self.timer.progress(now),
        };

        let mut digit_text = Label::new(label.clone()).font_weight(FontWeight::BOLD);
        let custom = self.settings.read(cx).settings.ui.clock_family.clone();
        if !custom.is_empty() {
            digit_text = digit_text.font_family(custom.clone());
        } else if let Some(family) = clock.font.family() {
            digit_text = digit_text.font_family(family);
        }
        if clock.font.is_bold() {
            digit_text = digit_text.font_weight(FontWeight::BOLD);
        }
        if clock.font.is_italic() {
            digit_text = digit_text.italic();
        }

        let digits: AnyElement = digit_text
            .text_size(px(140. * scale))
            .line_height(relative(1.0))
            .into_any_element();

        let greeting = self.greeting(cx).map(|g| {
            Label::new(g)
                .text_size(px(18.))
                .text_color(rgb(p.muted_text))
        });

        let timer_group = v_flex()
            .items_center()
            .gap_5()
            .ml(px(clock.placement.offset_x as f32))
            .mt(px(clock.placement.offset_y as f32))
            .children(tabs)
            .child(digits)
            .children(greeting)
            .children((self.settings.read(cx).settings.ui.show_progress).then(|| {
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
            }))
            .child(if guest.is_some() {
                div()
                    .px_4()
                    .py_1()
                    .rounded_full()
                    .bg(rgba(0x00000055))
                    .text_color(rgb(0xffffff))
                    .child(Label::new("The host controls the timer"))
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
            .children(self.tallies(cx, p))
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
