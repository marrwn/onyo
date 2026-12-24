//! Statistics over saved focus sessions. Pure functions, no database.

use std::collections::BTreeMap;

/// A day counts toward a streak with at least this much focus.
pub const STREAK_MIN_SECS: u64 = 10 * 60;

#[derive(Debug, Clone, Copy)]
pub struct Session {
    /// Local calendar day, as days since 1970-01-01.
    pub day: i64,
    /// Local hour the session started, 0 to 23.
    pub hour: u8,
    pub focused_secs: u64,
    pub completed: bool,
}

#[derive(Debug, Default)]
pub struct Stats {
    pub today: u64,
    pub last_7: u64,
    pub last_30: u64,
    pub all_time: u64,
    pub completed: usize,
    pub average: u64,
    pub current_streak: u32,
    pub longest_streak: u32,
    pub per_day: BTreeMap<i64, u64>,
    pub per_hour: [u64; 24],
}

pub fn compute(sessions: &[Session], today: i64) -> Stats {
    let mut s = Stats::default();
    for x in sessions {
        *s.per_day.entry(x.day).or_default() += x.focused_secs;
        s.per_hour[usize::from(x.hour.min(23))] += x.focused_secs;
        s.all_time += x.focused_secs;
        s.completed += usize::from(x.completed);
    }
    s.average = s.all_time / sessions.len().max(1) as u64;
    let since = |days: i64| -> u64 {
        s.per_day
            .range(today - days + 1..=today)
            .map(|(_, v)| v)
            .sum()
    };
    let (day, week, month) = (since(1), since(7), since(30));
    (s.today, s.last_7, s.last_30) = (day, week, month);

    let (mut run, mut previous) = (0, None);
    for (&d, &secs) in &s.per_day {
        if secs >= STREAK_MIN_SECS {
            run = if previous == Some(d - 1) { run + 1 } else { 1 };
            previous = Some(d);
            s.longest_streak = s.longest_streak.max(run);
        }
    }
    // Today not reaching the minimum yet doesn't break the streak.
    if previous.is_some_and(|d| d >= today - 1) {
        s.current_streak = run;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(day: i64, minutes: u64) -> Session {
        Session {
            day,
            hour: 9,
            focused_secs: minutes * 60,
            completed: true,
        }
    }

    #[test]
    fn streaks_and_totals() {
        let data = [
            on(1, 25),
            on(2, 25),
            on(3, 25),
            on(6, 25),
            on(7, 25),
            on(8, 5),
        ];
        let s = compute(&data, 8);
        assert_eq!(s.longest_streak, 3);
        assert_eq!(s.current_streak, 2);
        assert_eq!(s.today, 300);
        assert_eq!(compute(&data, 10).current_streak, 0);
    }
}
