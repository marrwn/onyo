//! Pomodoro-style timer state machine.
//!
//! The timer never "ticks". It stores an anchor (the remaining time at the
//! moment it was started or paused) and computes `remaining(now)` from a clock
//! reading you pass in. That is exactly the shape a synced room needs later:
//! the server will send `started_at` + `remaining`, and clients derive the
//! rest locally.
//!
//! `now` is any monotonic reading expressed as a `Duration` since an arbitrary
//! epoch (the app uses `Instant::elapsed()`; room mode will use server time).

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Focus,
    ShortBreak,
    LongBreak,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Focus => "FOCUS",
            Phase::ShortBreak => "SHORT BREAK",
            Phase::LongBreak => "LONG BREAK",
        }
    }

    /// Sentence-case name for lists and labels.
    pub fn title(self) -> &'static str {
        match self {
            Phase::Focus => "Focus",
            Phase::ShortBreak => "Short break",
            Phase::LongBreak => "Long break",
        }
    }

    /// Stable key written to the sessions database.
    pub fn as_key(self) -> &'static str {
        match self {
            Phase::Focus => "focus",
            Phase::ShortBreak => "short-break",
            Phase::LongBreak => "long-break",
        }
    }

    /// Inverse of [`Phase::as_key`]; `None` for a key we do not know.
    pub fn from_key(key: &str) -> Option<Phase> {
        match key {
            "focus" => Some(Phase::Focus),
            "short-break" => Some(Phase::ShortBreak),
            "long-break" => Some(Phase::LongBreak),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub focus: Duration,
    pub short_break: Duration,
    pub long_break: Duration,
    /// Completed focus phases before a long break (classic pomodoro: 4).
    pub focus_sessions_per_cycle: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            focus: Duration::from_secs(25 * 60),
            short_break: Duration::from_secs(5 * 60),
            long_break: Duration::from_secs(15 * 60),
            focus_sessions_per_cycle: 4,
        }
    }
}

impl Config {
    pub fn duration_of(&self, phase: Phase) -> Duration {
        match phase {
            Phase::Focus => self.focus,
            Phase::ShortBreak => self.short_break,
            Phase::LongBreak => self.long_break,
        }
    }
}

/// Report of a phase that just ended (finished or skipped).
/// Milestone 4 turns the `Focus` ones into rows in the local sessions table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhaseEnd {
    pub phase: Phase,
    pub planned: Duration,
    /// Time actually spent. Equals `planned` when `completed`.
    pub focused: Duration,
    pub completed: bool,
}

#[derive(Debug, Clone)]
pub struct Timer {
    config: Config,
    phase: Phase,
    /// Remaining time as of the last start/pause.
    remaining_at_anchor: Duration,
    /// `Some(clock reading)` while running, `None` while idle/paused.
    running_since: Option<Duration>,
    completed_focus: u32,
    /// Full length of the CURRENT phase, fixed when the phase began, so that
    /// changing settings mid-phase can't distort its session report.
    planned: Duration,
    /// When a phase finishes, roll straight into the next one.
    auto_start: bool,
}

impl Timer {
    pub fn new(config: Config) -> Self {
        Self {
            remaining_at_anchor: config.duration_of(Phase::Focus),
            planned: config.duration_of(Phase::Focus),
            config,
            phase: Phase::Focus,
            running_since: None,
            completed_focus: 0,
            auto_start: false,
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn is_running(&self) -> bool {
        self.running_since.is_some()
    }

    /// Focus phases completed since the app started (skips don't count).
    pub fn completed_focus(&self) -> u32 {
        self.completed_focus
    }

    pub fn auto_start(&self) -> bool {
        self.auto_start
    }

    /// Start the next phase automatically when one finishes. A skipped phase
    /// never auto-starts: the user asked for it to stop.
    pub fn set_auto_start(&mut self, auto_start: bool) {
        self.auto_start = auto_start;
    }

    /// Time left at clock reading `now`. A clock that goes backwards is
    /// treated as "no time has passed" instead of panicking.
    pub fn remaining(&self, now: Duration) -> Duration {
        match self.running_since {
            Some(since) => self
                .remaining_at_anchor
                .saturating_sub(now.saturating_sub(since)),
            None => self.remaining_at_anchor,
        }
    }

    /// How far through the current phase we are, 0.0 to 1.0.
    pub fn progress(&self, now: Duration) -> f32 {
        if self.planned.is_zero() {
            return 0.0;
        }
        let left = self.remaining(now).as_secs_f32() / self.planned.as_secs_f32();
        (1.0 - left).clamp(0.0, 1.0)
    }

    pub fn start(&mut self, now: Duration) {
        if self.running_since.is_none() {
            self.running_since = Some(now);
        }
    }

    pub fn pause(&mut self, now: Duration) {
        if self.running_since.is_some() {
            self.remaining_at_anchor = self.remaining(now);
            self.running_since = None;
        }
    }

    pub fn toggle(&mut self, now: Duration) {
        if self.is_running() {
            self.pause(now);
        } else {
            self.start(now);
        }
    }

    /// Restart the current phase from its full duration, paused.
    pub fn reset(&mut self) {
        self.planned = self.config.duration_of(self.phase);
        self.remaining_at_anchor = self.planned;
        self.running_since = None;
    }

    /// Apply new durations. An untouched phase updates immediately; a phase
    /// that is running or paused part-way keeps its length, and the new
    /// values apply from the next phase (or after `reset`).
    pub fn set_config(&mut self, config: Config) {
        let untouched = self.running_since.is_none() && self.remaining_at_anchor == self.planned;
        self.config = config;
        if untouched {
            self.reset();
        }
    }

    /// Call regularly. Returns `Some` exactly once when a running phase hits zero.
    /// The timer then moves to the next phase, paused and ready to start.
    pub fn update(&mut self, now: Duration) -> Option<PhaseEnd> {
        if self.is_running() && self.remaining(now).is_zero() {
            let ended = self.finish_phase(now, true);
            if self.auto_start {
                // The next phase is full again, so starting it here simply
                // begins counting from this moment.
                self.start(now);
            }
            Some(ended)
        } else {
            None
        }
    }

    /// Jump to the next phase early. A skipped focus phase is not counted
    /// toward the long break. Consumers should ignore reports with
    /// `focused == 0` when logging sessions.
    pub fn skip(&mut self, now: Duration) -> PhaseEnd {
        self.finish_phase(now, false)
    }

    fn finish_phase(&mut self, now: Duration, completed: bool) -> PhaseEnd {
        let planned = self.planned;
        let focused = if completed {
            planned
        } else {
            planned.saturating_sub(self.remaining(now))
        };
        let ended = PhaseEnd {
            phase: self.phase,
            planned,
            focused,
            completed,
        };

        let next = match self.phase {
            Phase::Focus if completed => {
                self.completed_focus += 1;
                let per_cycle = self.config.focus_sessions_per_cycle.max(1);
                if self.completed_focus % per_cycle == 0 {
                    Phase::LongBreak
                } else {
                    Phase::ShortBreak
                }
            }
            Phase::Focus => Phase::ShortBreak,
            Phase::ShortBreak | Phase::LongBreak => Phase::Focus,
        };

        self.phase = next;
        self.planned = self.config.duration_of(next);
        self.remaining_at_anchor = self.planned;
        self.running_since = None;
        ended
    }
}

/// "MM:SS", rounding partial seconds UP so a fresh 25-minute timer shows
/// 25:00 and 00:00 only appears once the phase is truly over.
pub fn format_mm_ss(d: Duration) -> String {
    let total = (d.as_millis() + 999) / 1000;
    format!("{:02}:{:02}", total / 60, total % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn min(n: u64) -> Duration {
        Duration::from_secs(n * 60)
    }

    /// Start the current phase at `*now`, advance the clock to its end, update.
    fn run_to_end(timer: &mut Timer, now: &mut Duration) -> PhaseEnd {
        timer.start(*now);
        let left = timer.remaining(*now);
        *now += left;
        timer.update(*now).expect("phase should have ended")
    }

    #[test]
    fn fresh_timer_is_idle_focus_with_full_duration() {
        let t = Timer::new(Config::default());
        assert_eq!(t.phase(), Phase::Focus);
        assert!(!t.is_running());
        assert_eq!(t.remaining(s(0)), min(25));
        // Time passing while idle changes nothing.
        assert_eq!(t.remaining(s(9999)), min(25));
    }

    #[test]
    fn running_timer_counts_down() {
        let mut t = Timer::new(Config::default());
        t.start(s(10));
        assert_eq!(t.remaining(s(70)), min(24));
    }

    #[test]
    fn pause_freezes_and_resume_continues() {
        let mut t = Timer::new(Config::default());
        t.start(s(0));
        t.pause(s(60));
        assert_eq!(t.remaining(s(9999)), min(24));
        t.start(s(100));
        assert_eq!(t.remaining(s(160)), min(23));
    }

    #[test]
    fn update_does_nothing_while_not_running() {
        let mut t = Timer::new(Config::default());
        assert_eq!(t.update(s(99_999)), None);
    }

    #[test]
    fn focus_completes_into_short_break() {
        let mut t = Timer::new(Config::default());
        t.start(s(0));
        assert_eq!(t.update(s(1499)), None);
        let end = t.update(s(1500)).expect("focus should end");
        assert_eq!(end.phase, Phase::Focus);
        assert!(end.completed);
        assert_eq!(end.focused, min(25));
        assert_eq!(t.phase(), Phase::ShortBreak);
        assert!(!t.is_running());
        assert_eq!(t.remaining(s(1500)), min(5));
        // It reports the end only once.
        assert_eq!(t.update(s(1501)), None);
    }

    #[test]
    fn every_fourth_focus_leads_to_a_long_break() {
        let mut t = Timer::new(Config::default());
        let mut now = s(0);
        for i in 1..=4 {
            let end = run_to_end(&mut t, &mut now);
            assert_eq!(end.phase, Phase::Focus);
            let expected = if i == 4 {
                Phase::LongBreak
            } else {
                Phase::ShortBreak
            };
            assert_eq!(t.phase(), expected);
            run_to_end(&mut t, &mut now); // the break
            assert_eq!(t.phase(), Phase::Focus);
        }
        assert_eq!(t.completed_focus(), 4);
    }

    #[test]
    fn skipping_focus_reports_partial_time_and_is_not_counted() {
        let mut t = Timer::new(Config::default());
        t.start(s(0));
        let end = t.skip(s(600));
        assert_eq!(end.phase, Phase::Focus);
        assert!(!end.completed);
        assert_eq!(end.focused, min(10));
        assert_eq!(t.phase(), Phase::ShortBreak);
        assert_eq!(t.completed_focus(), 0);

        // Only three completed focuses afterwards, so no long break yet.
        let mut now = s(600);
        run_to_end(&mut t, &mut now); // finish the break
        for _ in 0..3 {
            run_to_end(&mut t, &mut now); // focus
            assert_eq!(t.phase(), Phase::ShortBreak);
            run_to_end(&mut t, &mut now); // break
        }
    }

    #[test]
    fn clock_going_backwards_does_not_panic_or_gain_time() {
        let mut t = Timer::new(Config::default());
        t.start(s(100));
        assert_eq!(t.remaining(s(50)), min(25));
    }

    #[test]
    fn reset_restores_full_phase_and_stops() {
        let mut t = Timer::new(Config::default());
        t.start(s(0));
        t.pause(s(300));
        t.reset();
        assert!(!t.is_running());
        assert_eq!(t.remaining(s(300)), min(25));
    }

    #[test]
    fn new_config_applies_at_once_to_an_untouched_phase() {
        let mut t = Timer::new(Config::default());
        t.set_config(Config {
            focus: min(50),
            ..Config::default()
        });
        assert_eq!(t.remaining(s(0)), min(50));
    }

    #[test]
    fn new_config_does_not_distort_a_phase_in_progress() {
        let mut t = Timer::new(Config::default());
        t.start(s(0));
        t.pause(s(600));
        t.set_config(Config {
            focus: min(50),
            ..Config::default()
        });
        assert_eq!(t.remaining(s(600)), min(15));
        let end = t.skip(s(600));
        assert_eq!(end.planned, min(25));
        assert_eq!(end.focused, min(10));
    }

    #[test]
    fn progress_runs_from_zero_to_one() {
        let mut t = Timer::new(Config::default());
        assert_eq!(t.progress(s(0)), 0.0);
        t.start(s(0));
        assert!((t.progress(s(750)) - 0.5).abs() < 0.001);
        assert_eq!(t.progress(s(9999)), 1.0);
    }

    #[test]
    fn auto_start_rolls_into_the_next_phase() {
        let mut t = Timer::new(Config::default());
        t.set_auto_start(true);
        let mut now = s(0);
        let end = run_to_end(&mut t, &mut now);
        assert_eq!(end.phase, Phase::Focus);
        assert_eq!(t.phase(), Phase::ShortBreak);
        assert!(t.is_running(), "the break should already be counting");
        assert_eq!(t.remaining(now), min(5));
        assert_eq!(t.remaining(now + s(60)), min(4));

        // The break ends and focus starts on its own too.
        let end = run_to_end(&mut t, &mut now);
        assert_eq!(end.phase, Phase::ShortBreak);
        assert_eq!(t.phase(), Phase::Focus);
        assert!(t.is_running());
    }

    #[test]
    fn without_auto_start_each_phase_waits_for_the_user() {
        let mut t = Timer::new(Config::default());
        assert!(!t.auto_start());
        let mut now = s(0);
        run_to_end(&mut t, &mut now);
        assert_eq!(t.phase(), Phase::ShortBreak);
        assert!(!t.is_running());
        assert_eq!(t.remaining(now), min(5));
    }

    #[test]
    fn skipping_never_auto_starts() {
        let mut t = Timer::new(Config::default());
        t.set_auto_start(true);
        t.start(s(0));
        t.skip(s(60));
        assert!(!t.is_running());
        assert_eq!(t.phase(), Phase::ShortBreak);
    }

    #[test]
    fn phase_titles_are_sentence_case() {
        assert_eq!(Phase::Focus.title(), "Focus");
        assert_eq!(Phase::ShortBreak.title(), "Short break");
        assert_eq!(Phase::LongBreak.title(), "Long break");
    }

    #[test]
    fn phase_keys_round_trip() {
        for phase in [Phase::Focus, Phase::ShortBreak, Phase::LongBreak] {
            assert_eq!(Phase::from_key(phase.as_key()), Some(phase));
        }
        assert_eq!(Phase::from_key("nope"), None);
    }

    #[test]
    fn mm_ss_formatting_rounds_up() {
        assert_eq!(format_mm_ss(min(25)), "25:00");
        assert_eq!(format_mm_ss(Duration::from_millis(1500)), "00:02");
        assert_eq!(format_mm_ss(Duration::from_millis(1)), "00:01");
        assert_eq!(format_mm_ss(Duration::ZERO), "00:00");
        assert_eq!(format_mm_ss(s(61)), "01:01");
    }
}
