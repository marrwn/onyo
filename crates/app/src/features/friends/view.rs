//! The Friends page: Discord sign-in, friend codes, requests and live status.
//! Network calls run on the background executor, never on the UI thread.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{bail, Context as _, Result};
use gpui_kit::*;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use studyroom_core::stats::compute;
use studyroom_core::Palette;

use crate::features::timer::view::TimerView;
use crate::services::history::{day_number, History};
use crate::shared::settings::SettingsModel;

pub(crate) const SERVER: &str = "https://studyroom-server.securityres.workers.dev";

#[derive(Clone, Deserialize)]
pub(crate) struct Person {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    friend_code: String,
    #[serde(default)]
    avatar: Option<String>,
    #[serde(default)]
    stats: Progress,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Progress {
    today: u64,
    last_7: u64,
    all_time: u64,
    completed: u64,
    current_streak: u64,
    longest_streak: u64,
    /// Seconds per day, oldest first, ending today.
    week: Vec<u64>,
}

/// What friends get to see, from the local history.
fn my_progress() -> Value {
    let today = day_number(chrono::Local::now());
    let sessions = History::open()
        .and_then(|h| h.all().ok())
        .unwrap_or_default();
    let s = compute(&sessions, today);
    let week: Vec<u64> = (today - 6..=today)
        .map(|d| s.per_day.get(&d).copied().unwrap_or(0))
        .collect();
    json!({
        "today": s.today,
        "last_7": s.last_7,
        "all_time": s.all_time,
        "completed": s.completed,
        "current_streak": s.current_streak,
        "longest_streak": s.longest_streak,
        "week": week,
    })
}

/// Where a downloaded picture is kept. The URL changes when the picture does.
pub(crate) fn avatar_path(url: &str) -> Option<PathBuf> {
    let name = hex(&Sha256::digest(url.as_bytes()));
    session_path().map(|p| p.with_file_name(format!("avatar_{name}.png")))
}

fn download_avatars(data: &Snapshot) {
    download_people(data.friends.iter().chain(&data.requests).chain([&data.me]));
}

pub(crate) fn download_people<'a>(people: impl Iterator<Item = &'a Person>) {
    for url in people.filter_map(|p| p.avatar.as_deref()) {
        let Some(path) = avatar_path(url).filter(|p| !p.exists()) else {
            continue;
        };
        if !url.starts_with("https://cdn.discordapp.com/") {
            continue;
        }
        let Ok(response) = ureq::get(url).timeout(Duration::from_secs(10)).call() else {
            continue;
        };
        let mut bytes = Vec::new();
        let read = response
            .into_reader()
            .take(2 * 1024 * 1024)
            .read_to_end(&mut bytes);
        if read.is_ok() {
            let _ = std::fs::write(path, bytes);
        }
    }
}

#[derive(Clone, Deserialize)]
struct Snapshot {
    me: Person,
    friends: Vec<Person>,
    requests: Vec<Person>,
}

pub(crate) fn session_path() -> Option<PathBuf> {
    crate::shared::paths::session_path()
}

pub(crate) fn call(method: &str, path: &str, token: &str, body: Option<Value>) -> Result<Value> {
    let request = ureq::request(method, &format!("{SERVER}{path}"))
        .timeout(Duration::from_secs(15))
        .set("Authorization", &format!("Bearer {token}"));
    let response = match body {
        Some(body) => request.send_json(body),
        None => request.call(),
    };
    match response {
        Ok(r) => Ok(r.into_json()?),
        Err(ureq::Error::Status(401, _)) => bail!("signed out"),
        Err(ureq::Error::Status(_, r)) => {
            let body: Value = r.into_json().unwrap_or_default();
            bail!("{}", body["error"].as_str().unwrap_or("server error"))
        }
        Err(e) => Err(e.into()),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Waits for the browser to come back to 127.0.0.1, then trades the code
/// for a session token.
fn finish_sign_in(listener: TcpListener, verifier: String) -> Result<String> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + Duration::from_secs(180);
    let code = loop {
        if Instant::now() > deadline {
            bail!("sign-in timed out");
        }
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut request = String::new();
        let _ = BufReader::new((&stream).take(2049)).read_line(&mut request);
        let mut parts = request.split_whitespace();
        let code =
            (request.len() <= 2048 && request.ends_with('\n') && parts.next() == Some("GET"))
                .then(|| parts.next()?.strip_prefix("/?code=").map(str::to_string))
                .flatten();
        let text = "You can close this tab and go back to the app.";
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
            text.len()
        );
        if let Some(code) = code {
            break code;
        }
    };
    let response: Value = ureq::post(&format!("{SERVER}/token"))
        .timeout(Duration::from_secs(15))
        .send_json(json!({ "code": code, "verifier": verifier }))?
        .into_json()?;
    Ok(response["token"].as_str().context("no token")?.to_string())
}

/// Writes the token so only this user can read it (Unix).
fn save_token(path: &std::path::Path, token: &str) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    file.write_all(token.as_bytes())
}

pub struct FriendsPage {
    settings: Entity<SettingsModel>,
    timer: Entity<TimerView>,
    token: Option<String>,
    data: Option<Snapshot>,
    message: String,
    signing_in: bool,
    code: String,
    code_focus: FocusHandle,
    /// Id of the friend whose profile is open.
    open: Option<String>,
    confirm_remove: bool,
    /// The last status sent, and when.
    reported: Option<(&'static str, Instant)>,
}

impl FriendsPage {
    pub fn new(
        settings: Entity<SettingsModel>,
        timer: Entity<TimerView>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        // The check every few seconds is local. The server hears from us only
        // when the status changes, or every 10 minutes to stay "online".
        cx.spawn(async move |this, cx| loop {
            if this.update(cx, |page, cx| page.report(cx)).is_err() {
                break;
            }
            cx.background_executor().timer(Duration::from_secs(5)).await;
        })
        .detach();
        Self {
            settings,
            timer,
            token: session_path().and_then(|p| std::fs::read_to_string(p).ok()),
            data: None,
            message: String::new(),
            signing_in: false,
            code: String::new(),
            code_focus: cx.focus_handle(),
            open: None,
            confirm_remove: false,
            reported: None,
        }
    }

    /// Tell the server my status, only if it changed or is getting old.
    fn report(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else {
            return;
        };
        let state = self.timer.read(cx).status();
        let fresh = self
            .reported
            .is_some_and(|(old, at)| old == state && at.elapsed() < Duration::from_secs(600));
        if fresh {
            return;
        }
        // Marked before sending, so a failure waits for the next change or
        // heartbeat instead of retrying every few seconds.
        self.reported = Some((state, Instant::now()));
        let body = json!({ "state": state, "stats": my_progress() });
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = call("PUT", "/status", &token, Some(body)) {
                    eprintln!("status: {e}");
                }
            })
            .detach();
    }

    /// Send my status and fetch the list. Used when the page is opened.
    pub fn sync(&mut self, cx: &mut Context<Self>) {
        self.request(None, cx);
    }

    /// Optionally do one action first, then send status and reload.
    fn request(&mut self, action: Option<(&'static str, Value)>, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else {
            return;
        };
        let state = self.timer.read(cx).status();
        let stats = my_progress();
        let work = cx.background_executor().spawn(async move {
            if let Some((method, body)) = action {
                call(method, "/friends", &token, Some(body))?;
            }
            call(
                "PUT",
                "/status",
                &token,
                Some(json!({ "state": state, "stats": stats })),
            )?;
            let data = call("GET", "/friends", &token, None)?;
            let data: Snapshot = serde_json::from_value(data)?;
            download_avatars(&data);
            Ok::<Snapshot, anyhow::Error>(data)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |page, cx| {
                match result {
                    Ok(data) => {
                        page.data = Some(data);
                        page.message.clear();
                    }
                    Err(e) if e.to_string() == "signed out" => page.sign_out(cx),
                    Err(e) => page.message = e.to_string(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sign_in(&mut self, cx: &mut Context<Self>) {
        let mut secret = [0u8; 32];
        let started = getrandom::getrandom(&mut secret)
            .map_err(|_| anyhow::anyhow!("no random source"))
            .and_then(|_| Ok(TcpListener::bind("127.0.0.1:0")?));
        let listener = match started {
            Ok(listener) => listener,
            Err(e) => {
                self.message = e.to_string();
                return;
            }
        };
        let Ok(address) = listener.local_addr() else {
            return;
        };
        let verifier = hex(&secret);
        let challenge = hex(&Sha256::digest(verifier.as_bytes()));
        cx.open_url(&format!(
            "{SERVER}/login?port={}&challenge={challenge}",
            address.port()
        ));
        self.signing_in = true;
        self.message = "Finish signing in in your browser.".into();
        let work = cx
            .background_executor()
            .spawn(async move { finish_sign_in(listener, verifier) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |page, cx| {
                page.signing_in = false;
                match result {
                    Ok(token) => {
                        if let Some(path) = session_path() {
                            if let Err(e) = save_token(&path, &token) {
                                eprintln!("could not save the session: {e}");
                            }
                        }
                        page.token = Some(token);
                        page.message = "Loading...".into();
                        page.sync(cx);
                    }
                    Err(e) => page.message = e.to_string(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.token = None;
        self.reported = None;
        self.data = None;
        self.message.clear();
        if let Some(path) = session_path() {
            let _ = std::fs::remove_file(path);
        }
        cx.notify();
    }

    fn add_typed_code(&mut self, cx: &mut Context<Self>) {
        let code = std::mem::take(&mut self.code);
        if !code.is_empty() {
            self.request(Some(("POST", json!({ "code": code }))), cx);
        }
        cx.notify();
    }
}

pub(crate) fn button(id: impl Into<ElementId>, label: &str, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px_3()
        .py_1()
        .rounded_lg()
        .border_1()
        .border_color(rgb(p.panel_border))
        .cursor_pointer()
        .hover(|s| s.opacity(0.7))
        .child(label.to_string())
}

pub(crate) fn avatar(person: &Person, size: f32) -> AnyElement {
    let file = person
        .avatar
        .as_deref()
        .and_then(avatar_path)
        .filter(|p| p.exists());
    match file {
        Some(path) => img(path)
            .flex_none()
            .size(px(size))
            .rounded_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(size))
            .rounded_full()
            .bg(rgba(0x80808055))
            .text_size(px(size * 0.4))
            .child(
                person
                    .name
                    .chars()
                    .take(1)
                    .collect::<String>()
                    .to_uppercase(),
            )
            .into_any_element(),
    }
}

fn status(state: &str) -> (&'static str, u32) {
    match state {
        "focus" => ("Focusing", 0x4cc36c),
        "break" => ("On a break", 0x5aa9e6),
        "idle" => ("Online", 0xbbbbbb),
        _ => ("Offline", 0x666666),
    }
}

fn badge(state: &str) -> Div {
    let (label, color) = status(state);
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(12.))
        .child(div().size(px(8.)).rounded_full().bg(rgb(color)))
        .child(label)
}

fn duration(secs: u64) -> String {
    match (secs / 3600, secs % 3600 / 60) {
        (0, m) => format!("{m}m"),
        (h, m) => format!("{h}h {m}m"),
    }
}

fn person_row(person: &Person, note: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .p_3()
        .rounded_xl()
        .bg(rgba(0x80808018))
        .child(avatar(person, 40.))
        .child(div().flex_1().min_w_0().child(person.name.clone()))
        .child(div().text_size(px(12.)).child(note.to_string()))
}

fn friend_card(index: usize, person: &Person, p: Palette) -> Stateful<Div> {
    let (_, color) = status(&person.state);
    div()
        .id(("friend", index))
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .w(px(190.))
        .p_4()
        .rounded_xl()
        .border_1()
        .border_color(rgb(p.panel_border))
        .bg(rgba(0x80808014))
        .cursor_pointer()
        .hover(|s| s.bg(rgba(0x80808030)))
        // The ring around the picture shows the status at a glance.
        .child(
            div()
                .p(px(3.))
                .rounded_full()
                .border_2()
                .border_color(rgb(color))
                .child(avatar(person, 64.)),
        )
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .child(person.name.clone()),
        )
        .child(badge(&person.state))
        .child(
            div()
                .text_size(px(12.))
                .text_color(rgb(p.muted_text))
                .child(format!(
                    "{} this week · {}d streak",
                    duration(person.stats.last_7),
                    person.stats.current_streak
                )),
        )
}

fn profile(person: &Person, p: Palette) -> Div {
    let s = &person.stats;
    let stat = |label: &'static str, value: String| {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(140.))
            .p_4()
            .rounded_xl()
            .bg(rgba(0x80808018))
            .child(
                div()
                    .text_size(px(24.))
                    .font_weight(FontWeight::BOLD)
                    .child(value),
            )
            .child(div().text_color(rgb(p.muted_text)).child(label))
    };
    let peak = s.week.iter().copied().max().unwrap_or(0).max(1);
    let today = chrono::Local::now();
    let mut bars = div().flex().items_end().gap_3();
    for (i, &secs) in s.week.iter().enumerate() {
        let day = today - chrono::Duration::days(6 - i as i64);
        bars = bars.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .child(div().text_size(px(11.)).child(duration(secs)))
                .child(
                    div()
                        .w(px(36.))
                        .h(px(4. + 100. * secs as f32 / peak as f32))
                        .rounded_md()
                        .bg(rgb(p.accent)),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(p.muted_text))
                        .child(day.format("%a").to_string()),
                ),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(avatar(person, 96.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(28.))
                                .font_weight(FontWeight::BOLD)
                                .child(person.name.clone()),
                        )
                        .child(badge(&person.state)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(stat("Today", duration(s.today)))
                .child(stat("Last 7 days", duration(s.last_7)))
                .child(stat("All time", duration(s.all_time)))
                .child(stat("Current streak", format!("{} days", s.current_streak)))
                .child(stat("Best streak", format!("{} days", s.longest_streak)))
                .child(stat("Sessions", s.completed.to_string())),
        )
        .child(bars)
}

impl Render for FriendsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.settings.read(cx).palette();
        let mut page = div()
            .id("friends-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .mx_2()
            .mb_2()
            .p_8()
            .gap_3()
            .rounded_xl()
            .bg(rgb(p.surface))
            .child(
                div()
                    .text_size(px(30.))
                    .font_weight(FontWeight::BOLD)
                    .child("Friends"),
            )
            .child(
                div()
                    .text_color(rgb(p.muted_text))
                    .child(self.message.clone()),
            );

        if self.token.is_none() {
            let label = if self.signing_in {
                "Waiting for the browser..."
            } else {
                "Sign in with Discord"
            };
            return page.child(div().flex().child(button("sign-in", label, p).on_click(
                cx.listener(|this, _, _, cx| {
                    if !this.signing_in {
                        this.sign_in(cx);
                        cx.notify();
                    }
                }),
            )));
        }

        let opened = self.data.as_ref().and_then(|d| {
            let id = self.open.as_ref()?;
            d.friends.iter().find(|f| &f.id == id)
        });
        if let Some(person) = opened {
            let id = person.id.clone();
            let remove = if self.confirm_remove {
                "Click again to remove"
            } else {
                "Remove friend"
            };
            return page
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            button("back", "Back", p).on_click(cx.listener(|this, _, _, cx| {
                                this.open = None;
                                cx.notify();
                            })),
                        )
                        .child(button("remove", remove, p).on_click(cx.listener(
                            move |this, _, _, cx| {
                                if this.confirm_remove {
                                    this.open = None;
                                    this.request(Some(("DELETE", json!({ "id": id.clone() }))), cx);
                                }
                                this.confirm_remove = !this.confirm_remove;
                                cx.notify();
                            },
                        ))),
                )
                .child(profile(person, p));
        }

        page = page.child(div().flex().child(
            button("refresh", "Refresh", p).on_click(cx.listener(|this, _, _, cx| this.sync(cx))),
        ));

        if let Some(data) = &self.data {
            let mine = data.me.friend_code.clone();
            let typed = if self.code.is_empty() {
                "Type a friend's code".to_string()
            } else {
                self.code.clone()
            };
            page = page
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(format!("{}, your code is {mine}", data.me.name))
                        .child(button("copy", "Copy", p).on_click(cx.listener(
                            move |_, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(mine.clone()));
                            },
                        ))),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(p.muted_text))
                        .child("Friends can see your focus time, streaks and session count."),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            button("code-box", &typed, p)
                                .w(px(220.))
                                .track_focus(&self.code_focus)
                                .focus(|s| s.border_color(rgb(p.accent)))
                                .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                                    match e.keystroke.key.as_str() {
                                        "enter" => this.add_typed_code(cx),
                                        "backspace" => {
                                            this.code.pop();
                                        }
                                        k if k.len() == 1
                                            && k.as_bytes()[0].is_ascii_alphanumeric()
                                            && this.code.len() < 10 =>
                                        {
                                            this.code.push_str(&k.to_uppercase());
                                        }
                                        _ => return,
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(button("paste", "Paste", p).on_click(cx.listener(
                            |this, _, _, cx| {
                                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text())
                                {
                                    this.code = text.trim().chars().take(10).collect();
                                    cx.notify();
                                }
                            },
                        )))
                        .child(
                            button("add", "Add friend", p)
                                .on_click(cx.listener(|this, _, _, cx| this.add_typed_code(cx))),
                        ),
                );

            for (i, person) in data.requests.iter().enumerate() {
                let id = person.id.clone();
                page = page.child(person_row(person, "wants to be friends").child(
                    button(("accept", i), "Accept", p).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.request(Some(("POST", json!({ "id": id.clone() }))), cx);
                        },
                    )),
                ));
            }
            let mut cards = div().flex().flex_wrap().gap_3();
            for (i, person) in data.friends.iter().enumerate() {
                let id = person.id.clone();
                cards = cards.child(friend_card(i, person, p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.open = Some(id.clone());
                        this.confirm_remove = false;
                        cx.notify();
                    },
                )));
            }
            page = page.child(cards);
            if data.friends.is_empty() {
                page = page.child("No friends yet. Share your code.");
            }
        }

        page.child(
            div().flex().child(
                button("sign-out", "Sign out", p)
                    .on_click(cx.listener(|this, _, _, cx| this.sign_out(cx))),
            ),
        )
    }
}
