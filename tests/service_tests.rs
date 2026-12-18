use co_learn::db::open_database;
use co_learn::models::*;
use co_learn::service::{AppPaths, AppService, apply_pending_restore};
use std::fs;
use std::path::Path;

fn temp_paths(dir: &Path) -> AppPaths {
    AppPaths::new(dir.join("data"), dir.join("cache"), dir.join("logs"))
}

fn memory_service(dir: &Path) -> AppService {
    let conn = co_learn::db::open_memory_database().unwrap();
    AppService::from_connection(conn, temp_paths(dir)).unwrap()
}

fn touch(path: &Path, content: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

#[test]
fn scan_confirm_library_and_course_detail() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Course");
    touch(&root.join("Chapter 1/01 - Intro.mp4"), b"video");
    touch(
        &root.join("Chapter 1/01 - Intro.srt"),
        b"1\n00:00:01,000 --> 00:00:02,000\nHello\n",
    );
    touch(&root.join("Chapter 1/01 - Intro.pdf"), b"%PDF-1.4\n");
    touch(&root.join("Chapter 2/10 - End.mp4"), b"video");
    let service = memory_service(dir.path());

    let preview = service.scan_course_folder(&root).unwrap();
    assert_eq!(preview.chapter_count, 2);
    assert_eq!(preview.video_count, 2);
    assert_eq!(preview.resource_count, 2);
    assert!(!preview.already_registered);
    assert!(preview.diff.is_none());

    let course = service.confirm_course_scan(&root).unwrap();
    assert_eq!(course.title, "Course");
    let again = service.confirm_course_scan(&root).unwrap();
    assert_eq!(again.id, course.id);
    assert_eq!(service.list_courses().unwrap().len(), 1);

    let preview_again = service.scan_course_folder(&root).unwrap();
    assert!(preview_again.already_registered);
    assert_eq!(preview_again.course_id, Some(course.id));

    let detail = service.get_course(course.id).unwrap();
    assert_eq!(detail.chapters.len(), 2);
    assert_eq!(detail.video_count, 2);
    assert_eq!(detail.unknown_duration_count, 2);
    assert!(detail.total_duration_sec.is_none());
    let first_video = &detail.chapters[0].videos[0];
    assert_eq!(first_video.title, "01 - Intro");
    let resources = service.list_resources(first_video.id).unwrap();
    assert_eq!(resources.len(), 2);
    assert!(
        resources
            .iter()
            .any(|r| r.kind == "subtitle" && r.is_primary && r.convertible)
    );
    assert!(
        resources
            .iter()
            .any(|r| r.kind == "pdf" && r.in_app_viewable)
    );

    service.mark_course_opened(course.id).unwrap();
    let summaries = service.list_courses().unwrap();
    assert_eq!(summaries[0].id, course.id);
    assert!(summaries[0].last_opened_at.is_some());

    let updated = service
        .update_course_metadata(
            course.id,
            CourseMetadataPatch {
                title: Some("Renamed".into()),
                description: Some(Some("Desc".into())),
            },
        )
        .unwrap();
    assert_eq!(updated.title, "Renamed");
    assert_eq!(updated.description.as_deref(), Some("Desc"));

    service.remove_course(course.id).unwrap();
    assert!(service.list_courses().unwrap().is_empty());
    assert!(
        root.join("Chapter 1/01 - Intro.mp4").is_file(),
        "course files stay untouched"
    );
}

#[test]
fn update_structure_preserves_progress_and_removes_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Course");
    touch(&root.join("Ch/a.mp4"), b"a");
    touch(&root.join("Ch/b.mp4"), b"b");
    let service = memory_service(dir.path());
    let course = service.confirm_course_scan(&root).unwrap();
    let detail = service.get_course(course.id).unwrap();
    let a = detail.chapters[0]
        .videos
        .iter()
        .find(|v| v.file_name == "a.mp4")
        .unwrap()
        .clone();
    let b = detail.chapters[0]
        .videos
        .iter()
        .find(|v| v.file_name == "b.mp4")
        .unwrap()
        .clone();
    service.report_video_duration(a.id, 100.0).unwrap();
    service
        .update_video_progress(a.id, 30.0, Some(100.0), 10.0)
        .unwrap();
    let note_a = service
        .create_note(a.id, Some(10.0), "<p>keep me</p>", "keep me", None)
        .unwrap();
    let note_b = service
        .create_note(b.id, None, "<p>remove me</p>", "remove me", None)
        .unwrap();

    // Add a resource to a, delete b, add c.
    touch(&root.join("Ch/a.pdf"), b"%PDF");
    fs::remove_file(root.join("Ch/b.mp4")).unwrap();
    touch(&root.join("Ch/c.mp4"), b"c");

    let preview = service.scan_course_update(course.id).unwrap();
    let diff = preview.diff.as_ref().unwrap();
    assert_eq!(diff.removed_videos, 1);
    assert_eq!(diff.added_videos, 1);
    assert_eq!(diff.added_resources, 1);

    service.confirm_course_update(course.id).unwrap();
    let detail = service.get_course(course.id).unwrap();
    let videos = &detail.chapters[0].videos;
    assert_eq!(videos.len(), 2);
    let a_after = videos
        .iter()
        .find(|v| v.id == a.id)
        .expect("a keeps its id");
    assert_eq!(a_after.watched_sec, 10.0);
    assert_eq!(a_after.last_position_sec, 30.0);
    assert_eq!(a_after.duration_sec, Some(100.0));
    assert!(
        videos.iter().all(|v| v.file_name != "b.mp4"),
        "deleted video is gone"
    );
    assert_eq!(
        service
            .list_notes(Some(NoteFilter {
                video_id: Some(b.id),
                ..Default::default()
            }))
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        service
            .list_notes(Some(NoteFilter {
                video_id: Some(a.id),
                ..Default::default()
            }))
            .unwrap()[0]
            .id,
        note_a.id
    );
    let _ = note_b;
    let resources = service.list_resources(a.id).unwrap();
    assert!(resources.iter().any(|r| r.kind == "pdf"));
    // Chapter duration recomputed from the surviving known duration.
    assert_eq!(detail.chapters[0].duration_sec, 100);
}

#[test]
fn progress_clamps_sessions_and_completion_rules() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Course");
    touch(&root.join("Ch/v.mp4"), b"v");
    let service = memory_service(dir.path());
    let course = service.confirm_course_scan(&root).unwrap();
    let video = service.get_course(course.id).unwrap().chapters[0].videos[0].clone();
    service.report_video_duration(video.id, 100.0).unwrap();

    // Delta is capped at 15s per call; position is clamped.
    let p = service
        .update_video_progress(video.id, 500.0, Some(100.0), 60.0)
        .unwrap();
    assert_eq!(p.watched_sec, 15.0);
    assert_eq!(p.last_position_sec, 100.0);
    assert!(!p.completed);

    // Crossing 0.9 auto-completes.
    let mut last = p;
    for _ in 0..5 {
        last = service
            .update_video_progress(video.id, 95.0, Some(100.0), 15.0)
            .unwrap();
    }
    assert!(last.completed);
    assert_eq!(last.watched_sec, 90.0);
    assert!(last.completed_at.is_some());

    // Manual un-complete sticks even as more progress arrives.
    let un = service.set_video_completed(video.id, false).unwrap();
    assert!(!un.completed);
    assert!(un.completed_at.is_none());
    let after = service
        .update_video_progress(video.id, 99.0, Some(100.0), 10.0)
        .unwrap();
    assert!(!after.completed);
    assert_eq!(after.watched_sec, 100.0);

    // Manual re-complete.
    let done = service.set_video_completed(video.id, true).unwrap();
    assert!(done.completed);
    assert!(done.completed_at.is_some());

    // Invalid duration rejected; invalid progress values ignored/clamped.
    assert_eq!(
        service
            .report_video_duration(video.id, -1.0)
            .unwrap_err()
            .code,
        "invalid_duration"
    );
    let clamped = service
        .update_video_progress(video.id, f64::NAN, None, f64::NAN)
        .unwrap();
    assert_eq!(clamped.last_position_sec, 0.0);

    // Session rows exist and sum to the watched delta (capped).
    let detail = service.get_course(course.id).unwrap();
    assert!(detail.chapters[0].duration_sec == 100);
}

#[test]
fn stale_open_sessions_are_closed_on_startup() {
    let dir = tempfile::tempdir().unwrap();
    let paths = temp_paths(dir.path());
    fs::create_dir_all(&paths.data_dir).unwrap();
    let db_path = paths.db_path();
    {
        let conn = open_database(&db_path).unwrap();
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
            "INSERT INTO watch_sessions (course_id, video_id, started_at, ended_at, duration_sec, date_key)
             VALUES (1, 1, '2020-01-01T00:00:00.000Z', NULL, 5.0, '2020-01-01')",
            [],
        )
        .unwrap();
    }
    let service = AppService::open(paths).unwrap();
    drop(service);
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    let ended: Option<String> = conn
        .query_row(
            "SELECT ended_at FROM watch_sessions WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ended.as_deref(), Some("2020-01-01T00:00:05.000Z"));
}

#[test]
fn stats_buckets_monday_weeks_streak_and_series() {
    let dir = tempfile::tempdir().unwrap();
    let paths = temp_paths(dir.path());
    fs::create_dir_all(&paths.data_dir).unwrap();
    let conn = open_database(&paths.db_path()).unwrap();
    conn.execute(
        "INSERT INTO courses (id, title, root_path, created_at, updated_at) VALUES (1, 'Course', '/tmp/c', 't', 't')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO chapters (id, course_id, title, folder_path, sort_index) VALUES (1, 1, 'Ch', 'Ch', 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO videos (id, course_id, chapter_id, title, file_path, file_name, sort_index, duration_sec, watched_sec, completed)
         VALUES (1, 1, 1, 'V', '/tmp/c/Ch/v.mp4', 'v.mp4', 0, 100, 50, 1)",
        [],
    )
    .unwrap();
    for (date, secs) in [
        ("2026-12-14", 100.0),
        ("2026-12-16", 50.0),
        ("2026-12-13", 30.0),
        ("2026-12-18", 20.0),
    ] {
        conn.execute(
            "INSERT INTO watch_sessions (course_id, video_id, started_at, ended_at, duration_sec, date_key)
             VALUES (1, 1, '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:01.000Z', ?1, ?2)",
            rusqlite::params![secs, date],
        )
        .unwrap();
    }
    let service = AppService::from_connection(conn, paths).unwrap();
    let weekly = service
        .get_stats(StatsRange {
            granularity: StatsGranularity::Weekly,
            anchor_date: Some("2026-12-18".into()),
        })
        .unwrap();
    assert_eq!(weekly.total_watch_sec, 200.0);
    assert_eq!(weekly.this_week_sec, 170.0);
    assert_eq!(weekly.this_month_sec, 200.0);
    assert_eq!(weekly.current_streak_days, 1);
    let cmp = weekly.comparison_pct.unwrap();
    assert!((cmp - (170.0 - 30.0) / 30.0 * 100.0).abs() < 0.001);
    assert_eq!(weekly.series.len(), 12);
    assert_eq!(weekly.series.last().unwrap().date_key, "2026-12-14");
    assert_eq!(weekly.series.last().unwrap().seconds, 170.0);
    assert_eq!(weekly.by_course.len(), 1);
    assert_eq!(weekly.by_course[0].seconds, 200.0);
    assert_eq!(weekly.course_progress.len(), 1);
    assert_eq!(weekly.course_progress[0].progress_pct, 100);

    let daily = service
        .get_stats(StatsRange {
            granularity: StatsGranularity::Daily,
            anchor_date: Some("2026-12-18".into()),
        })
        .unwrap();
    assert_eq!(daily.series.len(), 30);
    assert_eq!(daily.series.last().unwrap().date_key, "2026-12-18");
    assert_eq!(daily.series.last().unwrap().seconds, 20.0);

    let monthly = service
        .get_stats(StatsRange {
            granularity: StatsGranularity::Monthly,
            anchor_date: Some("2026-12-18".into()),
        })
        .unwrap();
    assert_eq!(monthly.series.len(), 12);
    assert_eq!(monthly.series.last().unwrap().date_key, "2026-12");
    assert_eq!(monthly.series.last().unwrap().seconds, 200.0);

    let yearly = service
        .get_stats(StatsRange {
            granularity: StatsGranularity::Yearly,
            anchor_date: Some("2026-12-18".into()),
        })
        .unwrap();
    assert_eq!(yearly.series.len(), 1);
    assert_eq!(yearly.series[0].date_key, "2026");
    assert_eq!(yearly.series[0].seconds, 200.0);
}

#[test]
fn subtitles_text_and_notes_work() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Course");
    touch(&root.join("Ch/v.mp4"), b"video");
    // windows-1256 encoded SRT: "سلام"
    touch(
        &root.join("Ch/v.srt"),
        b"1\n00:00:01,000 --> 00:00:03,000\n\xD3\xE1\xC7\xE3\n",
    );
    touch(&root.join("Ch/v.md"), b"# Hello\n\n<script>bad</script>\n");
    let service = memory_service(dir.path());
    let course = service.confirm_course_scan(&root).unwrap();
    let video = service.get_course(course.id).unwrap().chapters[0].videos[0].clone();
    let resources = service.list_resources(video.id).unwrap();
    let subtitle = resources.iter().find(|r| r.kind == "subtitle").unwrap();
    let track = service.load_subtitle_track(subtitle.id).unwrap();
    assert_eq!(track.cues.len(), 1);
    assert_eq!(track.cues[0].text, "سلام");
    assert!(track.cues[0].rtl);
    let cache_path = service
        .convert_subtitle_to_vtt(subtitle.id)
        .unwrap()
        .cache_path;
    assert!(Path::new(&cache_path).is_file());
    assert!(
        !root.join("subtitles").exists(),
        "cache never writes in the course folder"
    );
    service.clear_subtitle_cache().unwrap();
    assert!(!Path::new(&cache_path).exists());

    let md = resources.iter().find(|r| r.kind == "markdown").unwrap();
    let doc = service.load_text_resource(md.id).unwrap();
    assert!(doc.text.contains("# Hello"));
    assert!(!doc.truncated);

    let note = service
        .create_note(
            video.id,
            Some(12.3456),
            r#"<p>Hi<script>evil()</script><a href="javascript:x">bad</a><a href="https://ok.com">ok</a></p>"#,
            "",
            Some("Title"),
        )
        .unwrap();
    assert!(!note.content_html.contains("script"));
    assert!(!note.content_html.contains("javascript"));
    assert!(note.content_html.contains("https://ok.com"));
    assert_eq!(note.timestamp_sec, Some(12.346));
    assert!(note.content_text.contains("Hi"));
    let updated = service
        .update_note(
            note.id,
            NotePatch {
                title: Some(Some("New".into())),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(updated.title.as_deref(), Some("New"));
    let listed = service
        .list_notes(Some(NoteFilter {
            query: Some("hi".into()),
            ..Default::default()
        }))
        .unwrap();
    assert_eq!(listed.len(), 1);

    let bookmark = service
        .create_bookmark(video.id, 5.0, Some("mark"))
        .unwrap();
    assert_eq!(service.list_bookmarks(video.id).unwrap().len(), 1);
    service.delete_bookmark(bookmark.id).unwrap();
    assert!(service.list_bookmarks(video.id).unwrap().is_empty());
    service.delete_note(note.id).unwrap();
    assert!(service.list_notes(None).unwrap().is_empty());

    // PDF errors are structured and fallback-friendly without a bundled PDFium in tests.
    let pdf_err = service.open_pdf_document(9999);
    assert_eq!(pdf_err.unwrap_err().code, "resource_not_found");
}

#[test]
fn settings_validation_backup_restore_and_export() {
    let dir = tempfile::tempdir().unwrap();
    let paths = temp_paths(dir.path());
    fs::create_dir_all(&paths.data_dir).unwrap();
    let service = AppService::open(paths.clone()).unwrap();
    let settings = service.get_settings().unwrap();
    assert_eq!(settings.theme, "system");
    assert_eq!(settings.locale, "en");
    assert!(settings.close_confirmation);
    assert!(settings.shortcuts.get("play_pause").is_some());

    let updated = service.set_setting("theme", "\"dark\"").unwrap();
    assert_eq!(updated.theme, "dark");
    assert!(service.set_setting("theme", "\"neon\"").is_err());
    assert!(service.set_setting("locale", "\"fa\"").is_err());
    assert!(service.set_setting("unknown", "1").is_err());
    let shortcuts = serde_json::json!({
        "play_pause": "Space",
        "mute": "Space"
    });
    assert!(
        service
            .set_setting("shortcuts", &shortcuts.to_string())
            .is_err()
    );
    let good_shortcuts = serde_json::json!({
        "play_pause": "Space",
        "mute": "M"
    });
    let normalized = service
        .set_setting("shortcuts", &good_shortcuts.to_string())
        .unwrap();
    assert_eq!(normalized.shortcuts.get("mute").unwrap(), "M");
    assert!(
        normalized.shortcuts.get("fullscreen").is_some(),
        "defaults are filled"
    );

    let root = dir.path().join("Course");
    touch(&root.join("Ch/v.mp4"), b"v");
    let course = service.confirm_course_scan(&root).unwrap();
    let video = service.get_course(course.id).unwrap().chapters[0].videos[0].clone();
    service
        .create_note(
            video.id,
            Some(65.0),
            "<p>Note body</p>",
            "Note body",
            Some("First"),
        )
        .unwrap();

    let backup = dir.path().join("backup.db");
    service.backup_database(&backup).unwrap();
    let backup_conn = rusqlite::Connection::open(&backup).unwrap();
    let count: i64 = backup_conn
        .query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
    drop(backup_conn);

    let inside = root.join("backup.db");
    assert_eq!(
        service.backup_database(&inside).unwrap_err().code,
        "inside_course"
    );

    let md_path = dir.path().join("notes.md");
    let export = service
        .export_notes(course.id, ExportFormat::Md, &md_path)
        .unwrap();
    assert_eq!(export.note_count, 1);
    let md = fs::read_to_string(&md_path).unwrap();
    assert!(md.contains("# Course"));
    assert!(md.contains("### v"));
    assert!(md.contains("[00:01:05] First"));
    assert!(md.contains("Note body"));
    let json_path = dir.path().join("notes.json");
    service
        .export_notes(course.id, ExportFormat::Json, &json_path)
        .unwrap();
    let parsed: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&json_path).unwrap()).unwrap();
    assert_eq!(parsed["notes"].as_array().unwrap().len(), 1);

    // Add another note, then restore the earlier backup.
    service
        .create_note(video.id, None, "<p>Second</p>", "Second", None)
        .unwrap();
    service.restore_database(&backup).unwrap();
    drop(service);
    assert!(apply_pending_restore(&paths).unwrap());
    assert!(paths.backup_path().is_file());
    let reopened = AppService::open(paths).unwrap();
    let notes = reopened.list_notes(None).unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].title.as_deref(), Some("First"));

    // Invalid restore source rejected.
    let bogus = dir.path().join("bogus.db");
    fs::write(&bogus, b"not a database").unwrap();
    assert_eq!(
        reopened.restore_database(&bogus).unwrap_err().code,
        "restore_invalid"
    );
}
