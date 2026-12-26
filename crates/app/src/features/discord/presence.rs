//! Discord Rich Presence and its settings page. Talks to the Discord app on
//! this computer through its local pipe, so nothing goes to our server.

use std::io::{Read, Write};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
    title_focus: FocusHandle,
    subtitle_focus: FocusHandle,
}

impl DiscordPage {
    pub fn new(
        settings: Entity<SettingsModel>,
        timer: Entity<TimerView>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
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
        Self {
            settings,
            timer,
            worker: start_worker(),
            sent: None,
            title_focus: cx.focus_handle(),
            subtitle_focus: cx.focus_handle(),
        }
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

    fn template_box(&self, title: bool, p: studyroom_core::Palette, cx: &mut Context<Self>) -> Div {
        let prefs = self.prefs(cx);
        let (label, text, focus) = if title {
            ("Title", prefs.title.clone(), &self.title_focus)
        } else {
            ("Second line", prefs.subtitle.clone(), &self.subtitle_focus)
        };
        let mut chips = div().flex().flex_wrap().gap_1();
        for (i, variable) in VARIABLES.into_iter().enumerate() {
            let id = (if title { "title-var" } else { "sub-var" }, i);
            chips = chips.child(chip(id, variable, false, p).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.change(cx, |d| field(d, title).push_str(variable));
                },
            )));
        }
        let id = if title { "title-box" } else { "sub-box" };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(label)
            .child(
                div()
                    .id(id)
                    .track_focus(focus)
                    .focus(|s| s.border_color(rgb(p.accent)))
                    .w_full()
                    .max_w(px(460.))
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(p.panel_border))
                    .cursor_text()
                    .child(if text.is_empty() {
                        "Click and type".to_string()
                    } else {
                        text.clone()
                    })
                    .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                        if e.keystroke.key == "backspace" {
                            this.change(cx, |d| {
                                field(d, title).pop();
                            });
                        } else if let Some(typed) = &e.keystroke.key_char {
                            if !typed.chars().any(char::is_control) {
                                this.change(cx, |d| {
                                    let value = field(d, title);
                                    if value.chars().count() < 100 {
                                        value.push_str(typed);
                                    }
                                });
                            }
                        }
                    })),
            )
            .child(chips)
    }
}

fn field(d: &mut DiscordSettings, title: bool) -> &mut String {
    if title {
        &mut d.title
    } else {
        &mut d.subtitle
    }
}

fn chip(
    id: impl Into<ElementId>,
    label: &str,
    selected: bool,
    p: studyroom_core::Palette,
) -> Stateful<Div> {
    let chip = div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_lg()
        .border_1()
        .border_color(rgb(if selected { p.text } else { p.panel_border }))
        .cursor_pointer()
        .hover(|s| s.opacity(0.7))
        .child(label.to_string());
    if selected {
        chip.bg(rgba(0x80808044))
    } else {
        chip
    }
}

impl Render for DiscordPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.settings.read(cx).palette();
        let prefs = self.prefs(cx);
        let (enabled, logo, button) = (prefs.enabled, prefs.logo, prefs.button);
        let on_off = |on: bool| if on { "On" } else { "Off" };
        let mut logos = div().flex().flex_wrap().gap_2();
        for (i, (name, _)) in LOGOS.iter().enumerate() {
            logos = logos.child(chip(("logo", i), name, logo == i, p).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.change(cx, |d| d.logo = i);
                },
            )));
        }
        div()
            .id("discord-scroll")
            .flex()
            .flex_col()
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
                div()
                    .text_size(px(30.))
                    .font_weight(FontWeight::BOLD)
                    .child("Discord presence"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child("Show on Discord")
                    .child(
                        chip("rpc", on_off(enabled), enabled, p).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.change(cx, |d| d.enabled = !d.enabled);
                            },
                        )),
                    ),
            )
            .child(self.template_box(true, p, cx))
            .child(self.template_box(false, p, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child("Logo color")
                    .child(logos),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child("\"Get Onyo\" button")
                    .child(
                        chip("button", on_off(button), button, p).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.change(cx, |d| d.button = !d.button);
                            },
                        )),
                    ),
            )
            .child(
                div()
                    .text_color(rgb(p.muted_text))
                    .child("Discord doesn't show you your own button. Friends can see it."),
            )
    }
}
