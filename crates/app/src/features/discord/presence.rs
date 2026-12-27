//! Discord Rich Presence and its settings page. Talks to the Discord app on
//! this computer through its local pipe, so nothing goes to our server.

use std::io::{Read, Write};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::*;
use serde_json::{json, Value};
use studyroom_core::settings::DiscordSettings;
use studyroom_core::stats::compute;

use crate::features::timer::view::TimerView;
use crate::services::history::{day_number, History};
use crate::shared::settings::SettingsModel;

/// The Application ID from the Discord Developer Portal (same as the sign-in).
const CLIENT_ID: &str = "1585882731986952204";
const BUTTON_URL: &str = "https://github.com/marrwn/studypal";

/// (name shown here, asset key in the portal under Rich Presence > Art Assets).
const LOGOS: &[(&str, &str)] = &[
    ("Warm Dark", "logo_warm"),
    ("Soft Paper", "logo_paper"),
    ("Muted Sage", "logo_sage"),
    ("Mono", "logo_mono"),
    ("Midnight", "logo_midnight"),
    ("Lavender", "logo_lavender"),
    ("Peach", "logo_peach"),
];

const VARIABLES: [&str; 5] = [
    "{current_timer}",
    "{phase}",
    "{status}",
    "{today}",
    "{streak}",
];

// ---- The pipe ----

fn write_frame(pipe: &mut std::fs::File, op: u32, body: &Value) -> std::io::Result<()> {
    let text = body.to_string();
    let mut frame = Vec::with_capacity(text.len() + 8);
    frame.extend_from_slice(&op.to_le_bytes());
    frame.extend_from_slice(&(text.len() as u32).to_le_bytes());
    frame.extend_from_slice(text.as_bytes());
    pipe.write_all(&frame)
}

fn read_frame(pipe: &mut std::fs::File) -> std::io::Result<u32> {
    let mut header = [0u8; 8];
    pipe.read_exact(&mut header)?;
    let op = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
    if length > 64 * 1024 {
        // Drain it, so no partial frame is left in the pipe.
        std::io::copy(&mut pipe.take(u64::from(length)), &mut std::io::sink())?;
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0u8; length as usize];
    pipe.read_exact(&mut body)?;
    Ok(op)
}

fn connect() -> Option<std::fs::File> {
    (0..10).find_map(|n| {
        let mut pipe = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!(r"\\.\pipe\discord-ipc-{n}"))
            .ok()?;
        write_frame(&mut pipe, 0, &json!({ "v": 1, "client_id": CLIENT_ID })).ok()?;
        // Opcode 2 means Discord refused us, usually a wrong client id.
        (read_frame(&mut pipe).ok()? == 1).then_some(pipe)
    })
}

/// Sends each activity it receives; `Value::Null` clears it.
fn start_worker() -> Sender<Value> {
    let (send, receive) = mpsc::channel::<Value>();
    std::thread::spawn(move || {
        let mut pipe = None;
        for (nonce, activity) in receive.into_iter().enumerate() {
            if pipe.is_none() {
                pipe = connect();
            }
            let Some(open) = &mut pipe else {
                continue;
            };
            let message = json!({
                "cmd": "SET_ACTIVITY",
                "args": { "pid": std::process::id(), "activity": activity },
                "nonce": nonce.to_string(),
            });
            if write_frame(open, 1, &message).is_err() || read_frame(open).is_err() {
                pipe = None;
            }
        }
    });
    send
}

// ---- The page ----

pub struct DiscordPage {
    settings: Entity<SettingsModel>,
    timer: Entity<TimerView>,
    worker: Sender<Value>,
    /// What was last sent, its running state, and when.
    sent: Option<(Value, bool, Instant)>,
    title_input: Entity<InputState>,
    subtitle_input: Entity<InputState>,
}

impl DiscordPage {
    pub fn new(
        settings: Entity<SettingsModel>,
        timer: Entity<TimerView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();

        let (title, subtitle) = {
            let d = &settings.read(cx).settings.discord;
            (d.title.clone(), d.subtitle.clone())
        };

        let title_input = cx.new(|cx| InputState::new(window, cx).placeholder("Click and type"));
        title_input.update(cx, |state, cx| state.set_value(title, window, cx));

        let subtitle_input = cx.new(|cx| InputState::new(window, cx).placeholder("Click and type"));
        subtitle_input.update(cx, |state, cx| state.set_value(subtitle, window, cx));

        let page = Self {
            settings,
            timer,
            worker: start_worker(),
            sent: None,
            title_input,
            subtitle_input,
        };

        let title_input = page.title_input.clone();
        cx.subscribe_in(&title_input, window, |this, input, event, window, cx| {
            if matches!(event, InputEvent::Change) {
                let raw = input.read(cx).value().to_string();
                let value: String = raw.chars().take(100).collect();
                if raw != value {
                    input.update(cx, |state, cx| state.set_value(value.clone(), window, cx));
                }
                this.change(cx, |d| d.title = value);
            }
        })
        .detach();

        let subtitle_input = page.subtitle_input.clone();
        cx.subscribe_in(&subtitle_input, window, |this, input, event, window, cx| {
            if matches!(event, InputEvent::Change) {
                let raw = input.read(cx).value().to_string();
                let value: String = raw.chars().take(100).collect();
                if raw != value {
                    input.update(cx, |state, cx| state.set_value(value.clone(), window, cx));
                }
                this.change(cx, |d| d.subtitle = value);
            }
        })
        .detach();

        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if this
                .update(cx, |page, cx| page.update_presence(cx))
                .is_err()
            {
                break;
            }
        })
        .detach();

        page
    }

    fn prefs<'a>(&self, cx: &'a App) -> &'a DiscordSettings {
        &self.settings.read(cx).settings.discord
    }

    fn update_presence(&mut self, cx: &mut Context<Self>) {
        // Turned off: clear once, then stay quiet.
        if !self.prefs(cx).enabled {
            if self.sent.take().is_some() {
                let _ = self.worker.send(Value::Null);
            }
            return;
        }
        // Discord limits how often this may change. Start and pause go out
        // quickly; everything else waits 15 seconds.
        let (phase, running, left) = self.timer.read(cx).presence();
        let wait = match &self.sent {
            Some((_, was_running, _)) if *was_running != running => 4,
            Some(_) => 15,
            None => 0,
        };
        if self
            .sent
            .as_ref()
            .is_some_and(|(_, _, at)| at.elapsed() < Duration::from_secs(wait))
        {
            return;
        }
        let activity = self.activity(self.prefs(cx), phase, running, left);
        let unchanged = self
            .sent
            .as_ref()
            .is_some_and(|(old, _, at)| *old == activity && at.elapsed() < Duration::from_secs(60));
        if unchanged {
            return;
        }
        let _ = self.worker.send(activity.clone());
        self.sent = Some((activity, running, Instant::now()));
    }

    fn activity(
        &self,
        prefs: &DiscordSettings,
        phase: &str,
        running: bool,
        left: Duration,
    ) -> Value {
        let today = day_number(chrono::Local::now());
        let sessions = History::open()
            .and_then(|h| h.all().ok())
            .unwrap_or_default();
        let stats = compute(&sessions, today);
        let status = match (running, phase) {
            (false, _) => "Paused",
            (true, "Focus") => "Focusing",
            _ => "On a break",
        };
        let secs = left.as_secs();
        let fill = |template: &str| {
            let text = template
                .replace(
                    "{current_timer}",
                    &format!("{:02}:{:02}", secs / 60, secs % 60),
                )
                .replace("{phase}", phase)
                .replace("{status}", status)
                .replace("{today}", &format!("{}m", stats.today / 60))
                .replace("{streak}", &stats.current_streak.to_string());
            text.chars().take(128).collect::<String>()
        };
        let logo = LOGOS.get(prefs.logo).unwrap_or(&LOGOS[0]).1;
        let mut activity = json!({
            "name": "Onyo",
            "assets": { "large_image": logo, "large_text": "Onyo" }
        });
        // Discord rejects text shorter than two characters.
        for (key, template) in [("details", &prefs.title), ("state", &prefs.subtitle)] {
            let text = fill(template);
            if text.chars().count() >= 2 {
                activity[key] = json!(text);
            }
        }
        if running {
            // Discord counts down by itself from this. Rounded to 5 seconds
            // so it doesn't look changed every time.
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            activity["timestamps"] = json!({ "end": (now + secs + 2) / 5 * 5 });
        }
        if prefs.button {
            activity["buttons"] = json!([{ "label": "Get Onyo", "url": BUTTON_URL }]);
        }
        activity
    }

    /// Save a change and send it soon.
    fn change(&mut self, cx: &mut Context<Self>, apply: impl FnOnce(&mut DiscordSettings)) {
        if let Some((_, _, at)) = &mut self.sent {
            // Still leaves a few seconds between updates while typing.
            *at = at.checked_sub(Duration::from_secs(11)).unwrap_or(*at);
        }
        self.settings
            .update(cx, |m, cx| m.edit(cx, |s| apply(&mut s.discord)));
        cx.notify();
    }

    fn append_variable(
        &mut self,
        title: bool,
        variable: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = if title {
            self.title_input.clone()
        } else {
            self.subtitle_input.clone()
        };
        let current = input.read(cx).value().to_string();
        if current.chars().count() + variable.chars().count() > 100 {
            return;
        }
        let next = format!("{current}{variable}");
        input.update(cx, |state, cx| state.set_value(next, window, cx));
    }

    fn template_box(&self, title: bool, cx: &mut Context<Self>) -> Div {
        let label = if title { "Title" } else { "Second line" };
        let mut chips = h_flex().flex_wrap().gap_1();
        for (i, variable) in VARIABLES.into_iter().enumerate() {
            let id = (if title { "title-var" } else { "sub-var" }, i);
            chips = chips.child(
                Button::new(id)
                    .label(variable)
                    .small()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.append_variable(title, variable, window, cx);
                    })),
            );
        }
        let input = if title {
            &self.title_input
        } else {
            &self.subtitle_input
        };
        v_flex()
            .gap_2()
            .child(
                Label::new(label)
                    .text_size(px(13.))
                    .font_weight(FontWeight::BOLD),
            )
            .child(h_flex().w_full().max_w(px(460.)).child(Input::new(input)))
            .child(chips)
    }
}

impl Render for DiscordPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.settings.read(cx).palette();
        let prefs = self.prefs(cx);
        let (enabled, logo, button) = (prefs.enabled, prefs.logo, prefs.button);
        let on_off = |on: bool| if on { "On" } else { "Off" };
        let mut logos = h_flex().flex_wrap().gap_2();
        for (i, (name, _)) in LOGOS.iter().enumerate() {
            let selected = logo == i;
            let b = Button::new(("logo", i)).label(*name).small();
            let b = if selected { b.primary() } else { b.outline() };
            logos = logos.child(b.on_click(cx.listener(move |this, _, _, cx| {
                this.change(cx, |d| d.logo = i);
            })));
        }
        v_flex()
            .id("discord-scroll")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .mx_2()
            .mb_2()
            .p_8()
            .gap_5()
            .rounded_xl()
            .bg(rgb(p.surface))
            .child(
                Label::new("Discord presence")
                    .text_size(px(30.))
                    .font_weight(FontWeight::BOLD),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .child(Label::new("Show on Discord"))
                    .child(Button::new("rpc").label(on_off(enabled)).small().on_click(
                        cx.listener(|this, _, _, cx| {
                            this.change(cx, |d| d.enabled = !d.enabled);
                        }),
                    )),
            )
            .child(self.template_box(true, cx))
            .child(self.template_box(false, cx))
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        Label::new("Logo color")
                            .text_size(px(13.))
                            .font_weight(FontWeight::BOLD),
                    )
                    .child(logos),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .child(Label::new("\"Get Onyo\" button"))
                    .child(
                        Button::new("button")
                            .label(on_off(button))
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.change(cx, |d| d.button = !d.button);
                            })),
                    ),
            )
            .child(
                Label::new("Discord doesn't show you your own button. Friends can see it.")
                    .text_color(rgb(p.muted_text)),
            )
    }
}
