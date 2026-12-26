//! The Rooms page: host or join with a 6-digit code. The host's timer drives
//! everyone's. The code is only ever shown here, never on the Timer page.

use std::io::{ErrorKind, Read};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    Icon, Sizable as _,
};
use gpui_kit::*;
use serde::Deserialize;
use serde_json::{json, Value};
use studyroom_core::{BackgroundKind, Phase};
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

use crate::design::widgets::{avatar, button};
use crate::features::timer::view::TimerView;
use crate::shared::backend::{call, download_people, Person, SERVER};
use crate::shared::paths::session_path;
use crate::shared::settings::SettingsModel;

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
            self.remaining.saturating_sub(self.at.elapsed())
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

#[derive(Clone, PartialEq, Deserialize)]
struct SharedTimer {
    phase: String,
    running: bool,
    remaining: u64,
    total: u64,
    #[serde(default)]
    blur: u32,
}

/// What the server sends whenever something in the room changes.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct State {
    code: String,
    /// My own id, to leave myself out of the kick buttons.
    you: String,
    host: bool,
    host_away: bool,
    timer: Option<SharedTimer>,
    age: u64,
    wallpaper_v: u64,
    members: Vec<Person>,
}

#[derive(Clone, Deserialize)]
struct Room {
    code: String,
    host: bool,
    #[serde(skip)]
    state: State,
}

enum Event {
    Up,
    State(State),
    Lost,
    Closed,
}

/// The live connection, on its own thread. Dropping it ends the thread.
struct Link {
    send: Sender<String>,
    events: Receiver<Event>,
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

fn connect(token: &str) -> Result<Socket> {
    let url = format!("{}/room/socket", SERVER.replacen("https", "wss", 1));
    let mut request = url.into_client_request()?;
    request
        .headers_mut()
        .insert("Authorization", format!("Bearer {token}").parse()?);
    let (socket, _) = tungstenite::connect(request)?;
    // Short reads, so outgoing messages aren't stuck behind incoming ones.
    let wait = Some(Duration::from_millis(300));
    match socket.get_ref() {
        MaybeTlsStream::Plain(s) => s.set_read_timeout(wait)?,
        MaybeTlsStream::Rustls(s) => s.sock.set_read_timeout(wait)?,
        _ => bail!("unsupported connection"),
    }
    Ok(socket)
}

/// Runs one connection until it drops. `Ok(true)` means stop for good.
fn talk(
    socket: &mut Socket,
    token: &str,
    wanted: bool,
    outgoing: &Receiver<String>,
    events: &Sender<Event>,
) -> Result<bool> {
    let (mut pinged, mut heard) = (Instant::now(), Instant::now());
    // Anything queued while offline is stale; the page sends the current timer.
    while outgoing.try_recv().is_ok() {}
    if events.send(Event::Up).is_err() {
        return Ok(true);
    }
    loop {
        match outgoing.try_recv() {
            Ok(text) => socket.send(Message::Text(text))?,
            Err(TryRecvError::Disconnected) => return Ok(true),
            Err(TryRecvError::Empty) => {}
        }
        // Free for the server, and shows whether the line is still alive.
        if pinged.elapsed() > Duration::from_secs(30) {
            socket.send(Message::Text("ping".into()))?;
            pinged = Instant::now();
        }
        if heard.elapsed() > Duration::from_secs(75) {
            bail!("connection went quiet");
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                heard = Instant::now();
                let Ok(state) = serde_json::from_str::<State>(&text) else {
                    continue;
                };
                download_people(state.members.iter());
                if wanted && state.wallpaper_v > 0 {
                    if let Some(path) = wallpaper_path(state.wallpaper_v).filter(|p| !p.exists()) {
                        if let Err(e) = download_wallpaper(token, &path) {
                            eprintln!("room wallpaper: {e}");
                        }
                    }
                }
                if events.send(Event::State(state)).is_err() {
                    return Ok(true);
                }
            }
            // 4000: the room is gone or we left. 4001: signed in elsewhere.
            Ok(Message::Close(frame)) => {
                return match frame.map(|f| u16::from(f.code)) {
                    Some(4000 | 4001) => Ok(true),
                    _ => bail!("connection closed"),
                };
            }
            Ok(_) => heard = Instant::now(),
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return Err(e.into()),
        }
    }
}

fn open_link(token: String, wanted: bool) -> Link {
    let (send, outgoing) = mpsc::channel::<String>();
    let (events_tx, events) = mpsc::channel();
    std::thread::spawn(move || {
        let mut wait = 2;
        loop {
            match connect(&token) {
                Ok(mut socket) => {
                    wait = 2;
                    let done = talk(&mut socket, &token, wanted, &outgoing, &events_tx);
                    let _ = socket.close(None);
                    if matches!(done, Ok(true)) {
                        break;
                    }
                }
                Err(e) => eprintln!("room: {e}"),
            }
            if events_tx.send(Event::Lost).is_err() {
                return;
            }
            // Back off, so a broken connection can't hammer the server.
            std::thread::sleep(Duration::from_secs(wait));
            wait = (wait * 2).min(60);
        }
        let _ = events_tx.send(Event::Closed);
    });
    Link { send, events }
}

fn wallpaper_path(version: u64) -> Option<PathBuf> {
    session_path().map(|p| p.with_file_name(format!("room_{version}.jpg")))
}

/// Shrinks the host's picture and uploads it. No picture sends an empty body.
fn upload_wallpaper(token: &str, source: Option<String>) -> Result<()> {
    let mut jpeg = std::io::Cursor::new(Vec::new());
    if let Some(source) = source {
        let picture =
            crate::features::wallpaper::image::decode_limited(std::path::Path::new(&source))?
                .thumbnail(1600, 1000)
                .to_rgb8();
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

fn token() -> Option<String> {
    session_path().and_then(|p| std::fs::read_to_string(p).ok())
}

pub struct RoomsPage {
    settings: Entity<SettingsModel>,
    timer: Entity<TimerView>,
    room: Option<Room>,
    heard: Instant,
    link: Option<Link>,
    /// The last timer sent as host, and when.
    sent: Option<(SharedTimer, Instant)>,
    message: String,
    code_input: Entity<InputState>,
    host_wallpaper: bool,
    corner: Corner,
    vertical: bool,
    /// The host picture already uploaded to this room.
    uploaded: Option<(String, Option<String>)>,
}

impl RoomsPage {
    pub fn new(
        settings: Entity<SettingsModel>,
        timer: Entity<TimerView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        // A local check only: nothing here talks to the server.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            if this.update(cx, |page, cx| page.pump(cx)).is_err() {
                break;
            }
        })
        .detach();
        // Am I still in a room from last time?
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |page, cx| page.request(None, cx));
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
        let code_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Type the 6-digit code")
                .mask_pattern("999999")
        });
        cx.subscribe_in(
            &code_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.join(window, cx);
                }
            },
        )
        .detach();
        Self {
            settings,
            timer,
            room: None,
            heard: Instant::now(),
            link: None,
            sent: None,
            message: String::new(),
            code_input,
            host_wallpaper,
            corner,
            vertical,
            uploaded: None,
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

    /// Optionally create, join or leave, then ask which room I'm in.
    fn request(
        &mut self,
        action: Option<(&'static str, &'static str, Value)>,
        cx: &mut Context<Self>,
    ) {
        let Some(token) = token() else {
            return;
        };
        let work = cx.background_executor().spawn(async move {
            if let Some((method, path, body)) = action {
                call(method, path, &token, Some(body))?;
            }
            let reply = call("GET", "/room", &token, None)?;
            Ok::<_, anyhow::Error>(serde_json::from_value::<Option<Room>>(
                reply["room"].clone(),
            )?)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |page, cx| {
                match result {
                    Ok(room) => {
                        page.message.clear();
                        page.enter(room);
                    }
                    Err(e) => page.message = e.to_string(),
                }
                page.show(cx);
            });
        })
        .detach();
    }

    /// Switch rooms: a new room gets a new connection.
    fn enter(&mut self, room: Option<Room>) {
        let same = self.room.as_ref().map(|r| &r.code) == room.as_ref().map(|r| &r.code);
        if same && self.link.is_some() {
            return;
        }
        self.sent = None;
        self.uploaded = None;
        self.link = room
            .as_ref()
            .and_then(|r| token().map(|t| open_link(t, self.host_wallpaper && !r.host)));
        self.room = room;
    }

    /// Twice a second: take in news, and as host send what changed.
    fn pump(&mut self, cx: &mut Context<Self>) {
        if self.link.is_some() && token().is_none() {
            self.enter(None);
            self.show(cx);
            return;
        }
        let mut changed = false;
        let mut closed = false;
        while let Some(event) = self.link.as_ref().and_then(|l| l.events.try_recv().ok()) {
            changed = true;
            match event {
                Event::Up => self.sent = None,
                Event::State(state) => {
                    self.heard = Instant::now();
                    self.message.clear();
                    if let Some(room) = &mut self.room {
                        // The host can change when someone leaves.
                        room.host = state.host;
                        if !state.code.is_empty() {
                            room.code = state.code.clone();
                        }
                        room.state = state;
                    }
                }
                Event::Lost => {
                    self.message = "Reconnecting...".into();
                    // Stop a guest's clock until the server is back.
                    if let Some(room) = &mut self.room {
                        room.state.host_away = true;
                    }
                }
                Event::Closed => closed = true,
            }
        }
        if closed {
            self.link = None;
            self.room = None;
            self.message = "You're no longer in that room.".into();
        }
        if changed {
            self.show(cx);
        }
        if self.room.as_ref().is_some_and(|r| r.host) {
            self.send_timer(cx);
            self.send_wallpaper(cx);
        }
    }

    /// Sends only on a real change: start, pause, phase, reset or length.
    fn send_timer(&mut self, cx: &mut Context<Self>) {
        let value = self.timer.read(cx).share(cx);
        let Ok(now) = serde_json::from_value::<SharedTimer>(value.clone()) else {
            return;
        };
        let changed = match &self.sent {
            Some((old, at)) => {
                let passed = if old.running {
                    at.elapsed().as_millis() as u64
                } else {
                    0
                };
                old.phase != now.phase
                    || old.running != now.running
                    || old.total != now.total
                    || old.blur != now.blur
                    || old.remaining.saturating_sub(passed).abs_diff(now.remaining) > 2000
            }
            None => true,
        };
        if let (true, Some(link)) = (changed, &self.link) {
            if link
                .send
                .send(json!({ "timer": value }).to_string())
                .is_ok()
            {
                self.sent = Some((now, Instant::now()));
            }
        }
    }

    /// Uploads my picture when it changes.
    fn send_wallpaper(&mut self, cx: &mut Context<Self>) {
        let picture = {
            let bg = &self.settings.read(cx).settings.background;
            (bg.kind == BackgroundKind::Image)
                .then(|| bg.image_path.clone())
                .flatten()
        };
        let Some(key) = self.room.as_ref().map(|r| (r.code.clone(), picture)) else {
            return;
        };
        if self.uploaded.as_ref() == Some(&key) {
            return;
        }
        let Some(token) = token() else {
            return;
        };
        let source = key.1.clone();
        self.uploaded = Some(key);
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = upload_wallpaper(&token, source) {
                    eprintln!("room wallpaper: {e}");
                }
            })
            .detach();
    }

    /// Hand the current room to the Timer page.
    fn show(&mut self, cx: &mut Context<Self>) {
        let scene = self.room.as_ref().map(|room| {
            let guest = (!room.host).then(|| {
                let timer = room.state.timer.as_ref();
                let phase = match timer.map(|t| t.phase.as_str()) {
                    Some("short") => Phase::ShortBreak,
                    Some("long") => Phase::LongBreak,
                    _ => Phase::Focus,
                };
                let running = timer.is_some_and(|t| t.running) && !room.state.host_away;
                let mut remaining = timer.map_or(0, |t| t.remaining);
                // Even with the host away, time passed until it left counts.
                if timer.is_some_and(|t| t.running) {
                    remaining = remaining.saturating_sub(room.state.age);
                }
                Guest {
                    phase,
                    running,
                    total: Duration::from_millis(timer.map_or(0, |t| t.total)),
                    remaining: Duration::from_millis(remaining),
                    at: self.heard,
                }
            });
            let wallpaper = (self.host_wallpaper && !room.host && room.state.wallpaper_v > 0)
                .then(|| wallpaper_path(room.state.wallpaper_v))
                .flatten()
                .filter(|p| p.exists())
                .and_then(|p| p.to_str().map(str::to_string))
                .map(|p| (p, room.state.timer.as_ref().map_or(0, |t| t.blur)));
            Scene {
                guest,
                members: room.state.members.clone(),
                corner: self.corner,
                vertical: self.vertical,
                wallpaper,
            }
        });
        self.timer.update(cx, |timer, cx| timer.set_room(scene, cx));
        cx.notify();
    }

    fn join(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.code_input.read(cx).value().to_string();
        if code.len() == 6 {
            self.code_input
                .update(cx, |input, cx| input.set_value("", window, cx));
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
                None => page
                    .child(
                        div().flex().child(
                            Button::new("host")
                                .icon(Icon::empty().path("studyroom/confetti.svg"))
                                .primary()
                                .large()
                                .label("Host a room")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.request(Some(("POST", "/room", json!({}))), cx);
                                })),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(div().w(px(220.)).child(Input::new(&self.code_input)))
                            .child(Button::new("join").label("Join").primary().on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.join(window, cx);
                                }),
                            )),
                    ),
                Some(room) => {
                    let note = if room.host {
                        "You're hosting. Start the timer on the Timer page."
                    } else if room.state.host_away {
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
                    .child(div().flex().flex_wrap().gap_4().children(
                        room.state.members.iter().enumerate().map(|(i, person)| {
                            let id = person.id.clone();
                            let can_kick = room.host && person.id != room.state.you;
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_1()
                                .child(avatar(person, 56.))
                                .child(div().text_size(px(12.)).child(person.name.clone()))
                                .children(can_kick.then(|| {
                                    button(("kick", i), "Kick", p).text_size(px(12.)).on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            let body = json!({ "id": id.clone() });
                                            this.request(Some(("POST", "/room/kick", body)), cx);
                                        }),
                                    )
                                }))
                        }),
                    ))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(button("leave", "Leave room", p).on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.request(Some(("DELETE", "/room", json!({}))), cx);
                                },
                            )))
                            .children(room.host.then(|| {
                                button("new-code", "New code", p).on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.request(Some(("POST", "/room/code", json!({}))), cx);
                                    },
                                ))
                            }))
                            .children(room.host.then(|| {
                                button("delete", "Delete room", p).on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.request(Some(("DELETE", "/room/all", json!({}))), cx);
                                    },
                                ))
                            })),
                    )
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
                        // Reconnect, so the picture is fetched if now wanted.
                        this.link = None;
                        this.enter(this.room.clone());
                        this.show(cx);
                    },
                )),
            ))
    }
}
