//! The Friends page: Discord sign-in, friend codes, requests and live status.
//! Network calls run on the background executor, never on the UI thread.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use anyhow::{bail, Context as _, Result};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::BarChart;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::*;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use studyroom_core::stats::compute;
use studyroom_core::Palette;

use crate::design::icons::icon;
use crate::design::widgets::avatar;
use crate::features::timer::view::TimerView;
use crate::services::history::{day_number, History};
use crate::shared::backend::{call, download_people, hex, Person, SERVER};
use crate::shared::paths::session_path;
use crate::shared::settings::SettingsModel;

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

fn download_avatars(data: &Snapshot) {
    download_people(data.friends.iter().chain(&data.requests).chain([&data.me]));
}

#[derive(Clone, Deserialize)]
struct Snapshot {
    me: Person,
    friends: Vec<Person>,
    requests: Vec<Person>,
}

#[derive(Clone)]
struct WeekBar {
    label: String,
    minutes: f64,
}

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
    code_input: Entity<InputState>,
    open: Option<String>,
    confirm_remove: bool,
    reported: Option<(&'static str, Instant)>,
}

impl FriendsPage {
    pub fn new(
        settings: Entity<SettingsModel>,
        timer: Entity<TimerView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        cx.spawn(async move |this, cx| loop {
            if this.update(cx, |page, cx| page.report(cx)).is_err() {
                break;
            }
            cx.background_executor().timer(Duration::from_secs(5)).await;
        })
        .detach();

        let code_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Type a friend's code"));
        cx.subscribe_in(
            &code_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.add_typed_code(window, cx);
                }
            },
        )
        .detach();

        let mut page = Self {
            settings,
            timer,
            token: session_path().and_then(|p| std::fs::read_to_string(p).ok()),
            data: None,
            message: String::new(),
            signing_in: false,
            code_input,
            open: None,
            confirm_remove: false,
            reported: None,
        };
        if page.token.is_some() {
            page.sync(cx);
        }
        page
    }

    pub fn discord_name(&self) -> Option<String> {
        self.data
            .as_ref()
            .map(|d| d.me.name.clone())
            .filter(|name| !name.is_empty())
    }

    pub fn friend_count(&self) -> usize {
        self.data.as_ref().map_or(0, |d| d.friends.len())
    }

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

    pub fn sync(&mut self, cx: &mut Context<Self>) {
        self.request(None, cx);
    }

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

    fn add_typed_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self
            .code_input
            .read(cx)
            .value()
            .to_string()
            .trim()
            .to_uppercase();
        if !code.is_empty() {
            self.code_input
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.request(Some(("POST", json!({ "code": code }))), cx);
        }
        cx.notify();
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
    h_flex()
        .items_center()
        .gap_2()
        .text_size(px(12.))
        .child(div().size(px(8.)).rounded_full().bg(rgb(color)))
        .child(Label::new(label))
}

fn duration(secs: u64) -> String {
    match (secs / 3600, secs % 3600 / 60) {
        (0, m) => format!("{m}m"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// Same visual shell as the Profile page sections.
fn section(title: &'static str, body: impl IntoElement) -> Div {
    v_flex()
        .w_full()
        .flex_none()
        .gap_3()
        .p_5()
        .rounded_xl()
        .border_1()
        .border_color(rgba(0x80808033))
        .bg(rgba(0x80808014))
        .child(
            Label::new(title)
                .text_size(px(16.))
                .font_weight(FontWeight::BOLD),
        )
        .child(body)
}

fn stat_card(label: &'static str, value: String, p: Palette) -> Div {
    v_flex()
        .flex_1()
        .min_w(px(140.))
        .p_4()
        .rounded_xl()
        .bg(rgba(0x80808018))
        .child(
            Label::new(value)
                .text_size(px(24.))
                .font_weight(FontWeight::BOLD),
        )
        .child(Label::new(label).text_color(rgb(p.muted_text)))
}

fn stat_chip(icon_name: &str, text: String, p: Palette) -> Div {
    h_flex()
        .items_center()
        .gap_1()
        .child(icon(icon_name, 16., rgb(p.muted_text)))
        .child(
            Label::new(text)
                .text_size(px(12.))
                .text_color(rgb(p.muted_text)),
        )
}

fn person_row(person: &Person, note: &str) -> Div {
    h_flex()
        .items_center()
        .gap_3()
        .p_3()
        .rounded_xl()
        .bg(rgba(0x80808018))
        .child(avatar(person, 40.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(Label::new(person.name.clone())),
        )
        .child(Label::new(note.to_string()).text_size(px(12.)))
}

fn friend_card(index: usize, person: &Person, p: Palette) -> Stateful<Div> {
    let (_, color) = status(&person.state);
    v_flex()
        .id(("friend", index))
        .items_center()
        .gap_2()
        .w(px(200.))
        .p_4()
        .rounded_xl()
        .border_1()
        .border_color(rgba(0x80808033))
        .bg(rgba(0x80808014))
        .cursor_pointer()
        .hover(|s| s.bg(rgba(0x80808030)))
        .child(
            div()
                .p(px(3.))
                .rounded_full()
                .border_2()
                .border_color(rgb(color))
                .child(avatar(person, 64.)),
        )
        .child(Label::new(person.name.clone()).font_weight(FontWeight::BOLD))
        .child(badge(&person.state))
        .child(
            Label::new(format!(
                "{} this week · {}d streak",
                duration(person.stats.last_7),
                person.stats.current_streak
            ))
            .text_size(px(12.))
            .text_color(rgb(p.muted_text)),
        )
}

/// The old friend stats, restyled with the Profile look.
fn profile(person: &Person, p: Palette) -> Div {
    let s = &person.stats;

    let header = h_flex()
        .w_full()
        .items_center()
        .gap_6()
        .child(
            div()
                .p(px(3.))
                .rounded_full()
                .border_2()
                .border_color(rgb(status(&person.state).1))
                .child(avatar(person, 96.)),
        )
        .child(
            v_flex()
                .gap_1()
                .min_w_0()
                .child(
                    Label::new(person.name.clone())
                        .text_size(px(28.))
                        .font_weight(FontWeight::BOLD),
                )
                .child(badge(&person.state))
                .child(
                    Label::new(format!(
                        "{} this week · {}d streak",
                        duration(s.last_7),
                        s.current_streak
                    ))
                    .text_size(px(13.))
                    .text_color(rgb(p.muted_text)),
                ),
        );

    let cards = h_flex()
        .flex_wrap()
        .gap_3()
        .child(stat_card("Today", duration(s.today), p))
        .child(stat_card("Last 7 days", duration(s.last_7), p))
        .child(stat_card("All time", duration(s.all_time), p))
        .child(stat_card(
            "Current streak",
            format!("{} days", s.current_streak),
            p,
        ))
        .child(stat_card(
            "Best streak",
            format!("{} days", s.longest_streak),
            p,
        ))
        .child(stat_card("Sessions", s.completed.to_string(), p));

    let today = chrono::Local::now();
    let week: Vec<WeekBar> = s
        .week
        .iter()
        .enumerate()
        .map(|(i, &secs)| {
            let day = today - chrono::Duration::days(6 - i as i64);
            WeekBar {
                label: day.format("%a").to_string(),
                minutes: secs as f64 / 60.0,
            }
        })
        .collect();

    v_flex()
        .w_full()
        .gap_5()
        .child(header)
        .child(section("Stats", cards))
        .child(section(
            "Last 7 days",
            v_flex()
                .w_full()
                .gap_2()
                .child(
                    div().h(px(180.)).w_full().child(
                        BarChart::new(week)
                            .band(|d| d.label.clone())
                            .value(|d| d.minutes)
                            .label(|d| {
                                if d.minutes > 0. {
                                    format!("{:.0}m", d.minutes)
                                } else {
                                    String::new()
                                }
                            })
                            .corner_radii(px(4.)),
                    ),
                )
                .child(
                    Label::new("Focus minutes per day")
                        .text_size(px(11.))
                        .text_color(rgb(p.muted_text)),
                ),
        ))
}

impl Render for FriendsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.settings.read(cx).palette();

        let mut title_row = h_flex().w_full().items_center().justify_between().child(
            Label::new("Friends")
                .text_size(px(28.))
                .font_weight(FontWeight::BOLD),
        );
        if self.token.is_some() {
            title_row = title_row.child(
                Button::new("refresh")
                    .label("Refresh")
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| this.sync(cx))),
            );
        }

        let mut page = v_flex()
            .id("friends-scroll")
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
            .child(title_row);

        if !self.message.is_empty() {
            page = page.child(Label::new(self.message.clone()).text_color(rgb(p.muted_text)));
        }

        if self.token.is_none() {
            let label = if self.signing_in {
                "Waiting for the browser..."
            } else {
                "Sign in with Discord"
            };
            return page.child(
                h_flex().child(Button::new("sign-in").label(label).primary().on_click(
                    cx.listener(|this, _, _, cx| {
                        if !this.signing_in {
                            this.sign_in(cx);
                            cx.notify();
                        }
                    }),
                )),
            );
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
                    h_flex()
                        .gap_2()
                        .child(Button::new("back").label("Back").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.open = None;
                                cx.notify();
                            },
                        )))
                        .child(
                            Button::new("remove")
                                .label(remove)
                                .danger()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.confirm_remove {
                                        this.open = None;
                                        this.request(
                                            Some(("DELETE", json!({ "id": id.clone() }))),
                                            cx,
                                        );
                                    }
                                    this.confirm_remove = !this.confirm_remove;
                                    cx.notify();
                                })),
                        ),
                )
                .child(profile(person, p));
        }

        if let Some(data) = &self.data {
            let mine = data.me.friend_code.clone();
            let me_name = data.me.name.clone();

            // Your code + add friend, same card look as Profile sections.
            page = page
                .child(
                    h_flex()
                        .items_center()
                        .gap_3()
                        .child(Label::new(format!("{me_name}, your code is {mine}")))
                        .child(
                            Button::new("copy")
                                .label("Copy")
                                .small()
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(mine.clone()));
                                })),
                        ),
                )
                .child(
                    Label::new("Friends can see your focus time, streaks and session count.")
                        .text_size(px(12.))
                        .text_color(rgb(p.muted_text)),
                )
                .child(section(
                    "Add a friend",
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .child(div().w(px(220.)).child(Input::new(&self.code_input)))
                        .child(Button::new("paste").label("Paste").on_click(cx.listener(
                            |this, _, window, cx| {
                                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text())
                                {
                                    let text = text
                                        .trim()
                                        .chars()
                                        .take(10)
                                        .collect::<String>()
                                        .to_uppercase();
                                    this.code_input
                                        .update(cx, |input, cx| input.set_value(text, window, cx));
                                    cx.notify();
                                }
                            },
                        )))
                        .child(Button::new("add").label("Add friend").primary().on_click(
                            cx.listener(|this, _, window, cx| this.add_typed_code(window, cx)),
                        )),
                ));

            if !data.requests.is_empty() {
                let mut list = v_flex().w_full().gap_2();
                for (i, person) in data.requests.iter().enumerate() {
                    let id = person.id.clone();
                    list = list.child(
                        person_row(person, "wants to be friends").child(
                            Button::new(("accept", i))
                                .label("Accept")
                                .primary()
                                .small()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.request(Some(("POST", json!({ "id": id.clone() }))), cx);
                                })),
                        ),
                    );
                }
                page = page.child(section("Requests", list));
            }

            let mut cards = h_flex().flex_wrap().gap_3();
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

            let body = if data.friends.is_empty() {
                v_flex().w_full().child(
                    Label::new("No friends yet. Share your code.").text_color(rgb(p.muted_text)),
                )
            } else {
                v_flex().w_full().child(cards)
            };
            page = page.child(section("Friends", body));
        }

        page.child(
            h_flex().child(
                Button::new("sign-out")
                    .label("Sign out")
                    .on_click(cx.listener(|this, _, _, cx| this.sign_out(cx))),
            ),
        )
    }
}
