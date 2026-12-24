//! Pure aggregation over the logged sessions.
//!
//! No clock, no file IO: you pass in the sessions and "now", so every number
//! on the analytics screen is testable. Day boundaries come from a UTC offset
//! in seconds, which the app reads from the OS.

use crate::sessions::Session;

pub const DAY: i64 = 86_400;

/// One calendar day of study.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DayTotal {
    /// Unix seconds of local midnight that starts this day.
    pub day_start: i64,
    pub focus_secs: i64,
    pub sessions: u32,
    pub completed: u32,
}

/// Everything the analytics screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Summary {
    /// Oldest first; the last entry is today.
    pub days: Vec<DayTotal>,
    pub today: DayTotal,
    pub today_secs: i64,
    pub today_sessions: u32,
    pub week_secs: i64,
    pub week_sessions: u32,
    pub total_secs: i64,
    pub total_sessions: u32,
    /// Consecutive days with study, counting back from today (or from
    /// yesterday when today has none yet).
    pub streak_days: u32,
    pub best_day_secs: i64,
}

/// Local midnight that starts the day containing `ts`.
pub fn day_start(ts: i64, tz_offset_secs: i32) -> i64 {
    let offset = i64::from(tz_offset_secs);
    let shifted = ts.saturating_add(offset);
    shifted.div_euclid(DAY) * DAY - offset
}

/// Whole days since 1970-01-01 for the local date containing `ts`.
pub fn local_days(ts: i64, tz_offset_secs: i32) -> i64 {
    (ts.saturating_add(i64::from(tz_offset_secs))).div_euclid(DAY)
}

/// (year, month, day) from days since the epoch. Howard Hinnant's algorithm.
pub fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if m <= 2 { y + 1 } else { y };
    (year as i32, m, d)
}

/// Inverse of [`civil_from_days`]: days since the epoch for a civil date.
pub fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64; // [0, 399]
    let mp = if month > 2 { month - 3 } else { month + 9 } as u64; // [0, 11]
    let doy = (153 * mp + 2) / 5 + u64::from(day) - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe as i64 - 719_468
}

/// 0 = Monday .. 6 = Sunday. 1970-01-01 was a Thursday.
pub fn weekday_from_days(days: i64) -> u32 {
    (days + 3).rem_euclid(7) as u32
}

pub const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// "Mon 22" for a bar label.
pub fn short_day_label(day_start_ts: i64, tz_offset_secs: i32) -> String {
    let days = local_days(day_start_ts, tz_offset_secs);
    let (_, _, day) = civil_from_days(days);
    let weekday = weekday_from_days(days);
    format!("{} {day}", WEEKDAYS[weekday as usize])
}

/// "Mon, 22 Dec" for a session row.
pub fn long_day_label(ts: i64, tz_offset_secs: i32) -> String {
    let days = local_days(ts, tz_offset_secs);
    let (_, month, day) = civil_from_days(days);
    let weekday = weekday_from_days(days);
    format!(
        "{}, {day} {}",
        WEEKDAYS[weekday as usize],
        MONTHS[(month - 1) as usize]
    )
}

/// "14:05" in local time.
pub fn clock_label(ts: i64, tz_offset_secs: i32) -> String {
    let secs = (ts + i64::from(tz_offset_secs)).rem_euclid(DAY);
    format!("{:02}:{:02}", secs / 3600, (secs % 3600) / 60)
}

/// "1h 25m" / "45m" / "0m".
pub fn human_duration(secs: i64) -> String {
    let secs = secs.max(0);
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else {
        format!("{minutes}m")
    }
}

/// Build the summary for `now`, with `days` day-buckets ending today.
pub fn summarize(sessions: &[Session], now: i64, tz_offset_secs: i32, days: usize) -> Summary {
    let days = days.max(1);
    let today_start = day_start(now, tz_offset_secs);
    let first_start = today_start - (days as i64 - 1) * DAY;

    let mut buckets: Vec<DayTotal> = (0..days)
        .map(|i| DayTotal {
            day_start: first_start + i as i64 * DAY,
            ..DayTotal::default()
        })
        .collect();

    let mut total_secs = 0;
    let mut total_sessions = 0;
    let mut best_day_secs = 0;
    let mut all_days: std::collections::BTreeMap<i64, i64> = std::collections::BTreeMap::new();

    for session in sessions {
        if session.phase != crate::timer::Phase::Focus {
            continue;
        }
        total_secs += session.focused_secs;
        total_sessions += 1;
        let start = day_start(session.ended_at, tz_offset_secs);
        *all_days.entry(start).or_insert(0) += session.focused_secs;
        if start >= first_start && start <= today_start {
            let index = ((start - first_start) / DAY) as usize;
            let bucket = &mut buckets[index];
            bucket.focus_secs += session.focused_secs;
            bucket.sessions += 1;
            if session.completed {
                bucket.completed += 1;
            }
        }
    }

    for day_total in &buckets {
        best_day_secs = best_day_secs.max(day_total.focus_secs);
    }
    for secs in all_days.values() {
        best_day_secs = best_day_secs.max(*secs);
    }

    let week_secs = buckets.iter().map(|d| d.focus_secs).sum();
    let week_sessions = buckets.iter().map(|d| d.sessions).sum();
    let today = *buckets.last().expect("at least one bucket");

    // Streak: walk back from today, allowing today to still be empty.
    let mut streak_days = 0;
    let mut cursor = today_start;
    if all_days.get(&cursor).copied().unwrap_or(0) == 0 {
        cursor -= DAY;
    }
    while all_days.get(&cursor).copied().unwrap_or(0) > 0 {
        streak_days += 1;
        cursor -= DAY;
    }

    Summary {
        days: buckets,
        today,
        today_secs: today.focus_secs,
        today_sessions: today.sessions,
        week_secs,
        week_sessions,
        total_secs,
        total_sessions,
        streak_days,
        best_day_secs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timer::Phase;
    use std::time::Duration;

    const CAIRO: i32 = 2 * 3600;

    fn session(ended_at: i64, focused_secs: i64, phase: Phase, completed: bool) -> Session {
        Session {
            id: ended_at,
            phase,
            started_at: ended_at - focused_secs,
            ended_at,
            planned_secs: focused_secs,
            focused_secs,
            completed,
        }
    }

    fn focus(ended_at: i64, focused_secs: i64) -> Session {
        session(ended_at, focused_secs, Phase::Focus, true)
    }

    /// 2026-12-24 12:00 local time in Cairo (UTC+2).
    fn noon_dec_24() -> i64 {
        days_from_civil(2026, 12, 24) * DAY + 12 * 3600 - i64::from(CAIRO)
    }

    #[test]
    fn day_start_uses_the_local_offset() {
        let midnight = noon_dec_24() - 12 * 3600; // local midnight on Dec 24
        let just_before = midnight - 1800; // 23:30 on Dec 23 in Cairo
        assert_eq!(day_start(just_before, CAIRO), midnight - DAY);
        assert_eq!(day_start(midnight, CAIRO), midnight);
        assert_eq!(day_start(midnight + DAY - 1, CAIRO), midnight);
        // The same instant read as UTC lands on the previous day.
        assert_eq!(day_start(just_before, 0), midnight - 22 * 3600);
    }

    #[test]
    fn civil_dates_round_trip() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        for (y, m, d) in [
            (1970, 1, 1),
            (2000, 2, 29),
            (2026, 12, 24),
            (2027, 1, 1),
            (1999, 12, 31),
        ] {
            let days = days_from_civil(y, m, d);
            assert_eq!(civil_from_days(days), (y, m, d), "{y}-{m}-{d}");
        }
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        let days = local_days(noon_dec_24(), CAIRO);
        assert_eq!(civil_from_days(days), (2026, 12, 24));
        assert_eq!(weekday_from_days(days), 3); // Thursday
        assert_eq!(weekday_from_days(0), 3); // 1970-01-01 was a Thursday
    }

    #[test]
    fn labels_read_naturally() {
        assert_eq!(
            short_day_label(day_start(noon_dec_24(), CAIRO), CAIRO),
            "Thu 24"
        );
        assert_eq!(long_day_label(noon_dec_24(), CAIRO), "Thu, 24 Dec");
        assert_eq!(clock_label(noon_dec_24(), CAIRO), "12:00");
        assert_eq!(human_duration(0), "0m");
        assert_eq!(human_duration(59), "0m");
        assert_eq!(human_duration(1500), "25m");
        assert_eq!(human_duration(5400), "1h 30m");
    }

    #[test]
    fn only_focus_phases_count_as_study() {
        let sessions = vec![
            focus(noon_dec_24(), 1500),
            session(noon_dec_24() + 60, 300, Phase::ShortBreak, true),
        ];
        let summary = summarize(&sessions, noon_dec_24() + 120, CAIRO, 7);
        assert_eq!(summary.today_secs, 1500);
        assert_eq!(summary.today_sessions, 1);
        assert_eq!(summary.total_secs, 1500);
        assert_eq!(summary.total_sessions, 1);
    }

    #[test]
    fn a_seven_day_window_ends_today() {
        let sessions = vec![
            focus(noon_dec_24() - 6 * DAY, 600),
            focus(noon_dec_24(), 1500),
            focus(noon_dec_24() - 7 * DAY, 900), // outside the window
        ];
        let summary = summarize(&sessions, noon_dec_24(), CAIRO, 7);
        assert_eq!(summary.days.len(), 7);
        assert_eq!(summary.days[0].focus_secs, 600);
        assert_eq!(summary.days[6].focus_secs, 1500);
        assert_eq!(summary.week_secs, 2100);
        assert_eq!(summary.total_secs, 3000); // totals ignore the window
        assert_eq!(summary.best_day_secs, 1500);
    }

    #[test]
    fn streak_counts_back_from_today() {
        let sessions = vec![
            focus(noon_dec_24(), 1500),
            focus(noon_dec_24() - DAY, 1500),
            focus(noon_dec_24() - 2 * DAY, 1500),
            focus(noon_dec_24() - 4 * DAY, 1500), // gap on day -3
        ];
        let summary = summarize(&sessions, noon_dec_24(), CAIRO, 7);
        assert_eq!(summary.streak_days, 3);
    }

    #[test]
    fn a_streak_survives_until_today_is_started() {
        let sessions = vec![
            focus(noon_dec_24() - DAY, 1500),
            focus(noon_dec_24() - 2 * DAY, 1500),
        ];
        let summary = summarize(&sessions, noon_dec_24(), CAIRO, 7);
        assert_eq!(summary.today_secs, 0);
        assert_eq!(summary.streak_days, 2);
    }

    #[test]
    fn nothing_logged_is_all_zero() {
        let summary = summarize(&[], noon_dec_24(), CAIRO, 7);
        assert_eq!(summary.today_secs, 0);
        assert_eq!(summary.week_secs, 0);
        assert_eq!(summary.streak_days, 0);
        assert_eq!(summary.days.len(), 7);
        assert_eq!(summary.best_day_secs, 0);
    }

    #[test]
    fn a_session_just_after_midnight_lands_on_the_new_day() {
        let midnight = day_start(noon_dec_24(), CAIRO);
        let sessions = vec![
            focus(midnight - 60, 1500), // 23:59 on the 23rd
            focus(midnight + 60, 1500), // 00:01 on the 24th
        ];
        let summary = summarize(&sessions, noon_dec_24(), CAIRO, 7);
        assert_eq!(summary.today_secs, 1500);
        assert_eq!(summary.days[5].focus_secs, 1500);
    }

    #[test]
    fn durations_used_by_the_app_do_not_panic() {
        let s = Session {
            id: 0,
            phase: Phase::Focus,
            started_at: 0,
            ended_at: 0,
            planned_secs: Duration::from_secs(1).as_secs() as i64,
            focused_secs: 0,
            completed: false,
        };
        assert_eq!(s.focused_secs, 0);
    }
}
