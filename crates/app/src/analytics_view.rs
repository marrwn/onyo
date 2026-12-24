//! The Analytics page: how much you studied, when, and how it went.

use gpui_kit::*;
use studyroom_core::{
    clock_label, human_duration, long_day_label, short_day_label, Palette,
};

use crate::model::SettingsModel;
use crate::sessions_model::{local_offset_secs, SessionsModel};

const BAR_AREA: f32 = 130.0;

pub struct AnalyticsView {
    settings: Entity<SettingsModel>,
    sessions: Entity<SessionsModel>,
    confirm_clear: bool,
}

impl AnalyticsView {
    pub fn new(
        settings: Entity<SettingsModel>,
        sessions: Entity<SessionsModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&sessions, |_, _, cx| cx.notify()).detach();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        Self {
            settings,
            sessions,
            confirm_clear: false,
        }
    }
}

impl Render for AnalyticsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.settings.read(cx).palette();
        let (summary, recent, error) = {
            let model = self.sessions.read(cx);
            (
                model.summary.clone(),
                model.recent.clone(),
                model.error.clone(),
            )
        };
        let offset = local_offset_secs();

        let cards = div()
            .flex()
            .flex_wrap()
            .gap_3()
            .child(stat_card(
                "Today",
                human_duration(summary.today_secs),
                &format!("{} sessions", summary.today_sessions),
                p,
            ))
            .child(stat_card(
                "Last 7 days",
                human_duration(summary.week_secs),
                &format!("{} sessions", summary.week_sessions),
                p,
            ))
            .child(stat_card(
                "Streak",
                format!("{} days", summary.streak_days),
                "in a row",
                p,
            ))
            .child(stat_card(
                "All time",
                human_duration(summary.total_secs),
                &format!("{} sessions", summary.total_sessions),
                p,
            ))
            .child(stat_card(
                "Best day",
                human_duration(summary.best_day_secs),
                "most focus in one day",
                p,
            ));

        // Bars, one per day, scaled to the best day in the window.
        let peak = summary
            .days
            .iter()
            .map(|day| day.focus_secs)
            .max()
            .unwrap_or(0)
            .max(1);
        let mut bars = div().flex().items_end().gap_3();
        for day in &summary.days {
            let ratio = day.focus_secs as f32 / peak as f32;
            let height = if day.focus_secs > 0 {
                (10.0 + ratio * (BAR_AREA - 10.0)).max(10.0)
            } else {
                4.0
            };
            bars =
                bars.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .w(px(52.))
                        .child(div().h(px(BAR_AREA)).flex().items_end().w_full().child(
                            div().w_full().h(px(height)).rounded_md().bg(rgb(
                                if day.focus_secs > 0 {
                                    p.accent
                                } else {
                                    p.panel_border
                                },
                            )),
                        ))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(p.muted_text))
                                .child(short_day_label(day.day_start, offset)),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(p.muted_text))
                                .child(human_duration(day.focus_secs)),
                        ),
                );
        }

        let mut rows = div().flex().flex_col().gap_2();
        if recent.is_empty() {
            rows = rows.child(
                div()
                    .text_color(rgb(p.muted_text))
                    .child("Nothing logged yet. Finish a focus phase and it shows up here."),
            );
        }
        for session in &recent {
            let when = format!(
                "{} · {}",
                long_day_label(session.ended_at, offset),
                clock_label(session.ended_at, offset)
            );
            let what = format!(
                "{} · {}",
                session.phase.title(),
                human_duration(session.focused_secs)
            );
            let mark = if session.completed {
                "finished"
            } else {
                "stopped early"
            };
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .py_1()
                    .child(div().w(px(140.)).child(when))
                    .child(div().flex_1().child(what))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(p.muted_text))
                            .child(mark),
                    ),
            );
        }

        let clear_label = if self.confirm_clear {
            "Click again to delete all history"
        } else {
            "Reset history"
        };

        let mut page = div()
            .id("analytics-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .m_2()
            .p_8()
            .gap_4()
            .rounded_xl()
            .border_4()
            .border_color(rgb(p.panel_border))
            .bg(rgb(p.surface))
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child("Analytics"),
            )
            .child(cards)
            .child(heading("Focus over the last 7 days", p))
            .child(bars)
            .child(heading("Recent sessions", p))
            .child(rows);

        if let Some(error) = error {
            page = page.child(div().text_color(rgb(p.muted_text)).child(error));
        }

        page.child(
            div().flex().child(
                div()
                    .id("clear-history")
                    .px_3()
                    .py_1()
                    .rounded_lg()
                    .bg(rgba(0x00000040))
                    .text_color(rgb(p.text))
                    .cursor_pointer()
                    .hover(|style| style.opacity(0.85))
                    .child(clear_label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.confirm_clear {
                            this.sessions.update(cx, |model, cx| model.clear(cx));
                        }
                        this.confirm_clear = !this.confirm_clear;
                        cx.notify();
                    })),
            ),
        )
    }
}

fn heading(text: &'static str, p: Palette) -> Div {
    div().mt_2().text_color(rgb(p.muted_text)).child(text)
}

fn stat_card(label: &'static str, value: String, hint: &str, p: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w(px(150.))
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(rgb(p.panel_border))
        .bg(rgba(0x00000022))
        .child(
            div()
                .text_size(px(12.))
                .text_color(rgb(p.muted_text))
                .child(label),
        )
        .child(
            div()
                .text_size(px(22.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(p.text))
                .child(value),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(rgb(p.muted_text))
                .child(hint.to_string()),
        )
}
