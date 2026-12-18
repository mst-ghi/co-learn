# Data and Storage

Co Learn keeps all persistent state in a local SQLite database plus small subtitle and update caches plus updater metadata. Course folders are treated as read-only inputs. Updater state/caches are plain files, not SQLite schema.

## App directories

Paths come from `rune::dirs::AppDirs::new("co-learn")`:

| Directory | Contents |
| --- | --- |
| App data | `co-learn.db`, `co-learn.db.bak` (saved before restore), `co-learn.db.restore` (staged restore, applied on restart), `updater-store.json` (updater sequence/ready state) |
| App cache | `subtitles/<sha256(path|mtime_ms|size_bytes)>.vtt`, `updates/` (verified staged update payloads) |
| App logs | application logs directory |

Fallback when AppDirs is unavailable: `.co-learn/data`, `.co-learn/cache`, `.co-learn/logs` under the current working directory.

`AppPaths` (in `service.rs`) exposes `db_path()`, `backup_path()`, `restore_staging_path()`, and `subtitle_cache_dir()`, plus public `data_dir`/`cache_dir`/`log_dir` used by the updater for `updater-store.json` and `updates/`. Settings displays the resolved database path read-only.

## SQLite configuration

Opening a database in `db.rs`:

- creates the parent directory if needed;
- enables `journal_mode = WAL` (except in-memory tests);
- enables `foreign_keys = ON`;
- sets `synchronous = NORMAL`;
- sets `busy_timeout = 5000`.

One `Mutex<Connection>` is held inside `AppService`, keeping transactions simple and thread-safe. Database versioning uses the `schema_migrations` table. If the database reports a newer schema than this binary knows, startup returns a clear `db_newer` error: "This database was created by a newer version of Co Learn." Do not downgrade-write a newer DB.

### Migrations

- `LATEST_SCHEMA_VERSION = 1` and `MIGRATION_V1` are embedded in `db.rs`.
- On open, migrations with version greater than the current version run in order and are recorded in `schema_migrations`.
- Tests verify fresh creation, idempotent reopen, cascade deletion, newer-version refusal, and the virtual-chapter unique index.
- **Rule for future changes:** append a new migration (v2, v3, …) and bump `LATEST_SCHEMA_VERSION`. Never edit a released migration.

## Schema v1

### `schema_migrations`

| Column | Type / constraint |
| --- | --- |
| `version` | INTEGER PRIMARY KEY |
| `applied_at` | TEXT NOT NULL |

### `courses`

| Column | Type / constraint | Notes |
| --- | --- | --- |
| `id` | INTEGER PRIMARY KEY | |
| `title` | TEXT NOT NULL | Dataset title or root folder name |
| `root_path` | TEXT NOT NULL UNIQUE | Canonical absolute path |
| `description` | TEXT | Optional from dataset/metadata edit |
| `cover_path` | TEXT | Canonical absolute path inside root, or NULL |
| `created_at` | TEXT NOT NULL | UTC ISO-8601 |
| `updated_at` | TEXT NOT NULL | UTC ISO-8601 |
| `last_opened_at` | TEXT | UTC ISO-8601; library sort key descending |
| `metadata_json` | TEXT | Reserved course metadata |

### `chapters`

| Column | Type / constraint | Notes |
| --- | --- | --- |
| `id` | INTEGER PRIMARY KEY | |
| `course_id` | INTEGER NOT NULL FK → courses ON DELETE CASCADE | |
| `title` | TEXT NOT NULL | Dataset title or folder name; virtual chapter is `Uncategorized` |
| `folder_path` | TEXT | Relative `/`-separated folder name; NULL for virtual root-video chapter |
| `sort_index` | INTEGER NOT NULL | Display order |
| `duration_sec` | INTEGER NOT NULL DEFAULT 0 | Recomputed from known video durations |

Indexes: `idx_chapters_course(course_id)` and unique partial `idx_chapters_virtual ON chapters(course_id) WHERE folder_path IS NULL` (at most one virtual chapter per course).

### `videos`

| Column | Type / constraint | Notes |
| --- | --- | --- |
| `id` | INTEGER PRIMARY KEY | |
| `course_id` | INTEGER NOT NULL FK → courses ON DELETE CASCADE | |
| `chapter_id` | INTEGER FK → chapters ON DELETE SET NULL | |
| `title` | TEXT NOT NULL | |
| `file_path` | TEXT NOT NULL UNIQUE | Canonical absolute path |
| `file_name` | TEXT NOT NULL | |
| `extension` | TEXT | Lowercase extension |
| `sort_index` | INTEGER NOT NULL | |
| `duration_sec` | REAL | NULL until reported by player |
| `last_position_sec` | REAL NOT NULL DEFAULT 0 | Resume position |
| `watched_sec` | REAL NOT NULL DEFAULT 0 | Unique media seconds watched |
| `completed` | INTEGER NOT NULL DEFAULT 0 CHECK (completed IN (0,1)) | |
| `completed_at` | TEXT | |
| `first_watched_at` | TEXT | |
| `last_watched_at` | TEXT | |

Indexes: `idx_videos_course(course_id)`, `idx_videos_chapter(chapter_id)`.

### `notes`

| Column | Type / constraint | Notes |
| --- | --- | --- |
| `id` | INTEGER PRIMARY KEY | |
| `course_id` | INTEGER NOT NULL FK → courses ON DELETE CASCADE | |
| `chapter_id` | INTEGER FK → chapters ON DELETE SET NULL | |
| `video_id` | INTEGER FK → videos ON DELETE CASCADE | |
| `timestamp_sec` | REAL | Playback position when created |
| `title` | TEXT | Optional |
| `content_html` | TEXT NOT NULL | Sanitized HTML allowlist |
| `content_text` | TEXT | Plain text for display/export |
| `created_at` | TEXT NOT NULL | |
| `updated_at` | TEXT NOT NULL | |

Indexes: `idx_notes_course(course_id)`, `idx_notes_video(video_id)`, `idx_notes_timestamp(video_id, timestamp_sec)`.

### `bookmarks`

| Column | Type / constraint |
| --- | --- |
| `id` | INTEGER PRIMARY KEY |
| `video_id` | INTEGER NOT NULL FK → videos ON DELETE CASCADE |
| `timestamp_sec` | REAL NOT NULL |
| `label` | TEXT |
| `created_at` | TEXT NOT NULL |

Index: `idx_bookmarks_video(video_id)`.

### `resources`

| Column | Type / constraint | Notes |
| --- | --- | --- |
| `id` | INTEGER PRIMARY KEY | |
| `course_id` | INTEGER NOT NULL FK → courses ON DELETE CASCADE | |
| `video_id` | INTEGER NOT NULL FK → videos ON DELETE CASCADE | |
| `kind` | TEXT NOT NULL CHECK IN (`subtitle`,`pdf`,`markdown`,`txt`,`pptx`,`other`) | |
| `file_path` | TEXT NOT NULL | Canonical absolute path |
| `language` | TEXT | Lowercase BCP-47-like tag from filename, nullable |
| `is_primary` | INTEGER NOT NULL DEFAULT 0 CHECK (0,1) | At most one primary subtitle per video in practice |
| `created_at` | TEXT NOT NULL | |

Unique constraint: `UNIQUE(video_id, file_path)`. Indexes: `idx_resources_course(course_id)`, `idx_resources_video(video_id)`.

### `watch_sessions`

| Column | Type / constraint | Notes |
| --- | --- | --- |
| `id` | INTEGER PRIMARY KEY | |
| `course_id` | INTEGER NOT NULL FK → courses ON DELETE CASCADE | |
| `video_id` | INTEGER NOT NULL FK → videos ON DELETE CASCADE | |
| `started_at` | TEXT NOT NULL | UTC ISO-8601 |
| `ended_at` | TEXT | NULL while open; stale sessions closed on startup (>10 min) |
| `duration_sec` | REAL NOT NULL DEFAULT 0 | Accumulated watched media seconds |
| `start_position_sec` | REAL | |
| `end_position_sec` | REAL | |
| `date_key` | TEXT NOT NULL | Local `YYYY-MM-DD` from session start date |

Indexes: `idx_watch_sessions_course(course_id)`, `idx_watch_sessions_video(video_id)`, `idx_watch_sessions_date(date_key)`.

### `settings`

| Column | Type / constraint |
| --- | --- |
| `key` | TEXT PRIMARY KEY |
| `value` | TEXT NOT NULL (JSON value string) |

## Settings whitelist

`get_settings` returns resolved values; `set_setting(key, value_json)` only accepts known keys:

| Key | Writable | Validation / default |
| --- | --- | --- |
| `theme` | yes | `system` (default), `dark`, or `light` |
| `shortcuts` | yes | JSON object of action → combo; validated against known actions and defaults; conflicts rejected |
| `window_state` | yes | JSON `{width, height, x?, y?, maximized}`; finite dimensions clamped to width 400–10000, height 300–10000; default 1280×800 |
| `locale` | read-only | Fixed `en`; trying to write returns `read_only_setting` |
| `close_confirmation` | read-only | Fixed `true`; read-only error |
| `db_path` | read-only | Resolved runtime path |
| unknown keys | — | error `unknown_setting` |

Default shortcuts:

```json
{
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
}
```

## Time and date conventions

- Timestamps are stored as UTC ISO-8601 with millisecond precision, e.g. `2026-12-18T10:15:30.000Z`.
- `date_key` for watch sessions and stats is local `YYYY-MM-DD`, computed at session start.
- Durations and positions are `REAL` seconds.
- Weeks for stats are Monday–Sunday in local time.
- Display dates/numbers use English Gregorian formatting/Latin digits; durations are formatted as `h:mm:ss` / `mm:ss`.
- Natural sort handles Persian/Arabic-Indic digits (see [Course Datasets](Course-Datasets.md#natural-sort)).

## Progress, completion, and watch sessions

`AppService::update_video_progress(video_id, position_sec, duration_sec, delta_sec)` and `report_video_duration` enforce:

- **Delta accounting:** only finite, positive, playing-time deltas count; each call is clamped to at most 15 seconds. The UI computes delta as wall time × playback rate only while actually playing and ignores discontinuities larger than 2 seconds (seek jumps).
- **Position:** clamped to `[0, duration]` when duration is known.
- **Watched time:** `watched_sec` increases by the accepted delta and is clamped to duration. It is a safe upper bound on media consumed.
- **Auto-completion:** when a known duration exists, crossing the 90% threshold (`0.9 × duration`) from below sets `completed = true` and `completed_at`. When the player reaches `PlayerState::Ended`, `poll` calls `set_video_completed(true)` (if not already complete) and shows the same-season Up next countdown. Auto-tracking never un-completes. Manual `set_video_completed(true/false)` sets/clears completion explicitly.
- **Duration discovery:** `report_video_duration` stores duration only when previously unknown, then recomputes chapter duration (`SUM(duration_sec)` of known videos) and completion opportunities.
- **Timestamps:** first/last watched timestamps and `last_position_sec` update with progress events.
- **Sessions:**
  - Reuse an open session for the same video if the previous activity was within 60 seconds; otherwise close the old one and start a new session with a fresh local `date_key`.
  - Store start/end positions and accumulated duration (clamped by duration).
  - On startup, `cleanup_stale_sessions()` closes open sessions older than 10 minutes.

## Statistics rules

`get_stats(granularity)` aggregates `watch_sessions` in local time:

| Granularity | Range | Labels |
| --- | --- | --- |
| Daily | Last 30 days ending today | `YYYY-MM-DD` |
| Weekly | Last 12 Monday-based weeks | week start date |
| Monthly | Last 12 months | `YYYY-MM` |
| Yearly | All years with data | `YYYY` |

Response includes:

- totals: total watch time, this week, this month, current streak (consecutive days ending today or yesterday), previous-period comparison;
- time series points;
- time by course (sorted by watch seconds descending);
- course completion progress (sorted by title).

Completion percentage is completed videos / total videos (rounded for display); time progress is watched time / known duration and is tracked separately so courses with unknown durations still show meaningful progress.

## Backup and restore

### Backup

`backup_database(destination)`:

- destination must be an absolute path, with an existing parent directory, and must not be inside any registered course root (`inside_course` error);
- uses `rusqlite`'s online `Backup` API to write a complete consistent database to a temporary hidden file beside the destination;
- atomically renames the temp file into place.

Never raw-copy a WAL SQLite file while the app is running.

### Restore

`restore_database(source)`:

- validates the source is a readable SQLite database compatible with the supported schema (rejects newer/unsupported DBs and invalid files);
- copies it atomically to a staging file (`co-learn.db.restore`);
- saves the current DB as `co-learn.db.bak` when applying;
- the UI shows a restart prompt; `restart_process()` spawns the current executable and exits so the restore is applied on startup.

## Notes storage and sanitization

- Rich text is stored twice: `content_html` (sanitized) and `content_text` (plain text for list display, Markdown/JSON export).
- Sanitization uses an `ammonia` allowlist: paragraphs, line breaks, bold/italic/underline/strike, headings h1–h3, unordered/ordered lists, list items, links, inline code, preformatted blocks, blockquotes, horizontal rules. Link URLs are restricted to `http`, `https`, and `mailto`; links get `rel="noopener noreferrer"`. Scripts/styles/comments/dangerous URLs are stripped.
- Note and bookmark filters scope by course/video; notes are ordered by timestamp for study context.
- Autosave happens in the UI after 800 ms of edit inactivity; Save Note forces immediate persistence.

## Export

`export_notes(course_id, format, destination)`:

- destination must be absolute, outside every course root, with existing parent; writes via temp file + atomic rename;
- **Markdown:** grouped by chapter and video, each note with title, timestamp `[HH:MM:SS]`, and plain-text/Markdown content;
- **JSON:** structured course object plus note records, serialized with serde.

## Cover loading

- `courses.cover_path` is a canonical absolute path inside the course root.
- `load_cover_image(course_id)` re-validates containment with `resolve_within`, reads bytes, decodes with `image` (PNG/JPEG/WebP), and returns `CoverImage { width, height, rgba }`.
- The UI decodes that into Rune `ImageCache` images, caches per course id, drops stale entries, and invalidates on scan confirmation. Without a cover, the embedded default banner (`assets/banners/course-default.png`) is shown.

## Subtitle cache

- Location: `<cache>/subtitles/`.
- Filename: SHA-256 of `file_path | mtime_ms | size_bytes`, extension `.vtt`.
- Content-addressed enough that source edits invalidate automatically; clearing cache in Settings deletes generated files; source subtitles are never modified.
