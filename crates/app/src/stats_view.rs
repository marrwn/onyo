//! The Profile page: who you are and how consistently you focus.

use std::path::PathBuf;

use chrono::{Datelike, Local, NaiveDate};
use gpui_kit::*;
use studyroom_core::stats::{compute, Stats, STREAK_MIN_SECS};
use studyroom_core::Palette;

use crate::history::{day_number, History};
use crate::model::SettingsModel;

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

pub struct StatsPage {
    settings: Entity<SettingsModel>,
    stats: Stats,
    today: i64,
}

/// 0 = Sunday. Day 0 (1970-01-01) was a Thursday.
fn weekday(day: i64) -> usize {
    (day + 4).rem_euclid(7) as usize
}

fn date(day: i64) -> Option<NaiveDate> {
    NaiveDate::from_num_days_from_ce_opt(i32::try_from(day + 719_163).ok()?)
}

impl StatsPage {
    pub fn new(settings: Entity<SettingsModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        Self {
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
            .child(section("Your year", self.year(p)))
            .child(section("Your week", self.week(p)))
    }
}
