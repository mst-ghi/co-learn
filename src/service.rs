//! Application service layer: courses, scanning/reconciliation, notes, progress, stats,
//! settings, backup/restore, export, and media resource preparation.

use crate::db::{LATEST_SCHEMA_VERSION, open_database};
use crate::format::{
    date_key_local, monday_of_week, natural_cmp, now_utc, parse_date_key, previous_period_range,
    today_local_date_key, week_bucket_key,
};
use crate::models::*;
use crate::resources::{
    convert_subtitle_to_vtt_text, decode_text, is_in_app_viewable, is_video_extension,
    language_label, parse_vtt, subtitle_cache_filename,
};
use crate::scanner::{ScannedCourse, scan_folder};
use crate::security::{resolve_destination_outside_roots, resolve_within, sanitize_note_html};
use chrono::{DateTime, Duration as ChronoDuration, Local, NaiveDate, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const MAX_TEXT_RESOURCE_BYTES: usize = 5 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub log_dir: PathBuf,
}

impl AppPaths {
    pub fn new(
        data_dir: impl Into<PathBuf>,
        cache_dir: impl Into<PathBuf>,
        log_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            data_dir: data_dir.into(),
            cache_dir: cache_dir.into(),
            log_dir: log_dir.into(),
        }
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("co-learn.db")
    }

    pub fn backup_path(&self) -> PathBuf {
        self.data_dir.join("co-learn.db.bak")
    }

    pub fn restore_staging_path(&self) -> PathBuf {
        self.data_dir.join("co-learn.db.restore")
    }

    pub fn subtitle_cache_dir(&self) -> PathBuf {
        self.cache_dir.join("subtitles")
    }
}

#[derive(Clone)]
pub struct AppService {
    inner: Arc<Inner>,
}

struct Inner {
    conn: Mutex<Connection>,
    paths: AppPaths,
}

fn lock_err() -> AppError {
    AppError::internal("The database lock could not be acquired.")
}

fn db_err(e: rusqlite::Error) -> AppError {
    AppError::new("database", format!("Database error: {e}"))
}

fn io_err(context: &str, e: std::io::Error) -> AppError {
    AppError::new("io", format!("{context}: {e}"))
}

fn file_name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

fn format_json_error(e: serde_json::Error) -> AppError {
    AppError::new("invalid_value", format!("Invalid value: {e}"))
}

fn course_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Course> {
    Ok(Course {
        id: row.get(0)?,
        title: row.get(1)?,
        root_path: row.get(2)?,
        description: row.get(3)?,
        cover_path: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
        last_opened_at: row.get(7)?,
        metadata_json: row.get(8)?,
    })
}

const COURSE_COLUMNS: &str = "id, title, root_path, description, cover_path, created_at, updated_at, last_opened_at, metadata_json";

fn fetch_course(conn: &Connection, course_id: i64) -> AppResult<Course> {
    conn.query_row(
        &format!("SELECT {COURSE_COLUMNS} FROM courses WHERE id = ?1"),
        [course_id],
        course_from_row,
    )
    .optional()?
    .ok_or_else(|| AppError::new("course_not_found", "The course could not be found."))
}

fn video_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Video> {
    let completed: i64 = row.get(10)?;
    Ok(Video {
        id: row.get(0)?,
        course_id: row.get(1)?,
        chapter_id: row.get(2)?,
        title: row.get(3)?,
        file_path: row.get(4)?,
        file_name: row.get(5)?,
        extension: row.get(6)?,
        sort_index: row.get(7)?,
        duration_sec: row.get(8)?,
        last_position_sec: row.get(9)?,
        completed: completed != 0,
        completed_at: row.get(11)?,
        watched_sec: row.get(12)?,
        first_watched_at: row.get(13)?,
        last_watched_at: row.get(14)?,
        resource_kinds: Vec::new(),
    })
}

const VIDEO_COLUMNS: &str = "id, course_id, chapter_id, title, file_path, file_name, extension, sort_index, duration_sec, last_position_sec, completed, completed_at, watched_sec, first_watched_at, last_watched_at";

fn fetch_video(conn: &Connection, video_id: i64) -> AppResult<Video> {
    conn.query_row(
        &format!("SELECT {VIDEO_COLUMNS} FROM videos WHERE id = ?1"),
        [video_id],
        video_from_row,
    )
    .optional()?
    .ok_or_else(|| AppError::new("video_not_found", "The video could not be found."))
}

fn note_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        course_id: row.get(1)?,
        chapter_id: row.get(2)?,
        video_id: row.get(3)?,
        timestamp_sec: row.get(4)?,
        title: row.get(5)?,
        content_html: row.get(6)?,
        content_text: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

const NOTE_COLUMNS: &str = "id, course_id, chapter_id, video_id, timestamp_sec, title, content_html, content_text, created_at, updated_at";

const NOTE_COLUMNS_ALIASED: &str = "n.id, n.course_id, n.chapter_id, n.video_id, n.timestamp_sec, n.title, n.content_html, n.content_text, n.created_at, n.updated_at";

fn fetch_note(conn: &Connection, note_id: i64) -> AppResult<Note> {
    conn.query_row(
        &format!("SELECT {NOTE_COLUMNS} FROM notes WHERE id = ?1"),
        [note_id],
        note_from_row,
    )
    .optional()?
    .ok_or_else(|| AppError::new("note_not_found", "The note could not be found."))
}

#[derive(Debug, Clone)]
struct ResourceRow {
    id: i64,
    course_id: i64,
    video_id: Option<i64>,
    kind: String,
    file_path: String,
    language: Option<String>,
    is_primary: bool,
}

fn resource_row_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ResourceRow> {
    let is_primary: i64 = row.get(6)?;
    Ok(ResourceRow {
        id: row.get(0)?,
        course_id: row.get(1)?,
        video_id: row.get(2)?,
        kind: row.get(3)?,
        file_path: row.get(4)?,
        language: row.get(5)?,
        is_primary: is_primary != 0,
    })
}

fn fetch_resource_row(conn: &Connection, resource_id: i64) -> AppResult<ResourceRow> {
    conn.query_row(
        "SELECT id, course_id, video_id, kind, file_path, language, is_primary FROM resources WHERE id = ?1",
        [resource_id],
        resource_row_from_row,
    )
    .optional()?
    .ok_or_else(|| AppError::new("resource_not_found", "The resource could not be found."))
}

fn subtitle_extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn subtitle_convertible_for_path(kind: &str, path: &Path) -> bool {
    if kind != "subtitle" {
        return false;
    }
    match subtitle_extension(path).as_str() {
        "vtt" | "srt" => true,
        "ass" => {
            let Ok(bytes) = fs::read(path) else {
                return false;
            };
            convert_subtitle_to_vtt_text("ass", &bytes).is_ok()
        }
        _ => false,
    }
}

fn resource_dto(row: &ResourceRow) -> Resource {
    let path = Path::new(&row.file_path);
    let convertible = subtitle_convertible_for_path(&row.kind, path);
    Resource {
        id: row.id,
        course_id: row.course_id,
        video_id: row.video_id,
        kind: row.kind.clone(),
        language: row.language.clone(),
        is_primary: row.is_primary,
        display_name: file_name_of(&row.file_path),
        in_app_viewable: is_in_app_viewable(&row.kind),
        convertible,
    }
}

impl AppService {
    /// Open the database under `paths`, applying pending restore staging and startup cleanup.
    pub fn open(paths: AppPaths) -> AppResult<Self> {
        fs::create_dir_all(&paths.data_dir)?;
        fs::create_dir_all(&paths.cache_dir)?;
        fs::create_dir_all(&paths.log_dir)?;
        apply_pending_restore(&paths)?;
        let conn = open_database(&paths.db_path())?;
        let service = Self::from_parts(conn, paths);
        service.cleanup_stale_sessions()?;
        Ok(service)
    }

    pub fn from_connection(conn: Connection, paths: AppPaths) -> AppResult<Self> {
        fs::create_dir_all(&paths.data_dir)?;
        fs::create_dir_all(&paths.cache_dir)?;
        fs::create_dir_all(&paths.log_dir)?;
        let service = Self::from_parts(conn, paths);
        service.cleanup_stale_sessions()?;
        Ok(service)
    }

    fn from_parts(conn: Connection, paths: AppPaths) -> Self {
        Self {
            inner: Arc::new(Inner {
                conn: Mutex::new(conn),
                paths,
            }),
        }
    }

    pub fn paths(&self) -> &AppPaths {
        &self.inner.paths
    }

    pub fn cleanup_stale_sessions(&self) -> AppResult<()> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        cleanup_stale_sessions_with(&conn)
    }

    // ------------------------------------------------------------------
    // Courses & scanning
    // ------------------------------------------------------------------

    pub fn scan_course_folder(&self, root: &Path) -> AppResult<CourseScanPreview> {
        let root_real = fs::canonicalize(root)
            .map_err(|_| AppError::new("root_missing", "The course folder could not be found."))?;
        let scanned = scan_folder(&root_real)?;
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let existing = find_course_by_root(&conn, &scanned.root_path)?;
        build_preview(&conn, &scanned, existing.as_ref())
    }

    pub fn confirm_course_scan(&self, root: &Path) -> AppResult<Course> {
        let root_real = fs::canonicalize(root)
            .map_err(|_| AppError::new("root_missing", "The course folder could not be found."))?;
        let scanned = scan_folder(&root_real)?;
        let mut conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        if let Some(existing) = find_course_by_root(&conn, &scanned.root_path)? {
            return Ok(existing);
        }
        let tx = conn.transaction()?;
        let now = now_utc();
        tx.execute(
            "INSERT INTO courses (title, root_path, description, cover_path, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![
                scanned.title,
                scanned.root_path,
                scanned.description,
                scanned.cover_path,
                now
            ],
        )?;
        let course_id = tx.last_insert_rowid();
        insert_scan_tree(&tx, course_id, &scanned, &now)?;
        tx.commit()?;
        fetch_course(&conn, course_id)
    }

    pub fn scan_course_update(&self, course_id: i64) -> AppResult<CourseScanPreview> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let course = fetch_course(&conn, course_id)?;
        let root = PathBuf::from(&course.root_path);
        let scanned = scan_folder(&root)?;
        let mut preview = build_preview(&conn, &scanned, Some(&course))?;
        preview.title = course.title;
        preview.description = course.description;
        preview.cover_path = course.cover_path;
        preview.already_registered = true;
        preview.course_id = Some(course.id);
        Ok(preview)
    }

    pub fn confirm_course_update(&self, course_id: i64) -> AppResult<Course> {
        let mut conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let course = fetch_course(&conn, course_id)?;
        let root = PathBuf::from(&course.root_path);
        let scanned = scan_folder(&root)?;
        let now = now_utc();
        let tx = conn.transaction()?;
        reconcile_course(&tx, course_id, &scanned, &now)?;
        tx.commit()?;
        fetch_course(&conn, course_id)
    }

    pub fn list_courses(&self) -> AppResult<Vec<CourseSummary>> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let mut stmt = conn.prepare(&format!("SELECT {COURSE_COLUMNS} FROM courses"))?;
        let courses: Vec<Course> = stmt
            .query_map([], course_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        let mut summaries = Vec::with_capacity(courses.len());
        for course in courses {
            summaries.push(course_summary(&conn, &course)?);
        }
        summaries.sort_by(|a, b| {
            let a_opened = a.last_opened_at.clone().unwrap_or_default();
            let b_opened = b.last_opened_at.clone().unwrap_or_default();
            b_opened
                .cmp(&a_opened)
                .then_with(|| natural_cmp(&a.title, &b.title))
        });
        Ok(summaries)
    }

    pub fn get_course(&self, course_id: i64) -> AppResult<CourseDetail> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let course = fetch_course(&conn, course_id)?;
        let totals = course_totals(&conn, course_id)?;
        let mut chapters = Vec::new();
        let mut stmt = conn.prepare(
            "SELECT id, course_id, title, folder_path, sort_index, duration_sec
             FROM chapters WHERE course_id = ?1 ORDER BY sort_index ASC, id ASC",
        )?;
        let chapter_rows: Vec<(i64, i64, String, Option<String>, i64, i64)> = stmt
            .query_map([course_id], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (id, cid, title, folder_path, sort_index, duration_sec) in chapter_rows {
            let mut vstmt = conn.prepare(&format!(
                "SELECT {VIDEO_COLUMNS} FROM videos WHERE chapter_id = ?1 ORDER BY sort_index ASC, id ASC"
            ))?;
            let mut videos: Vec<Video> = vstmt
                .query_map([id], video_from_row)?
                .collect::<Result<Vec<_>, _>>()?;
            for video in &mut videos {
                let mut rstmt = conn.prepare(
                    "SELECT DISTINCT kind FROM resources WHERE video_id = ?1 ORDER BY kind ASC",
                )?;
                video.resource_kinds = rstmt
                    .query_map([video.id], |r| r.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
            }
            chapters.push(ChapterDetail {
                id,
                title,
                folder_path,
                sort_index,
                duration_sec,
                videos,
            });
            let _ = cid;
        }
        // Defensive: attach any orphaned videos (chapter_id NULL) as a last virtual chapter.
        let mut orphan_stmt = conn.prepare(&format!(
            "SELECT {VIDEO_COLUMNS} FROM videos WHERE course_id = ?1 AND chapter_id IS NULL ORDER BY sort_index ASC, id ASC"
        ))?;
        let mut orphans: Vec<Video> = orphan_stmt
            .query_map([course_id], video_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        for video in &mut orphans {
            let mut rstmt = conn.prepare(
                "SELECT DISTINCT kind FROM resources WHERE video_id = ?1 ORDER BY kind ASC",
            )?;
            video.resource_kinds = rstmt
                .query_map([video.id], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
        }
        if !orphans.is_empty() {
            chapters.push(ChapterDetail {
                id: -1,
                title: "Uncategorized".to_string(),
                folder_path: None,
                sort_index: i64::MAX,
                duration_sec: 0,
                videos: orphans,
            });
        }
        let cover_available = course
            .cover_path
            .as_deref()
            .map(|p| Path::new(p).is_file())
            .unwrap_or(false);
        Ok(CourseDetail {
            id: course.id,
            title: course.title,
            root_path: course.root_path,
            description: course.description,
            cover_available,
            created_at: course.created_at,
            updated_at: course.updated_at,
            last_opened_at: course.last_opened_at,
            total_watched_sec: totals.watched_sec,
            total_duration_sec: if totals.unknown_duration_count == 0 {
                Some(totals.duration_sec)
            } else {
                None
            },
            unknown_duration_count: totals.unknown_duration_count,
            video_count: totals.video_count,
            completed_count: totals.completed_count,
            progress_pct: totals.progress_pct(),
            time_progress_pct: totals.time_progress_pct(),
            chapters,
        })
    }

    pub fn update_course_metadata(
        &self,
        course_id: i64,
        patch: CourseMetadataPatch,
    ) -> AppResult<Course> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let course = fetch_course(&conn, course_id)?;
        let title = match patch.title {
            Some(t) if !t.trim().is_empty() => t.trim().to_string(),
            Some(_) => {
                return Err(AppError::new(
                    "invalid_title",
                    "The course title cannot be empty.",
                ));
            }
            None => course.title.clone(),
        };
        let description = match patch.description {
            Some(d) => d.filter(|d| !d.trim().is_empty()),
            None => course.description.clone(),
        };
        let now = now_utc();
        conn.execute(
            "UPDATE courses SET title = ?1, description = ?2, updated_at = ?3 WHERE id = ?4",
            params![title, description, now, course_id],
        )?;
        fetch_course(&conn, course_id)
    }

    pub fn remove_course(&self, course_id: i64) -> AppResult<()> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let changed = conn.execute("DELETE FROM courses WHERE id = ?1", [course_id])?;
        if changed == 0 {
            return Err(AppError::new(
                "course_not_found",
                "The course could not be found.",
            ));
        }
        Ok(())
    }

    pub fn mark_course_opened(&self, course_id: i64) -> AppResult<()> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let changed = conn.execute(
            "UPDATE courses SET last_opened_at = ?1 WHERE id = ?2",
            params![now_utc(), course_id],
        )?;
        if changed == 0 {
            return Err(AppError::new(
                "course_not_found",
                "The course could not be found.",
            ));
        }
        Ok(())
    }

    pub fn openable_course_root(&self, course_id: i64) -> AppResult<PathBuf> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let course = fetch_course(&conn, course_id)?;
        let root = fs::canonicalize(&course.root_path)
            .map_err(|_| AppError::new("root_missing", "The course folder could not be found."))?;
        Ok(root)
    }

    pub fn load_cover_image(&self, course_id: i64) -> AppResult<Option<CoverImage>> {
        let root_and_cover = {
            let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
            let course = fetch_course(&conn, course_id)?;
            (course.root_path, course.cover_path)
        };
        let Some(cover_path) = root_and_cover.1 else {
            return Ok(None);
        };
        let root = PathBuf::from(&root_and_cover.0);
        let real = resolve_within(&root, Path::new(&cover_path))?;
        let bytes = fs::read(&real).map_err(|e| io_err("The cover image could not be read", e))?;
        let img = image::load_from_memory(&bytes)
            .map_err(|_| AppError::new("invalid_cover", "The cover image could not be decoded."))?
            .to_rgba8();
        let (width, height) = img.dimensions();
        Ok(Some(CoverImage {
            width,
            height,
            rgba: img.into_raw(),
        }))
    }

    // ------------------------------------------------------------------
    // Resources & media
    // ------------------------------------------------------------------

    pub fn list_resources(&self, video_id: i64) -> AppResult<Vec<Resource>> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let mut stmt = conn.prepare(
            "SELECT id, course_id, video_id, kind, file_path, language, is_primary
             FROM resources WHERE video_id = ?1 ORDER BY is_primary DESC, id ASC",
        )?;
        let rows: Vec<ResourceRow> = stmt
            .query_map([video_id], resource_row_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows.iter().map(resource_dto).collect())
    }

    pub fn openable_resource_path(&self, resource_id: i64) -> AppResult<PathBuf> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let row = fetch_resource_row(&conn, resource_id)?;
        let course = fetch_course(&conn, row.course_id)?;
        let path = resolve_within(Path::new(&course.root_path), Path::new(&row.file_path))?;
        Ok(path)
    }

    pub fn open_with_system(&self, resource_id: i64) -> AppResult<PathBuf> {
        self.openable_resource_path(resource_id)
    }

    pub fn get_video(&self, video_id: i64) -> AppResult<VideoDetail> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let video = fetch_video(&conn, video_id)?;
        let course_title: String = conn
            .query_row(
                "SELECT title FROM courses WHERE id = ?1",
                [video.course_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| AppError::new("course_not_found", "The course could not be found."))?;
        let chapter_title: Option<String> = match video.chapter_id {
            Some(id) => conn
                .query_row("SELECT title FROM chapters WHERE id = ?1", [id], |r| {
                    r.get(0)
                })
                .optional()?,
            None => None,
        };
        let course_root = fetch_course(&conn, video.course_id)?.root_path;
        // Resolve the file path for playback; missing files are reported here.
        let resolved = resolve_within(Path::new(&course_root), Path::new(&video.file_path))?;
        let file_path = resolved.to_string_lossy().into_owned();

        let mut stmt = conn.prepare(
            "SELECT id, course_id, video_id, kind, file_path, language, is_primary
             FROM resources WHERE video_id = ?1 ORDER BY is_primary DESC, id ASC",
        )?;
        let rows: Vec<ResourceRow> = stmt
            .query_map([video_id], resource_row_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        let resources: Vec<Resource> = rows.iter().map(resource_dto).collect();
        let subtitles: Vec<Resource> = resources
            .iter()
            .filter(|r| r.kind == "subtitle")
            .cloned()
            .collect();
        let note_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM notes WHERE video_id = ?1",
            [video_id],
            |r| r.get(0),
        )?;
        let bookmark_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM bookmarks WHERE video_id = ?1",
            [video_id],
            |r| r.get(0),
        )?;
        let video_course_id = video.course_id;
        let video_chapter_id = video.chapter_id;
        Ok(VideoDetail {
            video,
            course_id: video_course_id,
            course_title,
            chapter_id: video_chapter_id,
            chapter_title,
            file_path,
            subtitles,
            resources,
            note_count: note_count as usize,
            bookmark_count: bookmark_count as usize,
        })
    }

    pub fn report_video_duration(
        &self,
        video_id: i64,
        duration_sec: f64,
    ) -> AppResult<VideoDurationResult> {
        if !duration_sec.is_finite() || duration_sec <= 0.0 {
            return Err(AppError::new(
                "invalid_duration",
                "The video duration is not valid.",
            ));
        }
        let mut conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let tx = conn.transaction()?;
        let video = fetch_video(&tx, video_id)?;
        let old_duration = video.duration_sec.filter(|d| d.is_finite() && *d > 0.0);
        let mut completed = video.completed;
        let now = now_utc();
        if old_duration.is_none() {
            tx.execute(
                "UPDATE videos SET duration_sec = ?1 WHERE id = ?2",
                params![duration_sec, video_id],
            )?;
            update_chapter_duration(&tx, video.chapter_id)?;
            if !completed && video.watched_sec >= 0.9 * duration_sec {
                tx.execute(
                    "UPDATE videos SET completed = 1, completed_at = ?1 WHERE id = ?2",
                    params![now, video_id],
                )?;
                completed = true;
            }
        }
        let effective_duration = old_duration.unwrap_or(duration_sec);
        let chapter_duration_sec = match video.chapter_id {
            Some(cid) => tx
                .query_row(
                    "SELECT duration_sec FROM chapters WHERE id = ?1",
                    [cid],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(0),
            None => 0,
        };
        let (sum_known, unknown_count): (f64, i64) = tx.query_row(
            "SELECT COALESCE(SUM(duration_sec), 0), SUM(CASE WHEN duration_sec IS NULL THEN 1 ELSE 0 END)
             FROM videos WHERE course_id = ?1",
            [video.course_id],
            |r| Ok((r.get(0)?, r.get::<_, Option<i64>>(1)?.unwrap_or(0))),
        )?;
        tx.commit()?;
        Ok(VideoDurationResult {
            video_id,
            duration_sec: effective_duration,
            chapter_duration_sec,
            course_duration_sec: if unknown_count == 0 {
                Some(sum_known)
            } else {
                None
            },
            completed,
        })
    }

    pub fn update_video_progress(
        &self,
        video_id: i64,
        position_sec: f64,
        duration_sec: Option<f64>,
        watched_delta_sec: f64,
    ) -> AppResult<VideoProgress> {
        let mut position = if position_sec.is_finite() && position_sec > 0.0 {
            position_sec
        } else {
            0.0
        };
        let mut delta = if watched_delta_sec.is_finite() && watched_delta_sec > 0.0 {
            watched_delta_sec.min(15.0)
        } else {
            0.0
        };
        let provided_duration = duration_sec.filter(|d| d.is_finite() && *d > 0.0);
        let mut conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let tx = conn.transaction()?;
        let video = fetch_video(&tx, video_id)?;
        let now_dt: DateTime<Utc> = Utc::now();
        let now = now_dt.to_rfc3339_opts(SecondsFormat::Millis, true);

        let mut duration = video.duration_sec.filter(|d| d.is_finite() && *d > 0.0);
        let mut duration_changed = false;
        if duration.is_none()
            && let Some(d) = provided_duration
        {
            duration = Some(d);
            duration_changed = true;
        }
        if let Some(dur) = duration {
            position = position.clamp(0.0, dur);
        }
        let mut watched = video.watched_sec.max(0.0) + delta;
        if let Some(dur) = duration {
            watched = watched.clamp(0.0, dur);
        }
        let old_watched = video.watched_sec.max(0.0);
        let mut completed = video.completed;
        let mut completed_at = video.completed_at.clone();
        if let Some(dur) = duration
            && !completed
            && old_watched < 0.9 * dur
            && watched >= 0.9 * dur
        {
            completed = true;
            completed_at = Some(now.clone());
        }
        let first_watched_at =
            if video.first_watched_at.is_none() && (delta > 0.0 || position > 0.0) {
                Some(now.clone())
            } else {
                video.first_watched_at.clone()
            };
        if duration_changed {
            tx.execute(
                "UPDATE videos SET duration_sec = ?1 WHERE id = ?2",
                params![duration, video_id],
            )?;
        }
        tx.execute(
            "UPDATE videos SET last_position_sec = ?1, watched_sec = ?2, completed = ?3,
             completed_at = ?4, first_watched_at = ?5, last_watched_at = ?6 WHERE id = ?7",
            params![
                position,
                watched,
                if completed { 1 } else { 0 },
                completed_at,
                first_watched_at,
                now,
                video_id
            ],
        )?;
        // Ensure delta cannot exceed the remaining duration (after clamp).
        if let Some(dur) = duration {
            let max_delta = (dur - old_watched).max(0.0);
            delta = delta.min(max_delta);
        }
        if delta > 0.0 {
            record_watch_session(&tx, &video, &now_dt, delta, position)?;
        }
        if duration_changed {
            update_chapter_duration(&tx, video.chapter_id)?;
        }
        tx.commit()?;
        Ok(video_progress_value(
            video_id,
            position,
            watched,
            completed,
            completed_at,
            duration,
        ))
    }

    pub fn set_video_completed(&self, video_id: i64, completed: bool) -> AppResult<VideoProgress> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let video = fetch_video(&conn, video_id)?;
        let now = now_utc();
        let (new_completed, completed_at) = if completed {
            (
                1,
                Some(video.completed_at.clone().unwrap_or_else(|| now.clone())),
            )
        } else {
            (0, None)
        };
        conn.execute(
            "UPDATE videos SET completed = ?1, completed_at = ?2 WHERE id = ?3",
            params![new_completed, completed_at, video_id],
        )?;
        Ok(video_progress_value(
            video_id,
            video.last_position_sec,
            video.watched_sec,
            completed,
            completed_at,
            video.duration_sec,
        ))
    }

    pub fn convert_subtitle_to_vtt(&self, resource_id: i64) -> AppResult<CachedSubtitle> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let row = fetch_resource_row(&conn, resource_id)?;
        if row.kind != "subtitle" {
            return Err(AppError::new(
                "not_subtitle",
                "That resource is not a subtitle.",
            ));
        }
        let course = fetch_course(&conn, row.course_id)?;
        drop(conn);
        let path = resolve_within(Path::new(&course.root_path), Path::new(&row.file_path))?;
        let meta =
            fs::metadata(&path).map_err(|e| io_err("The subtitle file could not be read", e))?;
        let size = meta.len();
        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let ext = subtitle_extension(&path);
        let bytes =
            fs::read(&path).map_err(|e| io_err("The subtitle file could not be read", e))?;
        let vtt_text = convert_subtitle_to_vtt_text(&ext, &bytes)?;
        let cache_dir = self.inner.paths.subtitle_cache_dir();
        fs::create_dir_all(&cache_dir)
            .map_err(|e| io_err("The subtitle cache could not be created", e))?;
        let cache_path = cache_dir.join(subtitle_cache_filename(&path, mtime_ms, size));
        let existed = cache_path.is_file();
        if !existed {
            let tmp = cache_path.with_extension("vtt.tmp");
            fs::write(&tmp, vtt_text.as_bytes())
                .map_err(|e| io_err("The subtitle cache could not be written", e))?;
            match fs::rename(&tmp, &cache_path) {
                Ok(()) => {}
                Err(_) => {
                    // Another worker may have created the final cache file first.
                    let _ = fs::remove_file(&tmp);
                }
            }
        }
        Ok(CachedSubtitle {
            resource_id,
            cache_path: cache_path.to_string_lossy().into_owned(),
            cached: existed,
        })
    }

    pub fn load_subtitle_track(&self, resource_id: i64) -> AppResult<SubtitleTrack> {
        let row = {
            let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
            let row = fetch_resource_row(&conn, resource_id)?;
            if row.kind != "subtitle" {
                return Err(AppError::new(
                    "not_subtitle",
                    "That resource is not a subtitle.",
                ));
            }
            row
        };
        let cached = self.convert_subtitle_to_vtt(resource_id)?;
        let vtt_text = fs::read_to_string(&cached.cache_path)
            .map_err(|e| io_err("The subtitle cache could not be read", e))?;
        let cues = parse_vtt(&vtt_text)?;
        let label = language_label(row.language.as_deref());
        Ok(SubtitleTrack {
            resource_id,
            language: row.language,
            label,
            cues,
        })
    }

    pub fn load_text_resource(&self, resource_id: i64) -> AppResult<TextDocument> {
        let row = {
            let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
            let row = fetch_resource_row(&conn, resource_id)?;
            if !matches!(row.kind.as_str(), "txt" | "markdown") {
                return Err(AppError::new(
                    "not_text",
                    "That resource is not a text or Markdown file.",
                ));
            }
            let course = fetch_course(&conn, row.course_id)?;
            (row, course.root_path)
        };
        let path = resolve_within(Path::new(&row.1), Path::new(&row.0.file_path))?;
        let bytes = fs::read(&path).map_err(|e| io_err("The text file could not be read", e))?;
        let truncated = bytes.len() > MAX_TEXT_RESOURCE_BYTES;
        let slice = if truncated {
            &bytes[..MAX_TEXT_RESOURCE_BYTES]
        } else {
            &bytes[..]
        };
        let text = decode_text(slice);
        Ok(TextDocument {
            resource_id,
            kind: row.0.kind.clone(),
            display_name: file_name_of(&row.0.file_path),
            text,
            truncated,
        })
    }

    pub fn open_pdf_document(&self, resource_id: i64) -> AppResult<PdfDocumentHandle> {
        let (row, root_path) = {
            let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
            let row = fetch_resource_row(&conn, resource_id)?;
            if row.kind != "pdf" {
                return Err(AppError::new("not_pdf", "That resource is not a PDF."));
            }
            let course = fetch_course(&conn, row.course_id)?;
            (row, course.root_path)
        };
        let path = resolve_within(Path::new(&root_path), Path::new(&row.file_path))?;
        let bytes = fs::read(&path).map_err(|e| io_err("The PDF file could not be read", e))?;
        let page_count = crate::pdf::page_count(&bytes)?;
        Ok(PdfDocumentHandle {
            resource_id,
            display_name: file_name_of(&row.file_path),
            page_count,
        })
    }

    pub fn render_pdf_page(
        &self,
        resource_id: i64,
        page_index: usize,
        scale: f32,
    ) -> AppResult<PdfPageImage> {
        let (row, root_path) = {
            let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
            let row = fetch_resource_row(&conn, resource_id)?;
            if row.kind != "pdf" {
                return Err(AppError::new("not_pdf", "That resource is not a PDF."));
            }
            let course = fetch_course(&conn, row.course_id)?;
            (row, course.root_path)
        };
        let path = resolve_within(Path::new(&root_path), Path::new(&row.file_path))?;
        let bytes = fs::read(&path).map_err(|e| io_err("The PDF file could not be read", e))?;
        crate::pdf::render_page(&bytes, page_index, scale)
    }

    pub fn clear_subtitle_cache(&self) -> AppResult<()> {
        let dir = self.inner.paths.subtitle_cache_dir();
        if dir.exists() {
            fs::remove_dir_all(&dir)
                .map_err(|e| io_err("The subtitle cache could not be cleared", e))?;
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // Notes & bookmarks
    // ------------------------------------------------------------------

    pub fn create_note(
        &self,
        video_id: i64,
        timestamp_sec: Option<f64>,
        content_html: &str,
        content_text: &str,
        title: Option<&str>,
    ) -> AppResult<Note> {
        let timestamp = sanitize_timestamp(timestamp_sec);
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let video = fetch_video(&conn, video_id)?;
        let safe_html = sanitize_note_html(content_html);
        let safe_text = if content_text.trim().is_empty() {
            crate::security::strip_html(&safe_html)
        } else {
            content_text.to_string()
        };
        let now = now_utc();
        conn.execute(
            "INSERT INTO notes (course_id, chapter_id, video_id, timestamp_sec, title, content_html, content_text, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                video.course_id,
                video.chapter_id,
                video_id,
                timestamp,
                title.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()),
                safe_html,
                safe_text,
                now
            ],
        )?;
        let id = conn.last_insert_rowid();
        fetch_note(&conn, id)
    }

    pub fn update_note(&self, note_id: i64, patch: NotePatch) -> AppResult<Note> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let existing = fetch_note(&conn, note_id)?;
        let title = match patch.title {
            Some(value) => value
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty()),
            None => existing.title,
        };
        let content_html = match patch.content_html {
            Some(html) => sanitize_note_html(&html),
            None => existing.content_html,
        };
        let content_text = match patch.content_text {
            Some(text) if !text.trim().is_empty() => text,
            Some(_) => crate::security::strip_html(&content_html),
            None => existing.content_text,
        };
        let timestamp_sec = match patch.timestamp_sec {
            Some(value) => sanitize_timestamp(value),
            None => existing.timestamp_sec,
        };
        let now = now_utc();
        conn.execute(
            "UPDATE notes SET title = ?1, content_html = ?2, content_text = ?3, timestamp_sec = ?4, updated_at = ?5 WHERE id = ?6",
            params![title, content_html, content_text, timestamp_sec, now, note_id],
        )?;
        fetch_note(&conn, note_id)
    }

    pub fn delete_note(&self, note_id: i64) -> AppResult<()> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let changed = conn.execute("DELETE FROM notes WHERE id = ?1", [note_id])?;
        if changed == 0 {
            return Err(AppError::new(
                "note_not_found",
                "The note could not be found.",
            ));
        }
        Ok(())
    }

    pub fn list_notes(&self, filter: Option<NoteFilter>) -> AppResult<Vec<Note>> {
        let filter = filter.unwrap_or_default();
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let mut sql = format!(
            "SELECT {NOTE_COLUMNS_ALIASED} FROM notes n
             JOIN videos v ON v.id = n.video_id
             WHERE 1 = 1"
        );
        let mut values: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(course_id) = filter.course_id {
            sql.push_str(" AND n.course_id = ?");
            values.push(course_id.into());
        }
        if let Some(chapter_id) = filter.chapter_id {
            sql.push_str(" AND n.chapter_id = ?");
            values.push(chapter_id.into());
        }
        if let Some(video_id) = filter.video_id {
            sql.push_str(" AND n.video_id = ?");
            values.push(video_id.into());
        }
        sql.push_str(" ORDER BY v.course_id ASC, v.chapter_id ASC, v.sort_index ASC, v.id ASC, n.timestamp_sec ASC, n.id ASC");
        let mut stmt = conn.prepare(&sql)?;
        let mut notes: Vec<Note> = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), note_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(query) = filter.query.filter(|q| !q.trim().is_empty()) {
            let q = query.to_lowercase();
            notes.retain(|n| {
                n.content_text.to_lowercase().contains(&q)
                    || n.title
                        .as_deref()
                        .map(|t| t.to_lowercase().contains(&q))
                        .unwrap_or(false)
            });
        }
        Ok(notes)
    }

    pub fn create_bookmark(
        &self,
        video_id: i64,
        timestamp_sec: f64,
        label: Option<&str>,
    ) -> AppResult<Bookmark> {
        let timestamp = sanitize_timestamp(Some(timestamp_sec))
            .ok_or_else(|| AppError::new("invalid_timestamp", "The timestamp is not valid."))?;
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        fetch_video(&conn, video_id)?;
        conn.execute(
            "INSERT INTO bookmarks (video_id, timestamp_sec, label, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                video_id,
                timestamp,
                label.map(|l| l.trim().to_string()).filter(|l| !l.is_empty()),
                now_utc()
            ],
        )?;
        let id = conn.last_insert_rowid();
        Ok(Bookmark {
            id,
            video_id,
            timestamp_sec: timestamp,
            label: label
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty()),
            created_at: now_utc(),
        })
    }

    pub fn delete_bookmark(&self, bookmark_id: i64) -> AppResult<()> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let changed = conn.execute("DELETE FROM bookmarks WHERE id = ?1", [bookmark_id])?;
        if changed == 0 {
            return Err(AppError::new(
                "bookmark_not_found",
                "The bookmark could not be found.",
            ));
        }
        Ok(())
    }

    pub fn list_bookmarks(&self, video_id: i64) -> AppResult<Vec<Bookmark>> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let mut stmt = conn.prepare(
            "SELECT id, video_id, timestamp_sec, label, created_at FROM bookmarks
             WHERE video_id = ?1 ORDER BY timestamp_sec ASC, id ASC",
        )?;
        let rows = stmt
            .query_map([video_id], |row| {
                Ok(Bookmark {
                    id: row.get(0)?,
                    video_id: row.get(1)?,
                    timestamp_sec: row.get(2)?,
                    label: row.get(3)?,
                    created_at: row.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    // ------------------------------------------------------------------
    // Statistics
    // ------------------------------------------------------------------

    pub fn get_stats(&self, range: StatsRange) -> AppResult<StatsResponse> {
        let anchor = match range.anchor_date.as_deref() {
            Some(value) => parse_date_key(value)
                .ok_or_else(|| AppError::new("invalid_date", "The anchor date is not valid."))?,
            None => {
                parse_date_key(&today_local_date_key()).unwrap_or_else(|| Local::now().date_naive())
            }
        };
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let mut stmt =
            conn.prepare("SELECT date_key, duration_sec, course_id FROM watch_sessions")?;
        let sessions: Vec<(String, f64, i64)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;

        let mut by_date: BTreeMap<String, f64> = BTreeMap::new();
        let mut total = 0.0;
        let mut by_course_map: HashMap<i64, f64> = HashMap::new();
        for (date_key, duration, course_id) in &sessions {
            let duration = duration.max(0.0);
            *by_date.entry(date_key.clone()).or_insert(0.0) += duration;
            total += duration;
            *by_course_map.entry(*course_id).or_insert(0.0) += duration;
        }

        let this_week = week_sum(&by_date, anchor);
        let this_month = month_sum(&by_date, anchor);

        let (prev_start, prev_end, cur_start, cur_end) =
            previous_period_range(anchor, range.granularity);
        let current_period: f64 = sum_date_range(&by_date, cur_start, cur_end);
        let previous_period: f64 = sum_date_range(&by_date, prev_start, prev_end);
        let comparison_pct = if previous_period > 0.0 {
            Some((current_period - previous_period) / previous_period * 100.0)
        } else {
            None
        };

        let streak = current_streak(&by_date, anchor);

        let series = match range.granularity {
            StatsGranularity::Daily => (0..30)
                .rev()
                .map(|offset| {
                    let date = anchor - ChronoDuration::days(offset);
                    let key = date.format("%Y-%m-%d").to_string();
                    StatsPoint {
                        seconds: by_date.get(&key).copied().unwrap_or(0.0),
                        date_key: key,
                    }
                })
                .collect(),
            StatsGranularity::Weekly => {
                let current_week = monday_of_week(anchor);
                (0..12)
                    .rev()
                    .map(|offset| {
                        let start = current_week - ChronoDuration::days(offset * 7);
                        let end = start + ChronoDuration::days(6);
                        StatsPoint {
                            date_key: start.format("%Y-%m-%d").to_string(),
                            seconds: sum_date_range(&by_date, start, end),
                        }
                    })
                    .collect()
            }
            StatsGranularity::Monthly => {
                let mut months = Vec::new();
                for offset in (0..12).rev() {
                    let (year, month) = add_months(anchor.year(), anchor.month() as i32, -offset);
                    let start = NaiveDate::from_ymd_opt(year, month as u32, 1).unwrap_or(anchor);
                    let next = if month == 12 {
                        NaiveDate::from_ymd_opt(year + 1, 1, 1)
                    } else {
                        NaiveDate::from_ymd_opt(year, month as u32 + 1, 1)
                    }
                    .unwrap_or(start);
                    let end = next - ChronoDuration::days(1);
                    months.push(StatsPoint {
                        date_key: start.format("%Y-%m").to_string(),
                        seconds: sum_date_range(&by_date, start, end),
                    });
                }
                months
            }
            StatsGranularity::Yearly => {
                let mut years: BTreeSet<i32> = BTreeSet::new();
                for key in by_date.keys() {
                    if let Some(date) = parse_date_key(key) {
                        years.insert(date.year());
                    }
                }
                years
                    .into_iter()
                    .map(|year| {
                        let start = NaiveDate::from_ymd_opt(year, 1, 1).unwrap();
                        let end = NaiveDate::from_ymd_opt(year, 12, 31).unwrap();
                        StatsPoint {
                            date_key: year.to_string(),
                            seconds: sum_date_range(&by_date, start, end),
                        }
                    })
                    .collect()
            }
        };

        let mut by_course = Vec::new();
        for (course_id, seconds) in &by_course_map {
            let title: Option<String> = conn
                .query_row(
                    "SELECT title FROM courses WHERE id = ?1",
                    [*course_id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(title) = title {
                by_course.push(CourseWatchStat {
                    course_id: *course_id,
                    title,
                    seconds: *seconds,
                });
            }
        }
        by_course.sort_by(|a, b| {
            b.seconds
                .partial_cmp(&a.seconds)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut course_progress = Vec::new();
        let mut cstmt = conn.prepare("SELECT id, title FROM courses")?;
        let courses: Vec<(i64, String)> = cstmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        for (course_id, title) in courses {
            let totals = course_totals(&conn, course_id)?;
            let total_sec = if totals.unknown_duration_count == 0 {
                Some(totals.duration_sec)
            } else {
                None
            };
            course_progress.push(CourseProgressStat {
                course_id,
                title,
                progress_pct: totals.progress_pct(),
                watched_sec: totals.watched_sec,
                total_sec,
            });
        }
        course_progress.sort_by_key(|a| a.title.to_lowercase());

        Ok(StatsResponse {
            total_watch_sec: total,
            this_week_sec: this_week,
            this_month_sec: this_month,
            current_streak_days: streak,
            comparison_pct,
            series,
            by_course,
            course_progress,
        })
    }

    pub fn get_continue_watching(&self) -> AppResult<Vec<ContinueWatchingItem>> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {VIDEO_COLUMNS} FROM videos
             WHERE completed = 0 AND last_position_sec > 0
             ORDER BY last_watched_at DESC, id DESC LIMIT 5"
        ))?;
        let videos: Vec<Video> = stmt
            .query_map([], video_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        let mut items = Vec::new();
        for v in videos {
            let course_title: Option<String> = conn
                .query_row(
                    "SELECT title FROM courses WHERE id = ?1",
                    [v.course_id],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(course_title) = course_title else {
                continue;
            };
            let chapter_title: Option<String> = match v.chapter_id {
                Some(id) => conn
                    .query_row("SELECT title FROM chapters WHERE id = ?1", [id], |r| {
                        r.get(0)
                    })
                    .optional()?,
                None => None,
            };
            let progress_pct = progress_pct(v.watched_sec, v.duration_sec);
            items.push(ContinueWatchingItem {
                video_id: v.id,
                title: v.title,
                course_id: v.course_id,
                course_title,
                chapter_title,
                last_position_sec: v.last_position_sec,
                duration_sec: v.duration_sec,
                progress_pct,
                last_watched_at: v.last_watched_at,
            });
        }
        Ok(items)
    }

    // ------------------------------------------------------------------
    // Settings, backup/restore, export
    // ------------------------------------------------------------------

    pub fn get_settings(&self) -> AppResult<AppSettings> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        get_settings_with(&conn, &self.inner.paths)
    }

    pub fn set_setting(&self, key: &str, value_json: &str) -> AppResult<AppSettings> {
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        let value: serde_json::Value =
            serde_json::from_str(value_json).map_err(format_json_error)?;
        let canonical = match key {
            "theme" => {
                let theme = value.as_str().ok_or_else(|| {
                    AppError::new("invalid_setting", "The theme value is not valid.")
                })?;
                if !matches!(theme, "dark" | "light" | "system") {
                    return Err(AppError::new(
                        "invalid_setting",
                        "The theme value is not valid.",
                    ));
                }
                serde_json::Value::String(theme.to_string())
            }
            "shortcuts" => validate_shortcuts(&value)?,
            "window_state" => {
                let state: WindowState = serde_json::from_value(value).map_err(|_| {
                    AppError::new("invalid_setting", "The window state is not valid.")
                })?;
                if !state.width.is_finite()
                    || !state.height.is_finite()
                    || state.width < 400.0
                    || state.height < 300.0
                {
                    return Err(AppError::new(
                        "invalid_setting",
                        "The window state is not valid.",
                    ));
                }
                serde_json::to_value(WindowState {
                    width: state.width.clamp(400.0, 10000.0),
                    height: state.height.clamp(300.0, 10000.0),
                    x: state.x.filter(|v| v.is_finite()),
                    y: state.y.filter(|v| v.is_finite()),
                    maximized: state.maximized,
                    sidebar_minimized: state.sidebar_minimized,
                })
                .map_err(format_json_error)?
            }
            "locale" | "close_confirmation" | "db_path" => {
                return Err(AppError::new(
                    "read_only_setting",
                    "That setting cannot be changed.",
                ));
            }
            _ => return Err(AppError::new("unknown_setting", "Unknown setting.")),
        };
        let encoded = serde_json::to_string(&canonical).map_err(format_json_error)?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, encoded],
        )?;
        get_settings_with(&conn, &self.inner.paths)
    }

    pub fn backup_database(&self, destination: &Path) -> AppResult<()> {
        let (roots, source_path) = {
            let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
            let roots = all_course_roots(&conn)?;
            (roots, self.inner.paths.db_path())
        };
        if destination.exists() && destination.is_dir() {
            return Err(AppError::new(
                "invalid_destination",
                "Choose a file path for the backup.",
            ));
        }
        let destination = resolve_destination_outside_roots(&roots, destination)?;
        let parent = destination.parent().ok_or_else(|| {
            AppError::new("invalid_destination", "Choose a file path for the backup.")
        })?;
        if !parent.is_dir() {
            return Err(AppError::new(
                "invalid_destination",
                "The backup folder does not exist.",
            ));
        }
        let tmp = parent.join(format!(
            ".{}.tmp",
            destination
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("co-learn.db")
        ));
        let _ = fs::remove_file(&tmp);
        let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
        {
            let mut dst = Connection::open(&tmp).map_err(db_err)?;
            let backup = rusqlite::backup::Backup::new(&conn, &mut dst).map_err(db_err)?;
            backup
                .run_to_completion(500, std::time::Duration::from_millis(0), None)
                .map_err(db_err)?;
        }
        drop(conn);
        if destination.exists() {
            fs::remove_file(&destination)
                .map_err(|e| io_err("The previous backup could not be replaced", e))?;
        }
        let _ = &source_path;
        fs::rename(&tmp, &destination).map_err(|e| io_err("The backup could not be written", e))?;
        Ok(())
    }

    pub fn restore_database(&self, source: &Path) -> AppResult<()> {
        validate_restore_source(source)?;
        let staging = self.inner.paths.restore_staging_path();
        let tmp = staging.with_extension("restore.tmp");
        fs::copy(source, &tmp).map_err(|e| io_err("The database backup could not be copied", e))?;
        fs::rename(&tmp, &staging)
            .map_err(|e| io_err("The database backup could not be staged", e))?;
        Ok(())
    }

    pub fn export_notes(
        &self,
        course_id: i64,
        format: ExportFormat,
        destination: &Path,
    ) -> AppResult<ExportResult> {
        let (roots, conn_notes, course_title, chapter_titles, video_titles) = {
            let conn = self.inner.conn.lock().map_err(|_| lock_err())?;
            let course = fetch_course(&conn, course_id)?;
            let roots = all_course_roots(&conn)?;
            let mut stmt = conn.prepare(&format!(
                "SELECT {NOTE_COLUMNS_ALIASED} FROM notes n
                 JOIN videos v ON v.id = n.video_id
                 WHERE n.course_id = ?1
                 ORDER BY v.chapter_id ASC, v.sort_index ASC, v.id ASC, n.timestamp_sec ASC, n.id ASC"
            ))?;
            let notes: Vec<Note> = stmt
                .query_map([course_id], note_from_row)?
                .collect::<Result<Vec<_>, _>>()?;
            let mut chapter_titles: HashMap<i64, String> = HashMap::new();
            {
                let mut cs = conn.prepare("SELECT id, title FROM chapters WHERE course_id = ?1")?;
                let rows = cs.query_map([course_id], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })?;
                for row in rows {
                    let (id, title) = row?;
                    chapter_titles.insert(id, title);
                }
            }
            let mut video_titles: HashMap<i64, (String, i64, Option<i64>)> = HashMap::new();
            {
                let mut vs = conn.prepare(
                    "SELECT id, title, sort_index, chapter_id FROM videos WHERE course_id = ?1",
                )?;
                let rows = vs.query_map([course_id], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        (
                            r.get::<_, String>(1)?,
                            r.get::<_, i64>(2)?,
                            r.get::<_, Option<i64>>(3)?,
                        ),
                    ))
                })?;
                for row in rows {
                    let (id, value) = row?;
                    video_titles.insert(id, value);
                }
            }
            (
                roots,
                notes,
                course.title.clone(),
                chapter_titles,
                video_titles,
            )
        };
        let destination = resolve_destination_outside_roots(&roots, destination)?;
        let parent = destination.parent().ok_or_else(|| {
            AppError::new("invalid_destination", "Choose a file path for the export.")
        })?;
        if !parent.is_dir() {
            return Err(AppError::new(
                "invalid_destination",
                "The export folder does not exist.",
            ));
        }
        let note_count = conn_notes.len();
        let content = match format {
            ExportFormat::Md => {
                let mut out = String::new();
                out.push_str(&format!("# {}\n\n", course_title));
                let mut current_chapter: Option<i64> = None;
                let mut current_video: Option<i64> = None;
                for note in &conn_notes {
                    let (video_title, _sort, chapter_id) = video_titles
                        .get(&note.video_id)
                        .cloned()
                        .unwrap_or_else(|| (format!("Video {}", note.video_id), 0, None));
                    if current_chapter != chapter_id {
                        let chapter_title = chapter_id
                            .and_then(|id| chapter_titles.get(&id).cloned())
                            .unwrap_or_else(|| "Uncategorized".to_string());
                        out.push_str(&format!("## {chapter_title}\n\n"));
                        current_chapter = chapter_id;
                        current_video = None;
                    }
                    if current_video != Some(note.video_id) {
                        out.push_str(&format!("### {video_title}\n\n"));
                        current_video = Some(note.video_id);
                    }
                    let stamp = note
                        .timestamp_sec
                        .map(crate::format::format_clock_hms)
                        .unwrap_or_else(|| "00:00:00".to_string());
                    if let Some(title) = note.title.as_deref().filter(|t| !t.is_empty()) {
                        out.push_str(&format!("#### [{stamp}] {title}\n\n"));
                    } else {
                        out.push_str(&format!("#### [{stamp}]\n\n"));
                    }
                    out.push_str(note.content_text.trim());
                    out.push_str("\n\n");
                }
                out
            }
            ExportFormat::Json => {
                let items: Vec<serde_json::Value> = conn_notes
                    .iter()
                    .map(|note| {
                        let (video_title, _, chapter_id) = video_titles
                            .get(&note.video_id)
                            .cloned()
                            .unwrap_or_else(|| (format!("Video {}", note.video_id), 0, None));
                        serde_json::json!({
                            "id": note.id,
                            "video_id": note.video_id,
                            "video_title": video_title,
                            "chapter_id": chapter_id,
                            "chapter_title": chapter_id.and_then(|id| chapter_titles.get(&id).cloned()),
                            "timestamp_sec": note.timestamp_sec,
                            "title": note.title,
                            "content_html": note.content_html,
                            "content_text": note.content_text,
                            "created_at": note.created_at,
                            "updated_at": note.updated_at,
                        })
                    })
                    .collect();
                serde_json::to_string_pretty(&serde_json::json!({
                    "course": { "id": course_id, "title": course_title },
                    "notes": items,
                }))
                .map_err(format_json_error)?
            }
        };
        let tmp = parent.join(format!(
            ".{}.tmp",
            destination
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("notes")
        ));
        let mut file = fs::File::create(&tmp)
            .map_err(|e| io_err("The export file could not be written", e))?;
        file.write_all(content.as_bytes())
            .map_err(|e| io_err("The export file could not be written", e))?;
        file.sync_all().ok();
        drop(file);
        if destination.exists() {
            let _ = fs::remove_file(&destination);
        }
        fs::rename(&tmp, &destination)
            .map_err(|e| io_err("The export file could not be written", e))?;
        Ok(ExportResult {
            destination_path: destination.to_string_lossy().into_owned(),
            note_count,
        })
    }
}

// --------------------------------------------------------------------------
// Helper functions
// --------------------------------------------------------------------------

fn cleanup_stale_sessions_with(conn: &Connection) -> AppResult<()> {
    let mut stmt = conn.prepare(
        "SELECT id, started_at, duration_sec FROM watch_sessions WHERE ended_at IS NULL",
    )?;
    let rows: Vec<(i64, String, f64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    let now = Utc::now();
    for (id, started_at, duration_sec) in rows {
        if let Ok(started) = DateTime::parse_from_rfc3339(&started_at) {
            let started_utc = started.with_timezone(&Utc);
            if started_utc + ChronoDuration::seconds(duration_sec.max(0.0) as i64)
                < now - ChronoDuration::minutes(10)
                || started_utc < now - ChronoDuration::minutes(10)
            {
                let end = started_utc
                    + ChronoDuration::milliseconds((duration_sec.max(0.0) * 1000.0) as i64);
                conn.execute(
                    "UPDATE watch_sessions SET ended_at = ?1 WHERE id = ?2",
                    params![end.to_rfc3339_opts(SecondsFormat::Millis, true), id],
                )?;
            }
        }
    }
    Ok(())
}

fn find_course_by_root(conn: &Connection, root_path: &str) -> AppResult<Option<Course>> {
    conn.query_row(
        &format!("SELECT {COURSE_COLUMNS} FROM courses WHERE root_path = ?1"),
        [root_path],
        course_from_row,
    )
    .optional()
    .map_err(Into::into)
}

fn sanitize_timestamp(value: Option<f64>) -> Option<f64> {
    value
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| (v * 1000.0).round() / 1000.0)
}

fn chapter_key(folder_path: Option<&str>) -> String {
    match folder_path {
        None => "\u{0}virtual".to_string(),
        Some(p) => p.replace('\\', "/").to_lowercase(),
    }
}

fn build_preview(
    conn: &Connection,
    scanned: &ScannedCourse,
    existing: Option<&Course>,
) -> AppResult<CourseScanPreview> {
    let existing_chapter_durations: HashMap<String, i64> = if let Some(course) = existing {
        let mut stmt =
            conn.prepare("SELECT folder_path, duration_sec FROM chapters WHERE course_id = ?1")?;
        let rows = stmt.query_map([course.id], |r| {
            Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (folder, duration) = row?;
            map.insert(chapter_key(folder.as_deref()), duration);
        }
        map
    } else {
        HashMap::new()
    };
    let existing_video_durations: HashMap<String, Option<f64>> = if let Some(course) = existing {
        let mut stmt =
            conn.prepare("SELECT file_path, duration_sec FROM videos WHERE course_id = ?1")?;
        let rows = stmt.query_map([course.id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<f64>>(1)?))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (path, duration) = row?;
            map.insert(path, duration);
        }
        map
    } else {
        HashMap::new()
    };

    let mut video_count = 0usize;
    let mut resource_count = 0usize;
    let mut total_duration = 0.0;
    let mut unknown_duration_count = 0usize;
    let mut chapters = Vec::new();
    for chapter in &scanned.chapters {
        let key = chapter_key(chapter.folder_path.as_deref());
        let chapter_duration = existing_chapter_durations.get(&key).copied().unwrap_or(0);
        let mut videos = Vec::new();
        for video in &chapter.videos {
            video_count += 1;
            resource_count += video.resources.len();
            if let Some(duration) = existing_video_durations
                .get(&video.file_path)
                .copied()
                .flatten()
            {
                if duration > 0.0 {
                    total_duration += duration;
                } else {
                    unknown_duration_count += 1;
                }
            } else {
                unknown_duration_count += 1;
            }
            videos.push(VideoPreview {
                title: video.title.clone(),
                file_path: video.file_path.clone(),
                file_name: video.file_name.clone(),
                extension: video.extension.clone(),
                sort_index: video.sort_index,
                resources: video
                    .resources
                    .iter()
                    .map(|r| ResourcePreview {
                        kind: r.kind.clone(),
                        file_path: r.file_path.clone(),
                        display_name: r.display_name.clone(),
                        language: r.language.clone(),
                        is_primary: r.is_primary,
                    })
                    .collect(),
                nested_ignored: false,
            });
        }
        chapters.push(ChapterPreview {
            title: chapter.title.clone(),
            folder_path: chapter.folder_path.clone(),
            sort_index: chapter.sort_index,
            duration_sec: chapter_duration,
            videos,
        });
    }
    let diff = match existing {
        Some(course) => Some(compute_scan_diff(conn, course.id, scanned)?),
        None => None,
    };
    Ok(CourseScanPreview {
        root_path: scanned.root_path.clone(),
        title: existing
            .map(|c| c.title.clone())
            .unwrap_or_else(|| scanned.title.clone()),
        description: existing
            .map(|c| c.description.clone())
            .unwrap_or_else(|| scanned.description.clone()),
        cover_path: existing
            .map(|c| c.cover_path.clone())
            .unwrap_or_else(|| scanned.cover_path.clone()),
        chapter_count: scanned.chapters.len(),
        video_count,
        resource_count,
        total_duration_sec: total_duration,
        unknown_duration_count,
        chapters,
        warnings: scanned.warnings.clone(),
        already_registered: existing.is_some(),
        course_id: existing.map(|c| c.id),
        diff,
    })
}

fn compute_scan_diff(
    conn: &Connection,
    course_id: i64,
    scanned: &ScannedCourse,
) -> AppResult<ScanDiffCounts> {
    let mut existing_chapters: HashMap<String, i64> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT id, folder_path FROM chapters WHERE course_id = ?1")?;
        let rows = stmt.query_map([course_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
        })?;
        for row in rows {
            let (id, folder) = row?;
            existing_chapters.insert(chapter_key(folder.as_deref()), id);
        }
    }
    let existing_videos: HashSet<String> = {
        let mut stmt = conn.prepare("SELECT file_path FROM videos WHERE course_id = ?1")?;
        let rows = stmt.query_map([course_id], |r| r.get::<_, String>(0))?;
        let mut set = HashSet::new();
        for row in rows {
            set.insert(row?);
        }
        set
    };
    let existing_resources: HashSet<(String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT v.file_path, r.file_path FROM resources r JOIN videos v ON v.id = r.video_id WHERE r.course_id = ?1",
        )?;
        let rows = stmt.query_map([course_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut set = HashSet::new();
        for row in rows {
            set.insert(row?);
        }
        set
    };
    let scanned_chapter_keys: HashSet<String> = scanned
        .chapters
        .iter()
        .map(|c| chapter_key(c.folder_path.as_deref()))
        .collect();
    let mut scanned_videos: HashSet<String> = HashSet::new();
    let mut scanned_resources: HashSet<(String, String)> = HashSet::new();
    for chapter in &scanned.chapters {
        for video in &chapter.videos {
            scanned_videos.insert(video.file_path.clone());
            for resource in &video.resources {
                scanned_resources.insert((video.file_path.clone(), resource.file_path.clone()));
            }
        }
    }
    let existing_chapter_key_set: HashSet<String> = existing_chapters.keys().cloned().collect();
    let added_chapters = scanned_chapter_keys
        .difference(&existing_chapter_key_set)
        .count();
    let removed_chapters = existing_chapters
        .keys()
        .filter(|k| !scanned_chapter_keys.contains(*k))
        .count();
    let added_videos = scanned_videos.difference(&existing_videos).count();
    let removed_videos = existing_videos.difference(&scanned_videos).count();
    let added_resources = scanned_resources.difference(&existing_resources).count();
    let removed_resources = existing_resources.difference(&scanned_resources).count();
    Ok(ScanDiffCounts {
        added_videos,
        removed_videos,
        added_chapters,
        removed_chapters,
        added_resources,
        removed_resources,
        added: added_chapters + added_videos + added_resources,
        removed: removed_chapters + removed_videos + removed_resources,
    })
}

fn insert_scan_tree(
    tx: &Transaction<'_>,
    course_id: i64,
    scanned: &ScannedCourse,
    now: &str,
) -> AppResult<()> {
    for chapter in &scanned.chapters {
        tx.execute(
            "INSERT INTO chapters (course_id, title, folder_path, sort_index, duration_sec)
             VALUES (?1, ?2, ?3, ?4, 0)",
            params![
                course_id,
                chapter.title,
                chapter.folder_path,
                chapter.sort_index
            ],
        )?;
        let chapter_id = tx.last_insert_rowid();
        for video in &chapter.videos {
            tx.execute(
                "INSERT INTO videos (course_id, chapter_id, title, file_path, file_name, extension, sort_index)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    course_id,
                    chapter_id,
                    video.title,
                    video.file_path,
                    video.file_name,
                    video.extension,
                    video.sort_index
                ],
            )?;
            let video_id = tx.last_insert_rowid();
            insert_resources(tx, course_id, video_id, &video.resources, now)?;
        }
    }
    Ok(())
}

fn insert_resources(
    tx: &Transaction<'_>,
    course_id: i64,
    video_id: i64,
    resources: &[crate::scanner::ScannedResource],
    now: &str,
) -> AppResult<()> {
    for resource in resources {
        tx.execute(
            "INSERT INTO resources (course_id, video_id, kind, file_path, language, is_primary, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(video_id, file_path) DO UPDATE SET
               kind = excluded.kind, language = excluded.language, is_primary = excluded.is_primary",
            params![
                course_id,
                video_id,
                resource.kind,
                resource.file_path,
                resource.language,
                if resource.is_primary { 1 } else { 0 },
                now
            ],
        )?;
    }
    Ok(())
}

fn reconcile_course(
    tx: &Transaction<'_>,
    course_id: i64,
    scanned: &ScannedCourse,
    now: &str,
) -> AppResult<()> {
    // Update course metadata when a dataset is present.
    if scanned.has_dataset {
        tx.execute(
            "UPDATE courses SET title = ?1, description = ?2, updated_at = ?3 WHERE id = ?4",
            params![scanned.title, scanned.description, now, course_id],
        )?;
    } else {
        tx.execute(
            "UPDATE courses SET updated_at = ?1 WHERE id = ?2",
            params![now, course_id],
        )?;
    }
    if scanned.cover_path.is_some() {
        tx.execute(
            "UPDATE courses SET cover_path = ?1 WHERE id = ?2",
            params![scanned.cover_path, course_id],
        )?;
    }

    // Snapshot existing chapters and videos.
    let mut existing_chapters: HashMap<String, (i64, Option<String>)> = HashMap::new();
    {
        let mut stmt = tx.prepare("SELECT id, folder_path FROM chapters WHERE course_id = ?1")?;
        let rows = stmt.query_map([course_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
        })?;
        for row in rows {
            let (id, folder) = row?;
            existing_chapters.insert(chapter_key(folder.as_deref()), (id, folder));
        }
    }
    let existing_video_paths: HashSet<String> = {
        let mut stmt = tx.prepare("SELECT file_path FROM videos WHERE course_id = ?1")?;
        let rows = stmt.query_map([course_id], |r| r.get::<_, String>(0))?;
        let mut set = HashSet::new();
        for row in rows {
            set.insert(row?);
        }
        set
    };
    let mut scanned_video_paths: HashSet<String> = HashSet::new();
    for chapter in &scanned.chapters {
        for video in &chapter.videos {
            scanned_video_paths.insert(video.file_path.clone());
        }
    }
    // Delete removed videos first (cascades notes/bookmarks/resources/sessions).
    for path in existing_video_paths.difference(&scanned_video_paths) {
        tx.execute(
            "DELETE FROM videos WHERE course_id = ?1 AND file_path = ?2",
            params![course_id, path],
        )?;
    }

    let mut scanned_chapter_keys = HashSet::new();
    for chapter in &scanned.chapters {
        let key = chapter_key(chapter.folder_path.as_deref());
        scanned_chapter_keys.insert(key.clone());
        let chapter_id = if let Some((id, existing_folder)) = existing_chapters.get(&key) {
            tx.execute(
                "UPDATE chapters SET title = ?1, folder_path = ?2, sort_index = ?3 WHERE id = ?4",
                params![chapter.title, existing_folder, chapter.sort_index, id],
            )?;
            *id
        } else {
            tx.execute(
                "INSERT INTO chapters (course_id, title, folder_path, sort_index, duration_sec)
                 VALUES (?1, ?2, ?3, ?4, 0)",
                params![
                    course_id,
                    chapter.title,
                    chapter.folder_path,
                    chapter.sort_index
                ],
            )?;
            tx.last_insert_rowid()
        };
        for video in &chapter.videos {
            let existing_id: Option<i64> = tx
                .query_row(
                    "SELECT id FROM videos WHERE course_id = ?1 AND file_path = ?2",
                    params![course_id, video.file_path],
                    |r| r.get(0),
                )
                .optional()?;
            let video_id = if let Some(id) = existing_id {
                tx.execute(
                    "UPDATE videos SET chapter_id = ?1, title = ?2, file_name = ?3, extension = ?4, sort_index = ?5 WHERE id = ?6",
                    params![chapter_id, video.title, video.file_name, video.extension, video.sort_index, id],
                )?;
                id
            } else {
                tx.execute(
                    "INSERT INTO videos (course_id, chapter_id, title, file_path, file_name, extension, sort_index)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        course_id,
                        chapter_id,
                        video.title,
                        video.file_path,
                        video.file_name,
                        video.extension,
                        video.sort_index
                    ],
                )?;
                tx.last_insert_rowid()
            };
            // Remove resources no longer matched to this video.
            let scanned_resource_paths: HashSet<&str> = video
                .resources
                .iter()
                .map(|r| r.file_path.as_str())
                .collect();
            let existing_resource_paths: Vec<String> = {
                let mut stmt = tx.prepare("SELECT file_path FROM resources WHERE video_id = ?1")?;
                let rows = stmt.query_map([video_id], |r| r.get::<_, String>(0))?;
                let mut vec = Vec::new();
                for row in rows {
                    vec.push(row?);
                }
                vec
            };
            for path in existing_resource_paths {
                if !scanned_resource_paths.contains(path.as_str()) {
                    tx.execute(
                        "DELETE FROM resources WHERE video_id = ?1 AND file_path = ?2",
                        params![video_id, path],
                    )?;
                }
            }
            insert_resources(tx, course_id, video_id, &video.resources, now)?;
        }
    }
    // Remove chapters no longer present; their videos were already deleted above.
    for (key, (id, _)) in &existing_chapters {
        if !scanned_chapter_keys.contains(key) {
            tx.execute("DELETE FROM chapters WHERE id = ?1", [id])?;
        }
    }
    // Recompute chapter durations.
    let chapter_ids: Vec<i64> = {
        let mut stmt = tx.prepare("SELECT id FROM chapters WHERE course_id = ?1")?;
        let rows = stmt.query_map([course_id], |r| r.get::<_, i64>(0))?;
        let mut vec = Vec::new();
        for row in rows {
            vec.push(row?);
        }
        vec
    };
    for id in chapter_ids {
        update_chapter_duration(tx, Some(id))?;
    }
    Ok(())
}

fn update_chapter_duration(conn: &Connection, chapter_id: Option<i64>) -> AppResult<()> {
    let Some(chapter_id) = chapter_id else {
        return Ok(());
    };
    conn.execute(
        "UPDATE chapters SET duration_sec = CAST(ROUND(COALESCE(
            (SELECT SUM(duration_sec) FROM videos WHERE chapter_id = ?1 AND duration_sec IS NOT NULL), 0
         )) AS INTEGER) WHERE id = ?1",
        [chapter_id],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Copy, Default)]
struct CourseTotals {
    video_count: usize,
    completed_count: usize,
    watched_sec: f64,
    duration_sec: f64,
    unknown_duration_count: usize,
}

impl CourseTotals {
    fn progress_pct(&self) -> i64 {
        if self.video_count == 0 {
            0
        } else {
            ((self.completed_count as f64 / self.video_count as f64) * 100.0).round() as i64
        }
    }

    fn time_progress_pct(&self) -> Option<i64> {
        if self.unknown_duration_count > 0 || self.duration_sec <= 0.0 {
            None
        } else {
            Some(
                ((self.watched_sec / self.duration_sec) * 100.0)
                    .clamp(0.0, 100.0)
                    .round() as i64,
            )
        }
    }
}

fn course_totals(conn: &Connection, course_id: i64) -> AppResult<CourseTotals> {
    let (video_count, completed_count, watched_sec, duration_sec, unknown): (
        i64,
        i64,
        f64,
        f64,
        i64,
    ) = conn.query_row(
        "SELECT COUNT(*),
                COALESCE(SUM(CASE WHEN completed = 1 THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(watched_sec), 0),
                COALESCE(SUM(duration_sec), 0),
                COALESCE(SUM(CASE WHEN duration_sec IS NULL THEN 1 ELSE 0 END), 0)
         FROM videos WHERE course_id = ?1",
        [course_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    Ok(CourseTotals {
        video_count: video_count as usize,
        completed_count: completed_count as usize,
        watched_sec,
        duration_sec,
        unknown_duration_count: unknown as usize,
    })
}

fn course_summary(conn: &Connection, course: &Course) -> AppResult<CourseSummary> {
    let totals = course_totals(conn, course.id)?;
    let last_watched: Option<(i64, String, f64, Option<String>)> = conn
        .query_row(
            "SELECT id, title, last_position_sec, last_watched_at FROM videos
             WHERE course_id = ?1 AND last_watched_at IS NOT NULL
             ORDER BY last_watched_at DESC, id DESC LIMIT 1",
            [course.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let last_watched_video =
        last_watched
            .as_ref()
            .map(|(id, title, position, _)| LastWatchedVideo {
                video_id: *id,
                title: title.clone(),
                position_sec: *position,
            });
    let last_watched_at = last_watched.as_ref().and_then(|(_, _, _, at)| at.clone());
    let total_duration_sec = if totals.unknown_duration_count == 0 {
        Some(totals.duration_sec)
    } else {
        None
    };
    Ok(CourseSummary {
        id: course.id,
        title: course.title.clone(),
        root_path: course.root_path.clone(),
        cover_available: course
            .cover_path
            .as_deref()
            .map(|p| Path::new(p).is_file())
            .unwrap_or(false),
        total_watched_sec: totals.watched_sec,
        total_duration_sec,
        remaining_sec: total_duration_sec.map(|d| (d - totals.watched_sec).max(0.0)),
        progress_pct: totals.progress_pct(),
        time_progress_pct: totals.time_progress_pct(),
        unknown_duration_count: totals.unknown_duration_count,
        video_count: totals.video_count,
        completed_count: totals.completed_count,
        last_opened_at: course.last_opened_at.clone(),
        last_watched_video,
        last_watched_at,
    })
}

fn video_progress_value(
    video_id: i64,
    position: f64,
    watched: f64,
    completed: bool,
    completed_at: Option<String>,
    duration: Option<f64>,
) -> VideoProgress {
    VideoProgress {
        video_id,
        last_position_sec: position,
        watched_sec: watched,
        completed,
        completed_at,
        progress_pct: progress_pct(watched, duration),
    }
}

fn progress_pct(watched: f64, duration: Option<f64>) -> i64 {
    match duration.filter(|d| *d > 0.0) {
        Some(duration) => ((watched / duration) * 100.0).clamp(0.0, 100.0).round() as i64,
        None => 0,
    }
}

fn record_watch_session(
    tx: &Transaction<'_>,
    video: &Video,
    now_dt: &DateTime<Utc>,
    delta: f64,
    position: f64,
) -> AppResult<()> {
    let now = now_dt.to_rfc3339_opts(SecondsFormat::Millis, true);
    let latest: Option<(i64, Option<String>)> = tx
        .query_row(
            "SELECT id, ended_at FROM watch_sessions WHERE video_id = ?1 ORDER BY id DESC LIMIT 1",
            [video.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((id, Some(ended_at))) = latest
        && let Ok(ended) = DateTime::parse_from_rfc3339(&ended_at)
    {
        let gap = now_dt.signed_duration_since(ended.with_timezone(&Utc));
        if gap.num_seconds() >= 0 && gap.num_seconds() <= 60 {
            tx.execute(
                "UPDATE watch_sessions SET ended_at = ?1, end_position_sec = ?2,
                     duration_sec = duration_sec + ?3 WHERE id = ?4",
                params![now, position, delta, id],
            )?;
            return Ok(());
        }
    }
    let started_dt = *now_dt - ChronoDuration::milliseconds((delta * 1000.0).round() as i64);
    let started_local: DateTime<Local> = started_dt.with_timezone(&Local);
    let date_key = date_key_local(&started_local);
    tx.execute(
        "INSERT INTO watch_sessions (course_id, video_id, started_at, ended_at, duration_sec, start_position_sec, end_position_sec, date_key)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            video.course_id,
            video.id,
            started_dt.to_rfc3339_opts(SecondsFormat::Millis, true),
            now,
            delta,
            (position - delta).max(0.0),
            position,
            date_key
        ],
    )?;
    Ok(())
}

fn week_sum(by_date: &BTreeMap<String, f64>, anchor: NaiveDate) -> f64 {
    let start = monday_of_week(anchor);
    let end = start + ChronoDuration::days(6);
    sum_date_range(by_date, start, end)
}

fn month_sum(by_date: &BTreeMap<String, f64>, anchor: NaiveDate) -> f64 {
    let start = NaiveDate::from_ymd_opt(anchor.year(), anchor.month(), 1).unwrap_or(anchor);
    let next = if anchor.month() == 12 {
        NaiveDate::from_ymd_opt(anchor.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(anchor.year(), anchor.month() + 1, 1)
    }
    .unwrap_or(anchor);
    let end = next - ChronoDuration::days(1);
    sum_date_range(by_date, start, end)
}

fn sum_date_range(by_date: &BTreeMap<String, f64>, start: NaiveDate, end: NaiveDate) -> f64 {
    by_date
        .iter()
        .filter_map(|(key, secs)| {
            let date = parse_date_key(key)?;
            (date >= start && date <= end).then_some(*secs)
        })
        .sum()
}

fn current_streak(by_date: &BTreeMap<String, f64>, anchor: NaiveDate) -> u32 {
    let has_day = |date: NaiveDate| {
        by_date
            .get(&date.format("%Y-%m-%d").to_string())
            .copied()
            .unwrap_or(0.0)
            > 0.0
    };
    let mut cursor = if has_day(anchor) {
        anchor
    } else if has_day(anchor - ChronoDuration::days(1)) {
        anchor - ChronoDuration::days(1)
    } else {
        return 0;
    };
    let mut streak = 0u32;
    while has_day(cursor) {
        streak += 1;
        cursor -= ChronoDuration::days(1);
    }
    streak
}

fn add_months(year: i32, month: i32, offset: i32) -> (i32, i32) {
    let total = year * 12 + (month - 1) + offset;
    let new_year = total.div_euclid(12);
    let new_month = total.rem_euclid(12) + 1;
    (new_year, new_month)
}

use chrono::Datelike;

fn all_course_roots(conn: &Connection) -> AppResult<Vec<PathBuf>> {
    let mut stmt = conn.prepare("SELECT root_path FROM courses")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut roots = Vec::new();
    for row in rows {
        roots.push(PathBuf::from(row?));
    }
    Ok(roots)
}

fn default_shortcuts() -> serde_json::Value {
    serde_json::json!({
        "play_pause": "Space",
        "seek_back": "ArrowLeft",
        "seek_forward": "ArrowRight",
        "volume_up": "ArrowUp",
        "volume_down": "ArrowDown",
        "mute": "M",
        "fullscreen": "F",
        "new_note": "N",
        "exit": "Escape",
        "save_note": "Ctrl+Enter"
    })
}

pub const SHORTCUT_ACTIONS: &[&str] = &[
    "play_pause",
    "seek_back",
    "seek_forward",
    "volume_up",
    "volume_down",
    "mute",
    "fullscreen",
    "new_note",
    "exit",
    "save_note",
];

fn validate_shortcuts(value: &serde_json::Value) -> AppResult<serde_json::Value> {
    let obj = value
        .as_object()
        .ok_or_else(|| AppError::new("invalid_setting", "Shortcuts must be an object."))?;
    let mut out = serde_json::Map::new();
    let mut seen_combos: HashSet<String> = HashSet::new();
    for (key, combo) in obj {
        if !SHORTCUT_ACTIONS.contains(&key.as_str()) {
            return Err(AppError::new(
                "invalid_setting",
                format!("Unknown shortcut action: {key}"),
            ));
        }
        let combo = combo
            .as_str()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AppError::new(
                    "invalid_setting",
                    "Shortcut keys must be non-empty strings.",
                )
            })?;
        let lower = combo.to_ascii_lowercase();
        if !seen_combos.insert(lower) {
            return Err(AppError::new(
                "invalid_setting",
                format!("Duplicate shortcut key: {combo}"),
            ));
        }
        out.insert(key.clone(), serde_json::Value::String(combo.to_string()));
    }
    let defaults = default_shortcuts();
    let defaults_obj = defaults.as_object().cloned().unwrap_or_default();
    for (key, default_value) in defaults_obj {
        out.entry(key).or_insert(default_value);
    }
    Ok(serde_json::Value::Object(out))
}

fn get_settings_with(conn: &Connection, paths: &AppPaths) -> AppResult<AppSettings> {
    let theme = get_setting_json(conn, "theme")?
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .filter(|t| matches!(t.as_str(), "dark" | "light" | "system"))
        .unwrap_or_else(|| "system".to_string());
    let shortcuts = match get_setting_json(conn, "shortcuts")? {
        Some(v) => validate_shortcuts(&v).unwrap_or_else(|_| default_shortcuts()),
        None => default_shortcuts(),
    };
    let window_state = match get_setting_json(conn, "window_state")? {
        Some(v) => serde_json::from_value::<WindowState>(v).unwrap_or_default(),
        None => WindowState::default(),
    };
    Ok(AppSettings {
        theme,
        shortcuts,
        locale: "en".to_string(),
        close_confirmation: true,
        db_path: paths.db_path().to_string_lossy().into_owned(),
        window_state,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

fn get_setting_json(conn: &Connection, key: &str) -> AppResult<Option<serde_json::Value>> {
    let raw: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()?;
    match raw {
        Some(text) => Ok(Some(
            serde_json::from_str(&text).unwrap_or(serde_json::Value::Null),
        )),
        None => Ok(None),
    }
}

fn validate_restore_source(source: &Path) -> AppResult<()> {
    if !source.is_file() {
        return Err(AppError::new(
            "restore_invalid",
            "The selected backup file could not be found.",
        ));
    }
    let conn = Connection::open_with_flags(source, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| {
            AppError::new(
                "restore_invalid",
                "The selected file is not a readable database.",
            )
        })?;
    let version: Option<i64> = conn
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|_| {
            AppError::new(
                "restore_invalid",
                "The selected file is not a Co Learn database.",
            )
        })?
        .flatten();
    let Some(version) = version else {
        return Err(AppError::new(
            "restore_invalid",
            "The selected file is not a Co Learn database.",
        ));
    };
    if version <= 0 || version > LATEST_SCHEMA_VERSION {
        return Err(AppError::new(
            "restore_invalid",
            "The selected database has an unsupported schema version.",
        ));
    }
    let check: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(|_| AppError::new("restore_invalid", "The selected database is damaged."))?;
    if !check.eq_ignore_ascii_case("ok") {
        return Err(AppError::new(
            "restore_invalid",
            "The selected database is damaged.",
        ));
    }
    let tables: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('courses','chapters','videos','notes')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if tables < 4 {
        return Err(AppError::new(
            "restore_invalid",
            "The selected file is not a Co Learn database.",
        ));
    }
    Ok(())
}

/// Checks for a staged restore file created by [`AppService::restore_database`] and swaps it in
/// before the database is opened. The previous database is preserved as `co-learn.db.bak`.
pub fn apply_pending_restore(paths: &AppPaths) -> AppResult<bool> {
    let staging = paths.restore_staging_path();
    if !staging.is_file() {
        return Ok(false);
    }
    let db_path = paths.db_path();
    if db_path.is_file() {
        // Preserve a consistent copy of the current DB with the online backup API.
        let source = Connection::open(&db_path).map_err(db_err)?;
        let backup_tmp = paths.data_dir.join("co-learn.db.bak.tmp");
        let _ = fs::remove_file(&backup_tmp);
        {
            let mut dst = Connection::open(&backup_tmp).map_err(db_err)?;
            let backup = rusqlite::backup::Backup::new(&source, &mut dst).map_err(db_err)?;
            backup
                .run_to_completion(500, std::time::Duration::from_millis(0), None)
                .map_err(db_err)?;
        }
        drop(source);
        let _ = fs::remove_file(paths.backup_path());
        fs::rename(&backup_tmp, paths.backup_path())
            .map_err(|e| io_err("The previous database could not be preserved", e))?;
    }
    let _ = fs::remove_file(db_path.with_extension("db-wal"));
    let _ = fs::remove_file(db_path.with_extension("db-shm"));
    fs::rename(&staging, &db_path).map_err(|e| io_err("The database could not be restored", e))?;
    Ok(true)
}

/// Relaunch the application after restoring a database.
pub fn restart_process() -> AppResult<()> {
    let exe =
        std::env::current_exe().map_err(|e| io_err("The application could not be restarted", e))?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::Command::new(exe)
        .args(args)
        .spawn()
        .map_err(|e| io_err("The application could not be restarted", e))?;
    std::process::exit(0);
}

#[allow(dead_code)]
fn _unused_helpers() {
    let _ = is_video_extension;
    let _ = week_bucket_key;
}
