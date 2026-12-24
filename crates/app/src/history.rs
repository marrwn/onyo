//! The local session database.

use chrono::{DateTime, Datelike, Local, Timelike};
use directories::ProjectDirs;
use rusqlite::{params, Connection};
use studyroom_core::stats::Session;

/// Days since 1970-01-01 in local time.
pub fn day_number(t: DateTime<Local>) -> i64 {
    i64::from(t.date_naive().num_days_from_ce()) - 719_163
}

pub struct History(Connection);

impl History {
    pub fn open() -> Option<Self> {
        let dir = ProjectDirs::from("", "", "studyroom")?
            .data_dir()
            .to_path_buf();
        std::fs::create_dir_all(&dir).ok()?;
        let db = Connection::open(dir.join("studyroom.db")).ok()?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS sessions (
                id INTEGER PRIMARY KEY,
                started_at INTEGER NOT NULL,
                day INTEGER NOT NULL,
                hour INTEGER NOT NULL,
                focused_secs INTEGER NOT NULL,
                completed INTEGER NOT NULL
            )",
        )
        .ok()?;
        Some(Self(db))
    }

    /// Save a focus session that has just ended.
    pub fn add(&self, focused_secs: u64, completed: bool) {
        let start = Local::now() - chrono::Duration::seconds(focused_secs as i64);
        let result = self.0.execute(
            "INSERT INTO sessions (started_at, day, hour, focused_secs, completed)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                start.timestamp(),
                day_number(start),
                start.hour(),
                focused_secs as i64,
                completed
            ],
        );
        if let Err(e) = result {
            eprintln!("could not save session: {e}");
        }
    }

    pub fn all(&self) -> rusqlite::Result<Vec<Session>> {
        let mut query = self
            .0
            .prepare("SELECT day, hour, focused_secs, completed FROM sessions")?;
        let rows = query.query_map([], |r| {
            Ok(Session {
                day: r.get(0)?,
                hour: r.get(1)?,
                focused_secs: r.get::<_, i64>(2)?.max(0) as u64,
                completed: r.get(3)?,
            })
        })?;
        rows.collect()
    }
}
