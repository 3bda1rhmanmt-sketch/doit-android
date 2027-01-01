//! SQLite connection and schema migrations.
use crate::Result;
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::Connection;
use std::path::Path;

const DATE: &str = "%Y-%m-%d";
const STAMP: &str = "%Y-%m-%d %H:%M:%S";

/// Each entry upgrades `user_version` by one. Never edit a released entry; append instead.
const MIGRATIONS: &[&str] = &["
CREATE TABLE tasks(
  id INTEGER PRIMARY KEY, title TEXT NOT NULL, description TEXT NOT NULL DEFAULT '',
  due TEXT, reminder TEXT, reminded INTEGER NOT NULL DEFAULT 0,
  priority INTEGER NOT NULL DEFAULT 1, category TEXT NOT NULL DEFAULT '',
  tags TEXT NOT NULL DEFAULT '', completed_at TEXT, position INTEGER NOT NULL,
  created_at TEXT NOT NULL);
CREATE TABLE notes(
  id INTEGER PRIMARY KEY, title TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '', category TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '',
  pinned INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE sessions(
  id INTEGER PRIMARY KEY, kind INTEGER NOT NULL, planned_secs INTEGER NOT NULL,
  actual_secs INTEGER NOT NULL, completed INTEGER NOT NULL, ended_at TEXT NOT NULL);
CREATE INDEX sessions_ended ON sessions(ended_at);
CREATE TABLE habits(id INTEGER PRIMARY KEY, name TEXT NOT NULL, created_at TEXT NOT NULL);
CREATE TABLE habit_log(habit_id INTEGER NOT NULL REFERENCES habits(id) ON DELETE CASCADE,
  day TEXT NOT NULL, PRIMARY KEY(habit_id, day));
CREATE TABLE daily_plan(day TEXT PRIMARY KEY, intention TEXT NOT NULL);
CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
"];

pub fn open(path: &Path) -> Result<Connection> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    prepare(conn)
}

pub fn open_in_memory() -> Result<Connection> {
    prepare(Connection::open_in_memory()?)
}

/// The schema version this build writes.
pub fn version() -> usize {
    MIGRATIONS.len()
}

fn prepare(mut conn: Connection) -> Result<Connection> {
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.busy_timeout(std::time::Duration::from_secs(3))?;
    upgrade(&mut conn)?;
    Ok(conn)
}

/// Applies the migrations the database has not seen yet.
pub fn upgrade(conn: &mut Connection) -> Result<()> {
    let version: usize = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(version) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index + 1)?;
        tx.commit()?;
    }
    Ok(())
}

pub fn date_text(date: NaiveDate) -> String {
    date.format(DATE).to_string()
}

pub fn parse_date(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text, DATE).ok()
}

pub fn stamp_text(at: NaiveDateTime) -> String {
    at.format(STAMP).to_string()
}

pub fn parse_stamp(text: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(text, STAMP).ok()
}
