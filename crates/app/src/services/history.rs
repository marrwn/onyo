//! The local session database. Reads are cached until a session is added.
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use chrono::{DateTime, Datelike, Local, Timelike};
use rusqlite::{params, Connection};
use studyroom_core::stats::Session;

/// Days since 1970-01-01 in local time.
pub fn day_number(t: DateTime<Local>) -> i64 {
    i64::from(t.date_naive().num_days_from_ce()) - 719_163
}

/// Every saved session, or `None` when it has to be read again.
static CACHE: Mutex<Option<Vec<Session>>> = Mutex::new(None);

pub struct History(PathBuf);

impl History {
    /// Cheap: the database is only opened when it is read or written.
    pub fn open() -> Option<Self> {
        crate::shared::paths::history_path().map(Self)
    }

    fn connect(&self) -> rusqlite::Result<Connection> {
        if let Some(dir) = self.0.parent() {
            // A failure here shows up when the database is opened.
            let _ = std::fs::create_dir_all(dir);
        }
        let db = Connection::open(&self.0)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS sessions (
                id INTEGER PRIMARY KEY,
                started_at INTEGER NOT NULL,
                day INTEGER NOT NULL,
                hour INTEGER NOT NULL,
                focused_secs INTEGER NOT NULL,
                completed INTEGER NOT NULL
            )",
        )?;
        Ok(db)
    }

    /// Save a focus session that has just ended.
    pub fn add(&self, focused_secs: u64, completed: bool) {
        let start = Local::now() - chrono::Duration::seconds(focused_secs as i64);
        // Held across the write, so a reader can't cache the old rows.
        let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        let result = self.connect().and_then(|db| {
            db.execute(
                "INSERT INTO sessions (started_at, day, hour, focused_secs, completed)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    start.timestamp(),
                    day_number(start),
                    start.hour(),
                    focused_secs as i64,
                    completed
                ],
            )
        });
        *cache = None;
        if let Err(e) = result {
            eprintln!("could not save session: {e}");
        }
    }

    pub fn all(&self) -> rusqlite::Result<Vec<Session>> {
        let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(sessions) = cache.as_ref() {
            return Ok(sessions.clone());
        }
        let db = self.connect()?;
        let mut query = db.prepare("SELECT day, hour, focused_secs, completed FROM sessions")?;
        let rows = query.query_map([], |r| {
            Ok(Session {
                day: r.get(0)?,
                hour: r.get(1)?,
                focused_secs: r.get::<_, i64>(2)?.max(0) as u64,
                completed: r.get(3)?,
            })
        })?;
        let sessions: Vec<Session> = rows.collect::<rusqlite::Result<_>>()?;
        *cache = Some(sessions.clone());
        Ok(sessions)
    }
}
