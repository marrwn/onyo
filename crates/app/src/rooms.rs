//! The Rooms page: host or join with a 6-digit code. The host's timer drives
//! everyone's. The code is only ever shown here, never on the Timer page.

use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use gpui_kit::*;
use serde::Deserialize;
use serde_json::{json, Value};
use studyroom_core::{BackgroundKind, Phase};

use crate::friends::{avatar, button, call, download_people, session_path, Person, SERVER};
use crate::model::SettingsModel;
use crate::timer_view::TimerView;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

const CORNERS: [(&str, Corner); 4] = [
    ("Top left", Corner::TopLeft),
    ("Top right", Corner::TopRight),
    ("Bottom left", Corner::BottomLeft),
    ("Bottom right", Corner::BottomRight),
];

/// The host's timer as a guest sees it.
#[derive(Clone, Copy)]
pub struct Guest {
    pub phase: Phase,
    pub running: bool,
    pub total: Duration,
    remaining: Duration,
    at: Instant,
}

impl Guest {
    pub fn left(&self) -> Duration {
        if self.running {
            // Stop counting if the server hasn't been heard from for a while.
            self.remaining
                .saturating_sub(self.at.elapsed().min(Duration::from_secs(20)))
        } else {
            self.remaining
        }
    }
}

/// What the Timer page needs to draw a room.
pub struct Scene {
    pub guest: Option<Guest>,
    pub members: Vec<Person>,
    pub corner: Corner,
    pub vertical: bool,
    /// The host's wallpaper file and blur.
    pub wallpaper: Option<(String, u32)>,
}

#[derive(Clone, Deserialize)]
struct SharedTimer {
    phase: String,
    running: bool,
    remaining: u64,
    total: u64,
    #[serde(default)]
    blur: u32,
}

#[derive(Clone, Deserialize)]
struct Room {
    code: String,
    host: bool,
    host_away: bool,
    timer: Option<SharedTimer>,
    age: u64,
    wallpaper_v: u64,
    members: Vec<Person>,
}

fn wallpaper_path(version: u64) -> Option<PathBuf> {
    session_path().map(|p| p.with_file_name(format!("room_{version}.jpg")))
}

/// Shrinks the host's picture and uploads it. No picture sends an empty body.
fn upload_wallpaper(token: &str, source: Option<String>) -> Result<()> {
    let mut jpeg = std::io::Cursor::new(Vec::new());
    if let Some(source) = source {
        let picture = image::open(source)?.thumbnail(1600, 1000).to_rgb8();
        picture.write_to(&mut jpeg, image::ImageFormat::Jpeg)?;
    }
    ureq::put(&format!("{SERVER}/room/wallpaper"))
        .timeout(Duration::from_secs(30))
        .set("Authorization", &format!("Bearer {token}"))
        .send_bytes(jpeg.get_ref())?;
    Ok(())
}

fn download_wallpaper(token: &str, path: &PathBuf) -> Result<()> {
    let mut bytes = Vec::new();
    ureq::get(&format!("{SERVER}/room/wallpaper"))
        .timeout(Duration::from_secs(30))
        .set("Authorization", &format!("Bearer {token}"))
        .call()?
        .into_reader()
        .take(1024 * 1024)
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() {
        bail!("empty picture");
    }
    std::fs::write(path, bytes)?;
    Ok(())
}

pub struct RoomsPage {
    settings: Entity<SettingsModel>,
    timer: Entity<TimerView>,
    room: Option<Room>,
    heard: Instant,
    message: String,
    typed: String,
    code_focus: FocusHandle,
    host_wallpaper: bool,
    corner: Corner,
    vertical: bool,
    /// The host picture already uploaded to this room.
    uploaded: Option<(String, Option<String>)>,
    busy: bool,
}

impl RoomsPage {
    pub fn new(
        settings: Entity<SettingsModel>,
        timer: Entity<TimerView>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        cx.spawn(async move |this, cx| loop {
            if this.update(cx, |page, cx| page.request(None, cx)).is_err() {
                break;
            }
            cx.background_executor().timer(Duration::from_secs(2)).await;
        })
        .detach();
        // Saved as: use host wallpaper, corner, vertical.
        let saved = session_path()
            .and_then(|p| std::fs::read_to_string(p.with_file_name("room_prefs.txt")).ok())
            .unwrap_or_default();
        let mut n = saved.split_whitespace().map(|n| n.parse::<usize>().ok());
        let host_wallpaper = n.next().flatten() != Some(0);
        let corner = CORNERS[n.next().flatten().filter(|&c| c < 4).unwrap_or(1)].1;
        let vertical = n.next().flatten() == Some(1);
        Self {
            settings,
            timer,
            room: None,
            heard: Instant::now(),
            message: String::new(),
            typed: String::new(),
            code_focus: cx.focus_handle(),
            host_wallpaper,
            corner,
            vertical,
            uploaded: None,
            busy: false,
        }
    }

    fn save_prefs(&self) {
        let Some(path) = session_path() else {
            return;
        };
        let corner = CORNERS.iter().position(|c| c.1 == self.corner).unwrap_or(1);
        let text = format!(
            "{} {corner} {}",
            u8::from(self.host_wallpaper),
            u8::from(self.vertical)
        );
        if let Err(e) = std::fs::write(path.with_file_name("room_prefs.txt"), text) {
            eprintln!("could not save room choices: {e}");
        }
    }

    /// Optionally create, join or leave, then sync.
    fn request(
        &mut self,
        action: Option<(&'static str, &'static str, Value)>,
        cx: &mut Context<Self>,
    ) {
        let token = session_path().and_then(|p| std::fs::read_to_string(p).ok());
        let Some(token) = token else {
            if self.room.take().is_some() {
                self.show(cx);
            }
            return;
        };
        // Don't pile up polls on a slow connection.
        if self.busy && action.is_none() {
            return;
        }
        self.busy = true;
        let is_host = self.room.as_ref().is_some_and(|r| r.host);
        let body = if is_host {
            json!({ "timer": self.timer.read(cx).share(cx) })
        } else {
            json!({})
        };
        // The host sends the picture when it changes.
        let picture = {
            let bg = &self.settings.read(cx).settings.background;
            (bg.kind == BackgroundKind::Image)
                .then(|| bg.image_path.clone())
                .flatten()
        };
        let upload = self
            .room
            .as_ref()
            .filter(|r| r.host)
            .map(|r| (r.code.clone(), picture))
            .filter(|key| self.uploaded.as_ref() != Some(key));
        let wanted = self.host_wallpaper;
        let work = cx.background_executor().spawn(async move {
            if let Some((method, path, body)) = action {
                call(method, path, &token, Some(body))?;
            }
            if let Some((_, picture)) = &upload {
                if let Err(e) = upload_wallpaper(&token, picture.clone()) {
                    eprintln!("room wallpaper: {e}");
                }
            }
            let reply = call("POST", "/room/sync", &token, Some(body))?;
            let room: Option<Room> = serde_json::from_value(reply["room"].clone())?;
            if let Some(room) = &room {
                download_people(room.members.iter());
                if wanted && !room.host && room.wallpaper_v > 0 {
                    if let Some(path) = wallpaper_path(room.wallpaper_v).filter(|p| !p.exists()) {
                        if let Err(e) = download_wallpaper(&token, &path) {
                            eprintln!("room wallpaper: {e}");
                        }
                    }
                }
            }
            Ok::<_, anyhow::Error>((room, upload))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |page, cx| {
                page.busy = false;
                match result {
                    Ok((room, upload)) => {
                        if upload.is_some() {
                            page.uploaded = upload;
                        }
                        page.room = room;
                        page.heard = Instant::now();
                        page.message.clear();
                    }
                    Err(e) => page.message = e.to_string(),
                }
                page.show(cx);
            });
        })
        .detach();
    }

    /// Hand the current room to the Timer page.
    fn show(&mut self, cx: &mut Context<Self>) {
        let scene = self.room.as_ref().map(|room| {
            let guest = (!room.host).then(|| {
                let timer = room.timer.as_ref();
                let phase = match timer.map(|t| t.phase.as_str()) {
                    Some("short") => Phase::ShortBreak,
                    Some("long") => Phase::LongBreak,
                    _ => Phase::Focus,
                };
                let running = timer.is_some_and(|t| t.running) && !room.host_away;
                let mut remaining = timer.map_or(0, |t| t.remaining);
                if running {
                    remaining = remaining.saturating_sub(room.age);
                }
                Guest {
                    phase,
                    running,
                    total: Duration::from_millis(timer.map_or(0, |t| t.total)),
                    remaining: Duration::from_millis(remaining),
                    at: self.heard,
                }
            });
            let wallpaper = (self.host_wallpaper && !room.host && room.wallpaper_v > 0)
                .then(|| wallpaper_path(room.wallpaper_v))
                .flatten()
                .filter(|p| p.exists())
                .and_then(|p| p.to_str().map(str::to_string))
                .map(|p| (p, room.timer.as_ref().map_or(0, |t| t.blur)));
            Scene {
                guest,
                members: room.members.clone(),
                corner: self.corner,
                vertical: self.vertical,
                wallpaper,
            }
        });
        self.timer.update(cx, |timer, cx| timer.set_room(scene, cx));
        cx.notify();
    }

    fn join(&mut self, cx: &mut Context<Self>) {
        if self.typed.len() == 6 {
            let code = std::mem::take(&mut self.typed);
            self.request(Some(("POST", "/room/join", json!({ "code": code }))), cx);
        } else {
            self.message = "Room codes have 6 digits.".into();
            cx.notify();
        }
    }
}

impl Render for RoomsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.settings.read(cx).palette();
        let chip = |id: ElementId, label: &str, on: bool| {
            let chip = button(id, label, p);
            if on {
                chip.bg(rgba(0x80808055))
            } else {
                chip
            }
        };
        let signed_in = session_path().is_some_and(|p| p.exists());
        let page = div()
            .id("rooms-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .mx_2()
            .mb_2()
            .p_8()
            .gap_4()
            .rounded_xl()
            .bg(rgb(p.surface))
            .child(
                div()
                    .text_size(px(30.))
                    .font_weight(FontWeight::BOLD)
                    .child("Rooms"),
            )
            .child(
                div()
                    .text_color(rgb(p.muted_text))
                    .child(self.message.clone()),
            );
        if !signed_in {
            return page.child("Sign in with Discord on the Friends page first.");
        }

        let page =
            match &self.room {
                None => {
                    let typed = if self.typed.is_empty() {
                        "Type the 6-digit code".to_string()
                    } else {
                        self.typed.clone()
                    };
                    page.child(
                        div()
                            .flex()
                            .child(button("host", "Host a room", p).on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.request(Some(("POST", "/room", json!({}))), cx);
                                },
                            ))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                button("room-code", &typed, p)
                                    .w(px(220.))
                                    .track_focus(&self.code_focus)
                                    .focus(|s| s.border_color(rgb(p.accent)))
                                    .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                                        match e.keystroke.key.as_str() {
                                            "enter" => this.join(cx),
                                            "backspace" => {
                                                this.typed.pop();
                                            }
                                            k if k.len() == 1
                                                && k.as_bytes()[0].is_ascii_digit()
                                                && this.typed.len() < 6 =>
                                            {
                                                this.typed.push_str(k);
                                            }
                                            _ => return,
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                button("join", "Join", p)
                                    .on_click(cx.listener(|this, _, _, cx| this.join(cx))),
                            ),
                    )
                }
                Some(room) => {
                    let leave = if room.host {
                        "Delete room"
                    } else {
                        "Leave room"
                    };
                    let note = if room.host {
                        "You're hosting. Start the timer on the Timer page."
                    } else if room.host_away {
                        "The host is away."
                    } else {
                        "The host runs the timer."
                    };
                    page.child(
                        div()
                            .text_size(px(48.))
                            .font_weight(FontWeight::BOLD)
                            .child(room.code.clone()),
                    )
                    .child(note)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_4()
                            .children(room.members.iter().map(|person| {
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap_1()
                                    .child(avatar(person, 56.))
                                    .child(div().text_size(px(12.)).child(person.name.clone()))
                            })),
                    )
                    .child(div().flex().child(
                        button("leave", leave, p).on_click(cx.listener(|this, _, _, cx| {
                            this.request(Some(("DELETE", "/room", json!({}))), cx);
                        })),
                    ))
                }
            };

        let mut corners = div().flex().flex_wrap().gap_2();
        for (i, (label, corner)) in CORNERS.into_iter().enumerate() {
            corners = corners.child(
                chip(("corner", i).into(), label, self.corner == corner).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.corner = corner;
                        this.save_prefs();
                        this.show(cx);
                    },
                )),
            );
        }
        let mut direction = div().flex().gap_2();
        for (i, (label, vertical)) in [("Horizontal", false), ("Vertical", true)]
            .into_iter()
            .enumerate()
        {
            direction = direction.child(
                chip(("direction", i).into(), label, self.vertical == vertical).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.vertical = vertical;
                        this.save_prefs();
                        this.show(cx);
                    }),
                ),
            );
        }
        let wall = if self.host_wallpaper {
            "Host's wallpaper: on"
        } else {
            "Host's wallpaper: off"
        };
        page.child(div().pt_4().child("Pictures on the Timer page"))
            .child(corners)
            .child(direction)
            .child(div().pt_4().child("When you join a room"))
            .child(div().flex().child(
                chip("host-wall".into(), wall, self.host_wallpaper).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.host_wallpaper = !this.host_wallpaper;
                        this.save_prefs();
                        this.show(cx);
                    },
                )),
            ))
    }
}
