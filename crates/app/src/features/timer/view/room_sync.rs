use super::*;

impl TimerView {
    pub(super) fn guest(&self) -> Option<Guest> {
        self.room.as_ref().and_then(|r| r.guest)
    }

    pub fn share(&self, cx: &App) -> serde_json::Value {
        let phase = match self.timer.phase() {
            Phase::Focus => "focus",
            Phase::ShortBreak => "short",
            Phase::LongBreak => "long",
        };
        serde_json::json!({
            "phase": phase,
            "running": self.timer.is_running(),
            "remaining": self.timer.remaining(self.now()).as_millis() as u64,
            "total": self.timer.planned().as_millis() as u64,
            "blur": self.settings.read(cx).settings.background.blur,
        })
    }

    pub fn set_room(&mut self, room: Option<Scene>, cx: &mut Context<Self>) {
        if room.as_ref().is_some_and(|r| r.guest.is_some()) && self.timer.is_running() {
            self.timer.toggle(self.now());
        }
        if let Some(guest) = self.guest() {
            if room.as_ref().is_some_and(|r| r.guest.is_none()) {
                self.take_over(guest);
            }
        }
        self.room = room;
        if self.guest().is_none() {
            self.save_earned(false);
        }
        self.refresh_wallpaper(cx);
        cx.notify();
    }

    pub(super) fn take_over(&mut self, guest: Guest) {
        let now = self.now();
        self.timer.set_phase_with_total(guest.phase, guest.total);
        let gone = self.timer.remaining(now).saturating_sub(guest.left());
        if guest.running || !gone.is_zero() {
            self.timer.start(now.saturating_sub(gone));
            if !guest.running {
                self.timer.toggle(now);
            }
        }
        self.earned = Duration::ZERO;
    }

    pub(super) fn tick_guest(&mut self, guest: Guest, cx: &mut Context<Self>) {
        let step = self.ticked.elapsed();
        self.ticked = Instant::now();
        let left = guest.left();
        let restarted = left > self.guest_left + Duration::from_secs(10);
        let finished = left.is_zero() && !self.guest_left.is_zero();
        if guest.phase != Phase::Focus || restarted || finished {
            let done = self.guest_left < Duration::from_secs(10);
            self.save_earned(done);
            if finished {
                let t = &self.settings.read(cx).settings.timer;
                if t.chime {
                    chime::play_sound(t.alert_sound, t.volume);
                }
            }
        }
        if guest.phase == Phase::Focus && guest.running && !left.is_zero() {
            self.earned += step.min(Duration::from_secs(1));
        }
        self.guest_left = left;
        if format_mm_ss(left) != self.shown {
            cx.notify();
        }
    }

    pub(super) fn crowd(&self) -> Option<Div> {
        let room = self.room.as_ref()?;
        let mut row = h_flex().absolute().gap_2();
        if room.vertical {
            row = row.flex_col();
        }
        row = match room.corner {
            Corner::TopLeft => row.top_3().left_3(),
            Corner::TopRight => row.top_3().right_3(),
            Corner::BottomLeft => row.bottom_3().left_3(),
            Corner::BottomRight => row.bottom_3().right_3(),
        };
        Some(row.children(room.members.iter().map(|person| avatar(person, 36.))))
    }
}
