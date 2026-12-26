use super::*;

impl TimerView {
    /// Jump to a phase from the tabs. It arrives paused at full length.
    pub(super) fn guest(&self) -> Option<Guest> {
        self.room.as_ref().and_then(|r| r.guest)
    }

    /// The host's timer, as sent to the room.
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
        // Joining someone else's room pauses my own timer.
        if room.as_ref().is_some_and(|r| r.guest.is_some()) && self.timer.is_running() {
            self.timer.toggle(self.now());
        }
        // The host left and the room is now mine: carry the clock over.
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
            // Started in the past, so the same time is left.
            self.timer.start(now.saturating_sub(gone));
            if !guest.running {
                self.timer.toggle(now);
            }
        }
        // My timer now records this session, so don't count it twice.
        self.earned = Duration::ZERO;
    }

    /// Count a guest's focus time, so it lands in their own stats.
    pub(super) fn tick_guest(&mut self, guest: Guest, cx: &mut Context<Self>) {
        let step = self.ticked.elapsed();
        self.ticked = Instant::now();
        let left = guest.left();
        // A new phase or a reset ends the session collected so far.
        let restarted = left > self.guest_left + Duration::from_secs(10);
        let finished = left.is_zero() && !self.guest_left.is_zero();
        if guest.phase != Phase::Focus || restarted || finished {
            let done = self.guest_left < Duration::from_secs(10);
            self.save_earned(done);
            if finished && self.settings.read(cx).settings.timer.chime {
                chime::play();
            }
        }
        if guest.phase == Phase::Focus && guest.running && !left.is_zero() {
            // Capped, so a sleeping computer doesn't count as focus.
            self.earned += step.min(Duration::from_secs(1));
        }
        self.guest_left = left;
        if format_mm_ss(left) != self.shown {
            cx.notify();
        }
    }

    /// Everyone's pictures, in the corner chosen on the Rooms page.
    pub(super) fn crowd(&self) -> Option<Div> {
        let room = self.room.as_ref()?;
        let mut row = div().absolute().flex().gap_2();
        row = match room.corner {
            Corner::TopLeft => row.top_3().left_3(),
            Corner::TopRight => row.top_3().right_3(),
            Corner::BottomLeft => row.bottom_3().left_3(),
            Corner::BottomRight => row.bottom_3().right_3(),
        };
        if room.vertical {
            row = row.flex_col();
        }
        Some(row.children(room.members.iter().map(|person| avatar(person, 36.))))
    }
}
