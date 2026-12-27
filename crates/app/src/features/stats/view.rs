//! The Profile page: who you are and how consistently you focus.

use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDate};
use gpui_kit::component::avatar::Avatar;
use gpui_kit::component::chart::{BarChart, LineChart, PieChart, RadarChart};
use gpui_kit::component::label::Label;
use gpui_kit::component::tab::{Tab as KitTab, TabBar};
use gpui_kit::component::Sizable;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use studyroom_core::stats::{compute, weekday, Stats, STREAK_MIN_SECS};
use studyroom_core::Palette;

use crate::design::icons::icon;
use crate::features::friends::view::FriendsPage;
use crate::services::history::{day_number, History};
use crate::shared::settings::SettingsModel;

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Overview,
    Patterns,
    Sky,
}

#[derive(Clone)]
struct DayBar {
    label: String,
    minutes: f64,
}

#[derive(Clone)]
struct TrendPoint {
    x: String,
    y: f64,
}

#[derive(Clone)]
struct PieSlice {
    value: f32,
    color: Rgba,
}

#[derive(Clone)]
struct WeekdayPoint {
    day: String,
    hours: f64,
}

pub struct StatsPage {
    tab: Tab,
    settings: Entity<SettingsModel>,
    friends_page: Entity<FriendsPage>,
    stats: Stats,
    today: i64,
}

fn date(day: i64) -> Option<NaiveDate> {
    NaiveDate::from_num_days_from_ce_opt(i32::try_from(day + 719_163).ok()?)
}

impl StatsPage {
    pub fn new(
        settings: Entity<SettingsModel>,
        friends_page: Entity<FriendsPage>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        cx.observe(&friends_page, |_, _, cx| cx.notify()).detach();
        Self {
            tab: Tab::Overview,
            settings,
            friends_page,
            stats: Stats::default(),
            today: 0,
        }
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.today = day_number(Local::now());
        let sessions = History::open()
            .and_then(|h| h.all().ok())
            .unwrap_or_default();
        self.stats = compute(&sessions, self.today);
        cx.notify();
    }

    fn consistency(&self) -> u64 {
        let Some(&first) = self.stats.per_day.keys().next() else {
            return 0;
        };
        let days = (self.today - first + 1).clamp(1, 30);
        let active = self
            .stats
            .per_day
            .range(self.today - days + 1..=self.today)
            .filter(|(_, secs)| **secs >= STREAK_MIN_SECS)
            .count();
        active as u64 * 100 / days as u64
    }

    fn joined_label(&self) -> String {
        let first = self.stats.per_day.keys().next().copied();
        match first.and_then(date) {
            Some(d) => format!("Joined {}", d.format("%b %Y")),
            None => "New here".to_string(),
        }
    }

    fn last_7(&self) -> Vec<DayBar> {
        (self.today - 6..=self.today)
            .map(|day| {
                let secs = self.stats.per_day.get(&day).copied().unwrap_or(0);
                DayBar {
                    label: date(day)
                        .map(|d| d.format("%a").to_string())
                        .unwrap_or_default(),
                    minutes: secs as f64 / 60.0,
                }
            })
            .collect()
    }

    fn last_30(&self) -> Vec<TrendPoint> {
        (self.today - 29..=self.today)
            .map(|day| {
                let secs = self.stats.per_day.get(&day).copied().unwrap_or(0);
                TrendPoint {
                    x: date(day)
                        .map(|d| d.format("%d").to_string())
                        .unwrap_or_default(),
                    y: secs as f64 / 60.0,
                }
            })
            .collect()
    }

    fn weekday_totals(&self) -> Vec<WeekdayPoint> {
        let mut totals = [0u64; 7];
        for (&day, &secs) in &self.stats.per_day {
            totals[weekday(day)] += secs;
        }
        WEEKDAYS
            .into_iter()
            .zip(totals)
            .map(|(day, secs)| WeekdayPoint {
                day: day.to_string(),
                hours: secs as f64 / 3600.0,
            })
            .collect()
    }

    fn today_pie(&self, p: Palette, goal_secs: u64) -> Vec<PieSlice> {
        let done = self.stats.today.min(goal_secs);
        let mut slices = vec![PieSlice {
            value: done as f32,
            color: rgb(p.accent),
        }];
        let rest = goal_secs.saturating_sub(done);
        if rest > 0 {
            slices.push(PieSlice {
                value: rest as f32,
                color: rgba(0x80808040),
            });
        }
        slices
    }

    fn finishing_pie(&self, p: Palette) -> Vec<PieSlice> {
        let done = self.stats.completed;
        let quit = self.stats.sessions.saturating_sub(done);
        vec![
            PieSlice {
                value: done as f32,
                color: rgb(p.accent),
            },
            PieSlice {
                value: quit as f32,
                color: rgba(0x80808040),
            },
        ]
    }

    fn week(&self, p: Palette) -> impl IntoElement {
        let data = self.weekday_totals();
        let peak = data.iter().map(|d| d.hours).fold(0.0f64, f64::max);
        v_flex()
            .w_full()
            .gap_2()
            .child(
                div().h(px(220.)).w_full().child(
                    RadarChart::new(data)
                        .label(|d| d.day.clone())
                        .value(|d| d.hours)
                        .stroke(rgb(p.accent))
                        .fill(rgba((p.accent << 8) | 0x33)),
                ),
            )
            .child(
                Label::new(format!("Peak weekday: {:.1}h", peak))
                    .text_size(px(11.))
                    .text_color(rgb(p.muted_text)),
            )
    }

    fn comparison(&self) -> String {
        let s = &self.stats;
        let (now, before) = (s.last_7, s.previous_7);
        if now == before {
            return "Level with the 7 days before.".to_string();
        }
        let up = now > before;
        let secs = |day: i64| s.per_day.get(&day).copied().unwrap_or(0) as i64;
        let sign = if up { 1 } else { -1 };
        let day = (self.today - 6..=self.today)
            .max_by_key(|&d| sign * (secs(d) - secs(d - 7)))
            .unwrap_or(self.today);
        format!(
            "{}{} against the 7 days before, mostly {}.",
            if up { "+" } else { "-" },
            duration(now.abs_diff(before)),
            WEEKDAYS[weekday(day)],
        )
    }

    fn milestone(&self) -> String {
        const HOURS: [u64; 8] = [1, 10, 25, 50, 100, 250, 500, 1000];
        let total = self.stats.all_time;
        let next = HOURS
            .into_iter()
            .find(|h| h * 3600 > total)
            .unwrap_or((total / 3_600_000 + 1) * 1000);
        format!("{} to your {next}-hour mark", duration(next * 3600 - total))
    }

    fn golden_hours(&self, p: Palette) -> Div {
        let grid = &self.stats.grid;
        let peak = grid.iter().flatten().copied().max().unwrap_or(0);
        let mut rows = v_flex().gap_1();
        let mut best = None;
        for (day, hours) in grid.iter().enumerate() {
            let mut row = h_flex()
                .items_center()
                .gap_1()
                .child(Label::new(WEEKDAYS[day]).w(px(36.)).text_size(px(11.)));
            for (hour, &secs) in hours.iter().enumerate() {
                if secs > 0 && secs == peak {
                    best = Some((day, hour));
                }
                let color = if secs == 0 {
                    rgba(0x80808030)
                } else {
                    let alpha = 0x40 + (0xbf * secs / peak.max(1)) as u32;
                    rgba((p.accent << 8) | alpha)
                };
                row = row.child(div().size(px(13.)).rounded(px(3.)).bg(color));
            }
            rows = rows.child(row);
        }
        let caption = match best {
            Some((day, hour)) => {
                format!("Your best slot: {} at {hour:02}:00.", WEEKDAYS[day])
            }
            None => "Finish a session to see your best hours.".to_string(),
        };
        rows.child(
            Label::new("Left to right: midnight to 23:00")
                .text_size(px(11.))
                .text_color(rgb(p.muted_text)),
        )
        .child(
            Label::new(caption)
                .text_size(px(11.))
                .text_color(rgb(p.muted_text)),
        )
    }

    fn sky(&self, p: Palette) -> Div {
        let this_week = self.today - weekday(self.today) as i64;
        let mut sky = h_flex().flex_wrap().gap_3();
        for back in (0..8).rev() {
            let start = this_week - back * 7;
            let count: u32 = self
                .stats
                .completed_per_day
                .range(start..start + 7)
                .map(|(_, n)| *n)
                .sum();
            let mut field = div().relative().w(px(190.)).h(px(130.));
            let mut seed = (start as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            let mut previous: Option<(f32, f32)> = None;
            for i in 0..count.min(60) {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let x = 8. + 170. * (i as f32 + 0.5) / count.min(60) as f32;
                let y = 10. + (seed % 105) as f32;
                if let Some((px0, py0)) = previous {
                    for step in 1..8 {
                        let t = step as f32 / 8.;
                        field = field.child(
                            div()
                                .absolute()
                                .left(px(px0 + (x - px0) * t + 2.))
                                .top(px(py0 + (y - py0) * t + 2.))
                                .size(px(1.5))
                                .bg(rgba(0xffffff55)),
                        );
                    }
                }
                field = field.child(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .size(px(5.))
                        .rounded_full()
                        .bg(rgb(0xffffff)),
                );
                previous = Some((x, y));
            }
            let title = date(start)
                .map(|d| d.format("Week of %b %-d").to_string())
                .unwrap_or_default();
            sky = sky.child(
                v_flex()
                    .p_2()
                    .rounded_lg()
                    .bg(rgb(0x10142a))
                    .text_color(rgb(0xc8cbe0))
                    .child(field)
                    .child(Label::new(format!("{title} · {count} stars")).text_size(px(11.))),
            );
        }
        sky.child(
            Label::new("Each finished focus session adds a star.")
                .w_full()
                .text_color(rgb(p.muted_text)),
        )
    }
}

fn duration(secs: u64) -> String {
    match (secs / 3600, secs % 3600 / 60) {
        (0, m) => format!("{m}m"),
        (h, m) => format!("{h}h {m}m"),
    }
}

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

impl Render for StatsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (p, name, avatar) = {
            let model = self.settings.read(cx);
            let ui = &model.settings.ui;
            (model.palette(), ui.name.clone(), ui.avatar.clone())
        };
        let name = if name.is_empty() {
            "Your name".to_string()
        } else {
            name
        };

        let discord_name = self
            .friends_page
            .read(cx)
            .discord_name()
            .unwrap_or_else(|| "Guest".to_string());
        let friend_count = self.friends_page.read(cx).friend_count();

        let mut avatar_el = Avatar::new().with_size(px(96.)).rounded(px(24.));
        let avatar_file = avatar.clone().filter(|p| Path::new(p).exists());
        if let Some(path) = avatar_file {
            avatar_el = avatar_el.src(PathBuf::from(path));
        } else if !name.is_empty() {
            avatar_el = avatar_el.name(name.clone());
        }

        let handle_display = if discord_name == "Guest" {
            "Guest".to_string()
        } else {
            format!("@{discord_name}")
        };

        let profile = h_flex()
            .w_full()
            .items_center()
            .gap_6()
            .child(avatar_el)
            .child(
                v_flex()
                    .gap_1()
                    .min_w_0()
                    .child(
                        Label::new(name.clone())
                            .text_size(px(28.))
                            .font_weight(FontWeight::BOLD),
                    )
                    .child(
                        Label::new(handle_display)
                            .text_size(px(13.))
                            .text_color(rgb(p.muted_text)),
                    )
                    .child(
                        Label::new("Quietly getting things done.")
                            .text_size(px(13.))
                            .text_color(rgb(p.muted_text)),
                    )
                    .child(
                        h_flex()
                            .gap_4()
                            .mt_2()
                            .child(stat_chip("users", format!("{friend_count} friends"), p))
                            .child(stat_chip(
                                "timer",
                                format!("{} day streak", self.stats.current_streak),
                                p,
                            ))
                            .child(stat_chip("info", self.joined_label(), p)),
                    ),
            );

        let goal = u64::from(self.settings.read(cx).settings.timer.daily_goal_minutes) * 60;

        let selected_index = match self.tab {
            Tab::Overview => 0,
            Tab::Patterns => 1,
            Tab::Sky => 2,
        };
        let entity = cx.entity().downgrade();
        let tabs = TabBar::new("stats-tabs")
            .underline()
            .selected_index(selected_index)
            .on_click(move |index, _, cx| {
                let tab = match *index {
                    0 => Tab::Overview,
                    1 => Tab::Patterns,
                    _ => Tab::Sky,
                };
                let _ = entity.update(cx, |this, cx| {
                    this.tab = tab;
                    cx.notify();
                });
            })
            .child(KitTab::new().label("Overview"))
            .child(KitTab::new().label("Patterns"))
            .child(KitTab::new().label("Sky"));

        let s = &self.stats;
        let card = |label: &'static str, value: String| {
            v_flex()
                .flex_1()
                .min_w(px(140.))
                .p_4()
                .rounded_xl()
                .bg(rgba(0x80808018))
                .child(
                    Label::new(value)
                        .text_size(px(26.))
                        .font_weight(FontWeight::BOLD),
                )
                .child(Label::new(label).text_color(rgb(p.muted_text)))
        };

        let content = v_flex().w_full().flex_none().gap_5();
        let content = match self.tab {
            Tab::Overview => {
                let today_pie = self.today_pie(p, goal);
                let last_7 = self.last_7();
                let last_30 = self.last_30();
                content
                    .child(section(
                        "Today",
                        h_flex()
                            .items_center()
                            .gap_6()
                            .flex_wrap()
                            .child(
                                div().size(px(180.)).child(
                                    PieChart::new(today_pie)
                                        .value(|d| d.value)
                                        .outer_radius(78.)
                                        .inner_radius(52.)
                                        .color(|d| d.color),
                                ),
                            )
                            .child(
                                v_flex()
                                    .gap_2()
                                    .min_w_0()
                                    .child(
                                        Label::new(format!(
                                            "{} of {}",
                                            duration(s.today),
                                            duration(goal)
                                        ))
                                        .text_size(px(18.))
                                        .font_weight(FontWeight::BOLD),
                                    )
                                    .child(Label::new(self.comparison()))
                                    .child(Label::new(self.milestone())),
                            ),
                    ))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_3()
                            .child(card("Current streak", format!("{} days", s.current_streak)))
                            .child(card("Best streak", format!("{} days", s.longest_streak)))
                            .child(card("Consistency", format!("{}%", self.consistency())))
                            .child(card("Sessions completed", s.completed.to_string()))
                            .child(card(
                                "Focus hours",
                                format!("{:.1}", s.all_time as f32 / 3600.),
                            )),
                    )
                    .child(section(
                        "Last 7 days",
                        v_flex()
                            .w_full()
                            .gap_2()
                            .child(
                                div().h(px(180.)).w_full().child(
                                    BarChart::new(last_7)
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
                    .child(section(
                        "Last 30 days",
                        v_flex()
                            .w_full()
                            .gap_2()
                            .child(
                                div().h(px(180.)).w_full().child(
                                    LineChart::new(last_30)
                                        .x(|d| d.x.clone())
                                        .y(|d| d.y)
                                        .dot()
                                        .tick_margin(5),
                                ),
                            )
                            .child(
                                Label::new("Daily focus minutes")
                                    .text_size(px(11.))
                                    .text_color(rgb(p.muted_text)),
                            ),
                    ))
            }
            Tab::Patterns => {
                let finish = match s.sessions {
                    0 => "-".to_string(),
                    n => format!("{}%", s.completed * 100 / n),
                };
                let quit = s
                    .quit_hour
                    .map_or("-".to_string(), |h| format!("{h:02}:00"));
                content
                    .child(section("Your week", self.week(p)))
                    .child(section("Golden hours", self.golden_hours(p)))
                    .child(section(
                        "Finishing",
                        h_flex()
                            .items_center()
                            .gap_6()
                            .flex_wrap()
                            .child(
                                div().size(px(190.)).child(
                                    PieChart::new(self.finishing_pie(p))
                                        .value(|d| d.value)
                                        .outer_radius(78.)
                                        .inner_radius(50.)
                                        .color(|d| d.color),
                                ),
                            )
                            .child(
                                v_flex()
                                    .gap_2()
                                    .child(
                                        Label::new(format!(
                                            "{} completed · {} stopped",
                                            s.completed,
                                            s.sessions.saturating_sub(s.completed)
                                        ))
                                        .text_size(px(14.))
                                        .font_weight(FontWeight::BOLD),
                                    )
                                    .child(
                                        Label::new(format!("Most often stopped: {quit}"))
                                            .text_color(rgb(p.muted_text)),
                                    ),
                            ),
                    ))
                    .child(section(
                        "Personal records",
                        h_flex()
                            .flex_wrap()
                            .gap_3()
                            .child(card("Best day", duration(s.best_day)))
                            .child(card("Best week", duration(s.best_week)))
                            .child(card("Longest session", duration(s.longest_session)))
                            .child(card("Average session", duration(s.average))),
                    ))
                    .child(section(
                        "Sessions finished",
                        h_flex()
                            .flex_wrap()
                            .gap_3()
                            .child(card("Sessions finished", finish))
                            .child(card("Most often stopped", quit)),
                    ))
            }
            Tab::Sky => content.child(section("Your night sky", self.sky(p))),
        };

        v_flex()
            .id("profile-scroll")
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
            .child(profile)
            .child(tabs.flex_none())
            .child(content)
    }
}
