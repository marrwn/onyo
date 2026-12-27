//! Pomodoro-style timer state machine.

use std::time::Duration;

use crate::settings::TimerMode;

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub mode: TimerMode,
    pub focus: Duration,
    pub short_break: Duration,
    pub long_break: Duration,
    pub focus_sessions_per_cycle: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mode: TimerMode::Pomodoro,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhaseEnd {
    pub phase: Phase,
    pub planned: Duration,
    pub focused: Duration,
    pub completed: bool,
}

#[derive(Debug, Clone)]
pub struct Timer {
    config: Config,
    phase: Phase,
    remaining_at_anchor: Duration,
    running_since: Option<Duration>,
    completed_focus: u32,
    planned: Duration,
}

impl Timer {
    pub fn new(config: Config) -> Self {
        let remaining_at_anchor = if config.mode.is_stopwatch() {
            Duration::ZERO
        } else {
            config.duration_of(Phase::Focus)
        };
        Self {
            remaining_at_anchor,
            planned: config.duration_of(Phase::Focus),
            config,
            phase: Phase::Focus,
            running_since: None,
            completed_focus: 0,
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn planned(&self) -> Duration {
        self.planned
    }

    pub fn set_phase_with_total(&mut self, phase: Phase, total: Duration) {
        self.set_phase(phase);
        if !total.is_zero() {
            self.planned = total;
            self.remaining_at_anchor = total;
        }
    }

    pub fn is_running(&self) -> bool {
        self.running_since.is_some()
    }

    pub fn completed_focus(&self) -> u32 {
        self.completed_focus
    }

    pub fn remaining(&self, now: Duration) -> Duration {
        if self.config.mode.is_stopwatch() {
            return match self.running_since {
                Some(since) => self.remaining_at_anchor + now.saturating_sub(since),
                None => self.remaining_at_anchor,
            };
        }
        match self.running_since {
            Some(since) => self
                .remaining_at_anchor
                .saturating_sub(now.saturating_sub(since)),
            None => self.remaining_at_anchor,
        }
    }

    pub fn progress(&self, now: Duration) -> f32 {
        if self.config.mode.is_stopwatch() || self.planned.is_zero() {
            return 0.0;
        }
        let left: f32 = self.remaining(now).as_secs_f32() / self.planned.as_secs_f32();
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

    pub fn reset(&mut self) {
        self.planned = self.config.duration_of(self.phase);
        self.remaining_at_anchor = if self.config.mode.is_stopwatch() {
            Duration::ZERO
        } else {
            self.planned
        };
        self.running_since = None;
    }

    pub fn set_phase(&mut self, phase: Phase) {
        self.phase = phase;
        self.reset();
    }

    pub fn set_config(&mut self, config: Config) {
        let untouched = self.running_since.is_none() && self.remaining_at_anchor == self.planned;
        let mode_changed = self.config.mode != config.mode;
        self.config = config;
        if untouched || mode_changed {
            self.reset();
        }
    }

    pub fn update(&mut self, now: Duration) -> Option<PhaseEnd> {
        if self.config.mode.is_stopwatch() {
            return None;
        }
        if self.is_running() && self.remaining(now).is_zero() {
            Some(self.finish_phase(now, true))
        } else {
            None
        }
    }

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

        let next = if self.config.mode.is_one_shot() {
            Phase::Focus
        } else {
            match self.phase {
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
            }
        };

        self.phase = next;
        self.planned = self.config.duration_of(next);
        self.remaining_at_anchor = if self.config.mode.is_stopwatch() {
            Duration::ZERO
        } else {
            self.planned
        };
        self.running_since = None;
        ended
    }
}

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
    fn focus_completes_into_short_break() {
        let mut t = Timer::new(Config::default());
        t.start(s(0));
        assert_eq!(t.update(s(1499)), None);
        let end = t.update(s(1500)).expect("focus should end");
        assert_eq!(end.phase, Phase::Focus);
        assert!(end.completed);
        assert_eq!(t.phase(), Phase::ShortBreak);
        assert!(!t.is_running());
        assert_eq!(t.remaining(s(1500)), min(5));
    }

    #[test]
    fn every_fourth_focus_leads_to_a_long_break() {
        let mut t = Timer::new(Config::default());
        let mut now = s(0);
        for i in 1..=4 {
            run_to_end(&mut t, &mut now);
            let expected = if i == 4 {
                Phase::LongBreak
            } else {
                Phase::ShortBreak
            };
            assert_eq!(t.phase(), expected);
            run_to_end(&mut t, &mut now);
        }
        assert_eq!(t.completed_focus(), 4);
    }

    #[test]
    fn mm_ss_formatting_rounds_up() {
        assert_eq!(format_mm_ss(min(25)), "25:00");
        assert_eq!(format_mm_ss(Duration::from_millis(1500)), "00:02");
        assert_eq!(format_mm_ss(Duration::ZERO), "00:00");
    }
}
