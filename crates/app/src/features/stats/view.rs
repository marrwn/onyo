//! The Profile page: who you are and how consistently you focus.

use std::path::PathBuf;

use chrono::{Datelike, Local, NaiveDate};
use gpui_kit::*;
use studyroom_core::stats::{compute, weekday, Stats, STREAK_MIN_SECS};
use studyroom_core::Palette;

use crate::services::history::{day_number, History};
use crate::shared::settings::SettingsModel;

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Overview,
    Patterns,
    Sky,
}

pub struct StatsPage {
    tab: Tab,
    settings: Entity<SettingsModel>,
    stats: Stats,
    today: i64,
}

fn date(day: i64) -> Option<NaiveDate> {
    NaiveDate::from_num_days_from_ce_opt(i32::try_from(day + 719_163).ok()?)
}

impl StatsPage {
    pub fn new(settings: Entity<SettingsModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        Self {
            tab: Tab::Overview,
            settings,
            stats: Stats::default(),
            today: 0,
        }
    }

    /// Re-read the database. Called when the page is opened.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.today = day_number(Local::now());
        let sessions = History::open()
            .and_then(|h| h.all().ok())
            .unwrap_or_default();
        self.stats = compute(&sessions, self.today);
        cx.notify();
    }

    /// Share of days (last 30, or since your first session) with real focus.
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

    /// GitHub-style: 53 weeks, Sunday at the top, month names above.
    fn year(&self, p: Palette) -> impl IntoElement {
        let start = self.today - weekday(self.today) as i64 - 52 * 7;
        let mut months = div().flex().gap(px(3.)).h(px(18.));
        let mut grid = div().flex().gap(px(3.));
        let mut last_month = 0;
        for week in 0..53 {
            let first = start + week * 7;
            let mut label = div().w(px(12.)).text_size(px(11.)).whitespace_nowrap();
            if let Some(d) = date(first) {
                if d.month() != last_month {
                    // Skip a partial first column so two names don't collide.
                    if week > 0 || d.day() <= 14 {
                        label = label.child(d.format("%b").to_string());
                    }
                    last_month = d.month();
                }
            }
            months = months.child(label);

            let mut column = div().flex().flex_col().gap(px(3.));
            for day in first..first + 7 {
                if day > self.today {
                    break;
                }
                let secs = self.stats.per_day.get(&day).copied().unwrap_or(0);
                let color = match secs {
                    0 => rgba(0x80808030),
                    1..=1799 => rgba((p.accent << 8) | 0x55),
                    1800..=5399 => rgba((p.accent << 8) | 0x99),
                    _ => rgba((p.accent << 8) | 0xff),
                };
                column = column.child(div().size(px(12.)).rounded(px(3.)).bg(color));
            }
            grid = grid.child(column);
        }
        div()
            .id("year-scroll")
            .overflow_x_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .child(months)
            .child(grid)
    }

    /// Total focus per weekday; the strongest day is highlighted.
    fn week(&self, p: Palette) -> Div {
        let mut totals = [0u64; 7];
        for (&day, &secs) in &self.stats.per_day {
            totals[weekday(day)] += secs;
        }
        let peak = totals.iter().copied().max().unwrap_or(0);
        let mut bars = div().flex().items_end().gap_4();
        for (name, secs) in WEEKDAYS.into_iter().zip(totals) {
            let height = 4. + 110. * secs as f32 / peak.max(1) as f32;
            let best = secs > 0 && secs == peak;
            bars = bars.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(11.))
                            .child(format!("{:.1}h", secs as f32 / 3600.)),
                    )
                    .child(div().w(px(34.)).h(px(height)).rounded_md().bg(if best {
                        rgb(p.accent)
                    } else {
                        rgba((p.accent << 8) | 0x55)
                    }))
                    .child(
                        div()
                            .text_color(rgb(if best { p.text } else { p.muted_text }))
                            .child(name),
                    ),
            );
        }
        bars
    }

    /// A ring of dots that fills toward the daily goal.
    fn ring(&self, p: Palette, goal_secs: u64) -> Div {
        let done = self.stats.today;
        let share = (done as f32 / goal_secs.max(1) as f32).min(1.);
        let lit = (share * 60.) as usize;
        let mut ring = div().relative().flex_none().size(px(150.));
        for i in 0..60 {
            let angle = i as f32 / 60. * std::f32::consts::TAU;
            ring = ring.child(
                div()
                    .absolute()
                    .left(px(71. + 68. * angle.sin()))
                    .top(px(71. - 68. * angle.cos()))
                    .size(px(7.))
                    .rounded_full()
                    .bg(if i < lit {
                        rgb(p.accent)
                    } else {
                        rgba(0x80808040)
                    }),
            );
        }
        ring.child(
            div()
                .absolute()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(px(26.))
                        .font_weight(FontWeight::BOLD)
                        .child(duration(done)),
                )
                .child(
                    div()
                        .text_color(rgb(p.muted_text))
                        .child(format!("of {}", duration(goal_secs))),
                ),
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
        // The weekday that moved the most in the same direction.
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

    /// Weekday by hour: darker means more focus.
    fn golden_hours(&self, p: Palette) -> Div {
        let grid = &self.stats.grid;
        let peak = grid.iter().flatten().copied().max().unwrap_or(0);
        let mut rows = div().flex().flex_col().gap(px(3.));
        let mut best = None;
        for (day, hours) in grid.iter().enumerate() {
            let mut row = div()
                .flex()
                .items_center()
                .gap(px(3.))
                .child(div().w(px(36.)).text_size(px(11.)).child(WEEKDAYS[day]));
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
            div()
                .text_size(px(11.))
                .text_color(rgb(p.muted_text))
                .child("Left to right: midnight to 23:00"),
        )
        .child(caption)
    }

    /// One star per finished session, one constellation per week.
    fn sky(&self, p: Palette) -> Div {
        let this_week = self.today - weekday(self.today) as i64;
        let mut sky = div().flex().flex_wrap().gap_3();
        for back in (0..8).rev() {
            let start = this_week - back * 7;
            let count: u32 = self
                .stats
                .completed_per_day
                .range(start..start + 7)
                .map(|(_, n)| *n)
                .sum();
            let mut field = div().relative().w(px(190.)).h(px(130.));
            // The same week always gets the same shape.
            let mut seed = (start as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            let mut previous: Option<(f32, f32)> = None;
            for i in 0..count.min(60) {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                // Stars drift left to right so the lines stay readable.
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
                div()
                    .flex()
                    .flex_col()
                    .p_2()
                    .rounded_lg()
                    // Always a night color, so the stars show in light themes.
                    .bg(rgb(0x10142a))
                    .text_color(rgb(0xc8cbe0))
                    .text_size(px(11.))
                    .child(field)
                    .child(format!("{title} · {count} stars")),
            );
        }
        sky.child(
            div()
                .w_full()
                .text_color(rgb(p.muted_text))
                .child("Each finished focus session adds a star."),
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
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_3()
        .p_5()
        .rounded_xl()
        .border_1()
        .border_color(rgba(0x80808033))
        .bg(rgba(0x80808014))
        .child(div().font_weight(FontWeight::BOLD).child(title))
        .child(body)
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
        let picture = match avatar {
            Some(path) => img(PathBuf::from(path))
                .size(px(84.))
                .rounded_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(84.))
                .rounded_full()
                .bg(rgb(p.accent))
                .text_color(rgb(p.on_accent()))
                .text_size(px(34.))
                .child(name.chars().take(1).collect::<String>().to_uppercase())
                .into_any_element(),
        };

        let goal = u64::from(self.settings.read(cx).settings.timer.daily_goal_minutes) * 60;
        let mut tabs = div().flex().gap_2();
        for (i, (label, tab)) in [
            ("Overview", Tab::Overview),
            ("Patterns", Tab::Patterns),
            ("Sky", Tab::Sky),
        ]
        .into_iter()
        .enumerate()
        {
            tabs = tabs.child(
                div()
                    .id(("stats-tab", i))
                    .px_4()
                    .py_1()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(rgba(if self.tab == tab {
                        0x80808044
                    } else {
                        0x00000000
                    }))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tab = tab;
                        cx.notify();
                    })),
            );
        }

        let s = &self.stats;
        let card = |label: &'static str, value: String| {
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
                        .text_size(px(26.))
                        .font_weight(FontWeight::BOLD)
                        .child(value),
                )
                .child(div().text_color(rgb(p.muted_text)).child(label))
        };

        let content = div().flex().flex_col().flex_none().gap_5();
        let content = match self.tab {
            Tab::Overview => content
                .child(section(
                    "Today",
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_6()
                        .child(self.ring(p, goal))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(self.comparison())
                                .child(self.milestone()),
                        ),
                ))
                .child(
                    div()
                        .flex()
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
                .child(section("Your year", self.year(p))),
            Tab::Patterns => {
                let finish = match s.sessions {
                    0 => "-".to_string(),
                    n => format!("{}%", s.completed * 100 / n),
                };
                let quit = s
                    .quit_hour
                    .map_or("-".to_string(), |h| format!("{h:02}:00"));
                content
                    .child(section("Golden hours", self.golden_hours(p)))
                    .child(section(
                        "Personal records",
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_3()
                            .child(card("Best day", duration(s.best_day)))
                            .child(card("Best week", duration(s.best_week)))
                            .child(card("Longest session", duration(s.longest_session)))
                            .child(card("Average session", duration(s.average))),
                    ))
                    .child(section(
                        "Finishing",
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_3()
                            .child(card("Sessions finished", finish))
                            .child(card("Most often stopped", quit)),
                    ))
                    .child(section("Your week", self.week(p)))
            }
            Tab::Sky => content.child(section("Your night sky", self.sky(p))),
        };

        div()
            .id("profile-scroll")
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
                div().flex().items_center().gap_4().child(picture).child(
                    div()
                        .text_size(px(30.))
                        .font_weight(FontWeight::BOLD)
                        .child(name),
                ),
            )
            .child(tabs.flex_none())
            .child(content)
    }
}
