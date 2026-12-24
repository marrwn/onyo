//! The local session log, stored in SQLite next to the settings file.
//!
//! One row per focus phase that actually ran. The analytics screen reads them
//! back. Everything is local: no network, no account, no server.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};

use crate::timer::{Phase, PhaseEnd};

/// Unix seconds, or 0 if the system clock is before 1970.
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// One finished focus phase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: i64,
    pub phase: Phase,
    /// Unix seconds when the phase began.
    pub started_at: i64,
    /// Unix seconds when it ended.
    pub ended_at: i64,
    pub planned_secs: i64,
    pub focused_secs: i64,
    pub completed: bool,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS sessions (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    phase        TEXT    NOT NULL,
    started_at   INTEGER NOT NULL,
    ended_at     INTEGER NOT NULL,
    planned_secs INTEGER NOT NULL,
    focused_secs INTEGER NOT NULL,
    completed    INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_ended_at ON sessions (ended_at);
";

/// Owns the database connection. Cheap to keep for the life of the app.
pub struct SessionStore {
    conn: Connection,
}

impl SessionStore {
    /// Open (or create) the database file. Parent directories are created.
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(dir);
            }
        }
        Self::from_connection(Connection::open(path)?)
    }

    /// A throwaway database in memory. Used by the tests.
    pub fn open_in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(2))?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    /// Log a finished phase. Returns the new row id, or `None` when nothing
    /// happened worth remembering (a phase skipped before any time passed).
    pub fn record(&self, end: &PhaseEnd, ended_at: i64) -> rusqlite::Result<Option<i64>> {
        let focused = end.focused.as_secs() as i64;
        if focused <= 0 {
            return Ok(None);
        }
        let started_at = ended_at.saturating_sub(focused);
        self.conn.execute(
            "INSERT INTO sessions
                (phase, started_at, ended_at, planned_secs, focused_secs, completed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                end.phase.as_key(),
                started_at,
                ended_at,
                end.planned.as_secs() as i64,
                focused,
                i64::from(end.completed),
            ],
        )?;
        Ok(Some(self.conn.last_insert_rowid()))
    }

    /// Newest first.
    pub fn recent(&self, limit: u32) -> rusqlite::Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, phase, started_at, ended_at, planned_secs, focused_secs, completed
             FROM sessions ORDER BY ended_at DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], row_to_session)?;
        rows.collect()
    }

    /// Everything that ended at or after `from`, oldest first.
    pub fn since(&self, from: i64) -> rusqlite::Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, phase, started_at, ended_at, planned_secs, focused_secs, completed
             FROM sessions WHERE ended_at >= ?1 ORDER BY ended_at ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![from], row_to_session)?;
        rows.collect()
    }

    /// Every session ever logged, oldest first.
    pub fn all(&self) -> rusqlite::Result<Vec<Session>> {
        self.since(0)
    }

    pub fn count(&self) -> rusqlite::Result<i64> {
        self.conn
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
    }

    /// Forget everything. Used by "Reset stats".
    pub fn clear(&self) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM sessions", [])?;
        Ok(())
    }
}

fn row_to_session(row: &rusqlite::Row<'_>) -> rusqlite::Result<Session> {
    let phase: String = row.get(1)?;
    let completed: i64 = row.get(6)?;
    Ok(Session {
        id: row.get(0)?,
        phase: Phase::from_key(&phase).unwrap_or(Phase::Focus),
        started_at: row.get(2)?,
        ended_at: row.get(3)?,
        planned_secs: row.get(4)?,
        focused_secs: row.get(5)?,
        completed: completed != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timer::Config;
    use std::time::Duration;

    fn end(phase: Phase, planned: u64, focused: u64, completed: bool) -> PhaseEnd {
        PhaseEnd {
            phase,
            planned: Duration::from_secs(planned),
            focused: Duration::from_secs(focused),
            completed,
        }
    }

    #[test]
    fn recording_a_completed_focus_round_trips() {
        let store = SessionStore::open_in_memory().unwrap();
        let id = store
            .record(&end(Phase::Focus, 1500, 1500, true), 1_700_000_000)
            .unwrap()
            .expect("should be logged");

        let rows = store.recent(10).unwrap();
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.id, id);
        assert_eq!(row.phase, Phase::Focus);
        assert_eq!(row.ended_at, 1_700_000_000);
        assert_eq!(row.started_at, 1_700_000_000 - 1500);
        assert_eq!(row.planned_secs, 1500);
        assert_eq!(row.focused_secs, 1500);
        assert!(row.completed);
    }

    #[test]
    fn a_skipped_phase_with_no_time_is_not_logged() {
        let store = SessionStore::open_in_memory().unwrap();
        assert_eq!(
            store.record(&end(Phase::Focus, 1500, 0, false), 5).unwrap(),
            None
        );
        assert_eq!(store.count().unwrap(), 0);
    }

    #[test]
    fn a_partly_skipped_phase_keeps_its_partial_time() {
        let store = SessionStore::open_in_memory().unwrap();
        store
            .record(&end(Phase::Focus, 1500, 600, false), 1_000)
            .unwrap();
        let row = &store.recent(1).unwrap()[0];
        assert_eq!(row.focused_secs, 600);
        assert!(!row.completed);
        assert_eq!(row.started_at, 400);
    }

    #[test]
    fn breaks_are_logged_with_their_phase() {
        let store = SessionStore::open_in_memory().unwrap();
        store
            .record(&end(Phase::ShortBreak, 300, 300, true), 10)
            .unwrap();
        store
            .record(&end(Phase::LongBreak, 900, 900, true), 20)
            .unwrap();
        let rows = store.recent(10).unwrap();
        assert_eq!(rows[0].phase, Phase::LongBreak);
        assert_eq!(rows[1].phase, Phase::ShortBreak);
    }

    #[test]
    fn recent_is_newest_first_and_limited() {
        let store = SessionStore::open_in_memory().unwrap();
        for i in 0..5 {
            store
                .record(&end(Phase::Focus, 60, 60, true), 100 + i)
                .unwrap();
        }
        let rows = store.recent(3).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].ended_at, 104);
        assert_eq!(rows[2].ended_at, 102);
    }

    #[test]
    fn since_filters_by_end_time_oldest_first() {
        let store = SessionStore::open_in_memory().unwrap();
        store.record(&end(Phase::Focus, 60, 60, true), 100).unwrap();
        store.record(&end(Phase::Focus, 60, 60, true), 200).unwrap();
        let rows = store.since(150).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].ended_at, 200);
    }

    #[test]
    fn clear_empties_the_table() {
        let store = SessionStore::open_in_memory().unwrap();
        store.record(&end(Phase::Focus, 60, 60, true), 1).unwrap();
        store.clear().unwrap();
        assert_eq!(store.count().unwrap(), 0);
    }

    #[test]
    fn config_durations_reach_the_row() {
        let store = SessionStore::open_in_memory().unwrap();
        let mut timer = crate::timer::Timer::new(Config::default());
        timer.start(Duration::ZERO);
        let ended = timer.skip(Duration::from_secs(300));
        store.record(&ended, 1_000).unwrap();
        let row = &store.recent(1).unwrap()[0];
        assert_eq!(row.planned_secs, 1500);
        assert_eq!(row.focused_secs, 300);
    }
}
