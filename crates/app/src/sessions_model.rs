//! The logged sessions, shared by the timer (which writes) and the analytics
//! screen (which reads).
//!
//! The database lives in the OS data directory:
//! Linux `~/.local/share/studyroom/sessions.db`, Windows
//! `%APPDATA%\studyroom\data\sessions.db`. It is a plain SQLite file the user
//! can open, copy or delete.

use std::path::PathBuf;

use chrono::Local;
use gpui_kit::*;
use studyroom_core::{summarize, unix_now, PhaseEnd, Session, SessionStore, Summary};

/// How many recent sessions the list shows.
const RECENT_LIMIT: u32 = 24;
/// Days in the bar chart.
const WINDOW_DAYS: usize = 7;

fn database_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "studyroom")
        .map(|dirs| dirs.data_dir().join("sessions.db"))
}

/// The OS's current UTC offset in seconds, used for day boundaries.
pub fn local_offset_secs() -> i32 {
    Local::now().offset().local_minus_utc()
}

pub struct SessionsModel {
    store: Option<SessionStore>,
    pub error: Option<String>,
    pub summary: Summary,
    pub recent: Vec<Session>,
}

impl SessionsModel {
    pub fn open() -> Self {
        let mut model = Self {
            store: None,
            error: None,
            summary: Summary::default(),
            recent: Vec::new(),
        };
        match database_path() {
            Some(path) => match SessionStore::open(&path) {
                Ok(store) => model.store = Some(store),
                Err(e) => model.error = Some(format!("could not open the session log: {e}")),
            },
            None => model.error = Some("no home directory for the session log".to_string()),
        }
        model.reload();
        model
    }

    fn reload(&mut self) {
        let Some(store) = &self.store else { return };
        match (store.recent(RECENT_LIMIT), store.all()) {
            (Ok(recent), Ok(all)) => {
                self.recent = recent;
                self.summary = summarize(&all, unix_now(), local_offset_secs(), WINDOW_DAYS);
                self.error = None;
            }
            (Err(e), _) => self.error = Some(format!("could not read the session log: {e}")),
            (_, Err(e)) => self.error = Some(format!("could not read the session log: {e}")),
        }
    }

    /// Log a finished phase and refresh the numbers. Failures are shown on
    /// the analytics screen instead of interrupting the timer.
    pub fn record(&mut self, end: &PhaseEnd, cx: &mut Context<Self>) {
        if let Some(store) = &self.store {
            if let Err(e) = store.record(end, unix_now()) {
                self.error = Some(format!("could not save that session: {e}"));
            }
        }
        self.reload();
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.reload();
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if let Some(store) = &self.store {
            if let Err(e) = store.clear() {
                self.error = Some(format!("could not clear the history: {e}"));
            }
        }
        self.reload();
        cx.notify();
    }
}
