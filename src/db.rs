//! SQLite connection setup, embedded migrations, and schema (§5).

use crate::format::now_utc;
use crate::models::{AppError, AppResult};
use rusqlite::Connection;
use std::path::Path;

pub const LATEST_SCHEMA_VERSION: i64 = 1;

pub const MIGRATION_V1: &str = r#"
CREATE TABLE courses (
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL,
  root_path TEXT NOT NULL UNIQUE,
  description TEXT,
  cover_path TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  last_opened_at TEXT,
  metadata_json TEXT
);

CREATE TABLE chapters (
  id INTEGER PRIMARY KEY,
  course_id INTEGER NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  folder_path TEXT,
  sort_index INTEGER NOT NULL,
  duration_sec INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE videos (
  id INTEGER PRIMARY KEY,
  course_id INTEGER NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
  chapter_id INTEGER REFERENCES chapters(id) ON DELETE SET NULL,
  title TEXT NOT NULL,
  file_path TEXT NOT NULL UNIQUE,
  file_name TEXT NOT NULL,
  extension TEXT,
  sort_index INTEGER NOT NULL,
  duration_sec REAL,
  last_position_sec REAL NOT NULL DEFAULT 0,
  watched_sec REAL NOT NULL DEFAULT 0,
  completed INTEGER NOT NULL DEFAULT 0 CHECK (completed IN (0,1)),
  completed_at TEXT,
  first_watched_at TEXT,
  last_watched_at TEXT
);

CREATE TABLE notes (
  id INTEGER PRIMARY KEY,
  course_id INTEGER NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
  chapter_id INTEGER REFERENCES chapters(id) ON DELETE SET NULL,
  video_id INTEGER NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
  timestamp_sec REAL,
  title TEXT,
  content_html TEXT NOT NULL,
  content_text TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE bookmarks (
  id INTEGER PRIMARY KEY,
  video_id INTEGER NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
  timestamp_sec REAL NOT NULL,
  label TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE resources (
  id INTEGER PRIMARY KEY,
  course_id INTEGER NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
  video_id INTEGER REFERENCES videos(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('subtitle','pdf','markdown','txt','pptx','other')),
  file_path TEXT NOT NULL,
  language TEXT,
  is_primary INTEGER NOT NULL DEFAULT 0 CHECK (is_primary IN (0,1)),
  created_at TEXT NOT NULL,
  UNIQUE(video_id, file_path)
);

CREATE TABLE watch_sessions (
  id INTEGER PRIMARY KEY,
  course_id INTEGER NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
  video_id INTEGER NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
  started_at TEXT NOT NULL,
  ended_at TEXT,
  duration_sec REAL NOT NULL DEFAULT 0,
  start_position_sec REAL,
  end_position_sec REAL,
  date_key TEXT NOT NULL
);

CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE INDEX idx_chapters_course ON chapters(course_id);
CREATE UNIQUE INDEX idx_chapters_virtual ON chapters(course_id) WHERE folder_path IS NULL;
CREATE INDEX idx_videos_course ON videos(course_id);
CREATE INDEX idx_videos_chapter ON videos(chapter_id);
CREATE INDEX idx_notes_course ON notes(course_id);
CREATE INDEX idx_notes_video ON notes(video_id);
CREATE INDEX idx_notes_timestamp ON notes(video_id, timestamp_sec);
CREATE INDEX idx_bookmarks_video ON bookmarks(video_id);
CREATE INDEX idx_resources_course ON resources(course_id);
CREATE INDEX idx_resources_video ON resources(video_id);
CREATE INDEX idx_watch_sessions_course ON watch_sessions(course_id);
CREATE INDEX idx_watch_sessions_video ON watch_sessions(video_id);
CREATE INDEX idx_watch_sessions_date ON watch_sessions(date_key);
"#;

const MIGRATIONS: &[(i64, &str)] = &[(1, MIGRATION_V1)];

pub fn open_database(path: &Path) -> AppResult<Connection> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut conn = Connection::open(path)?;
    configure_connection(&conn)?;
    run_migrations(&mut conn)?;
    Ok(conn)
}

pub fn open_memory_database() -> AppResult<Connection> {
    let mut conn = Connection::open_in_memory()?;
    configure_connection(&conn)?;
    run_migrations(&mut conn)?;
    Ok(conn)
}

pub fn configure_connection(conn: &Connection) -> AppResult<()> {
    let journal: String = conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
    // In-memory databases report "memory" for journal_mode; both are acceptable.
    if !journal.eq_ignore_ascii_case("wal") && !journal.eq_ignore_ascii_case("memory") {
        return Err(AppError::new(
            "database",
            "Could not enable SQLite WAL mode.",
        ));
    }
    conn.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000;",
    )?;
    Ok(())
}

pub fn schema_version(conn: &Connection) -> AppResult<i64> {
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations'",
        [],
        |row| row.get(0),
    )?;
    if exists == 0 {
        return Ok(0);
    }
    let version: Option<i64> =
        conn.query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
            row.get(0)
        })?;
    Ok(version.unwrap_or(0))
}

pub fn run_migrations(conn: &mut Connection) -> AppResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at TEXT NOT NULL
        );",
    )?;
    let current = schema_version(conn)?;
    if current > LATEST_SCHEMA_VERSION {
        return Err(AppError::new(
            "db_newer",
            "This database was created by a newer version of Co Learn.",
        ));
    }
    for (version, sql) in MIGRATIONS {
        if *version <= current {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
            rusqlite::params![version, now_utc()],
        )?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_database_migrates_to_latest() {
        let conn = open_memory_database().unwrap();
        assert_eq!(schema_version(&conn).unwrap(), LATEST_SCHEMA_VERSION);
        let tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN
                 ('courses','chapters','videos','notes','bookmarks','resources','watch_sessions','settings')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tables, 8);
        let applied: i64 = conn
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(applied, 1);
    }

    #[test]
    fn migrations_are_idempotent_and_foreign_keys_cascade() {
        let mut conn = open_memory_database().unwrap();
        run_migrations(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), LATEST_SCHEMA_VERSION);
        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);

        conn.execute(
            "INSERT INTO courses (id, title, root_path, created_at, updated_at) VALUES (1, 'C', '/tmp/c', 't', 't')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO chapters (id, course_id, title, folder_path, sort_index) VALUES (1, 1, 'Ch', 'Ch', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO videos (id, course_id, chapter_id, title, file_path, file_name, sort_index) VALUES (1, 1, 1, 'V', '/tmp/c/Ch/v.mp4', 'v.mp4', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO notes (id, course_id, chapter_id, video_id, content_html, created_at, updated_at) VALUES (1, 1, 1, 1, '<p>x</p>', 't', 't')",
            [],
        )
        .unwrap();
        conn.execute("DELETE FROM courses WHERE id = 1", [])
            .unwrap();
        let notes: i64 = conn
            .query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(notes, 0);
        let videos: i64 = conn
            .query_row("SELECT COUNT(*) FROM videos", [], |r| r.get(0))
            .unwrap();
        assert_eq!(videos, 0);
    }

    #[test]
    fn newer_database_version_is_refused() {
        let mut conn = Connection::open_in_memory().unwrap();
        configure_connection(&conn).unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);
             INSERT INTO schema_migrations VALUES (99, 't');",
        )
        .unwrap();
        let err = run_migrations(&mut conn).unwrap_err();
        assert_eq!(err.code, "db_newer");
        assert_eq!(
            err.message,
            "This database was created by a newer version of Co Learn."
        );
    }

    #[test]
    fn virtual_chapter_unique_index_enforced() {
        let conn = open_memory_database().unwrap();
        conn.execute(
            "INSERT INTO courses (id, title, root_path, created_at, updated_at) VALUES (1, 'C', '/tmp/c', 't', 't')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO chapters (course_id, title, folder_path, sort_index) VALUES (1, 'Uncategorized', NULL, 0)",
            [],
        )
        .unwrap();
        let dup = conn.execute(
            "INSERT INTO chapters (course_id, title, folder_path, sort_index) VALUES (1, 'Uncategorized', NULL, 1)",
            [],
        );
        assert!(dup.is_err());
    }
}
