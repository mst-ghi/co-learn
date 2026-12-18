# Co Learn — Project Specification

> **Name block (change here if renaming):**
> Product name: **Co Learn**
> Identifier / package name: `co-learn`
> Binary / installer name: `CoLearn`
> Database file: `co-learn.db`
>
> To rename: edit the lines above and search-replace `co-learn` (lowercase) and `Co Learn` / `CoLearn` (display) across the repo.

## 0. Project Summary
An offline desktop application for managing and watching video courses.
The user selects the root folder of a course; the app automatically scans chapters, videos, subtitles, and side resources, and stores everything in a local database. The app then acts as a companion: it tracks progress, lets the user take timestamped rich-text notes while watching, surfaces per-video resources, and shows progress statistics with charts.

- Product name: **Co Learn**
- Identifier: `co-learn` (also the Rune app id / `AppDirs` id)
- Type: Native desktop app (no webview, no web runtime)
- Platforms: Windows 10/11 + Linux (x86_64; AppImage, deb)
- Language: **Rust** (single language for backend and UI)
- UI framework: **Rune** (`github.com/anomalyco/rune`, pre-release; pinned to an exact `dev` revision) + `rune-kit` components
- Database: local SQLite
- UI language: **English**, LTR
- Internet: **never required**; the app makes no network requests. All assets (fonts, icons, PDFium, libraries) are bundled; no CDN, remote fetch, telemetry, or auto-update.

### 0.1 Goals
1. Zero-setup course import from an existing course folder without any hand-written dataset file.
2. Reliable playback + progress tracking that survives restarts and crashes.
3. Timestamped notes, bookmarks, and per-video resources usable while watching.
4. Accurate local statistics (daily, weekly, monthly, yearly).
5. A fast, fully offline, native desktop experience with polished motion and correct rendering of Persian/Arabic content (course titles, filenames, subtitle text) inside an English, LTR UI.

### 0.2 Non-goals (MVP)
See §16 Out of Scope.

## 1. Confirmed Technical Decisions
- **Stack**: Rust + Rune (native GPU-rendered UI, no webview). Views are plain functions `fn view(s: &AppState, cx: &mut Cx<AppState>) -> El`; there is no React/HTML/CSS/JS layer. Depend on `rune` and the `rune-kit` companion crate(s) pinned to the same exact `anomalyco/rune` git revision; commit `Cargo.lock` and the Rune pin metadata (`.rune-pin.json` when produced by `rune new` / `rune pins sync`). Enable Rune's native file-dialog support and the `rune-kit` `markdown` and `chart` features. Do not add `[patch]` entries the pinned Rune revision does not require; run `rune check` in CI.
- **Structure**: One owned application state (no per-component hooks); pure view functions; handlers mutate `&mut AppState` through a reducer/service layer; `.key(..)` on every stateful or list element; off-thread work through `rune::task::spawn`/`serve` and `Latest<T>`/`AppHandle`/`Waker` (see §5, §6, §13).
- **UI kit**: `rune-kit` components (Button, Switch, Select, Checkbox, Slider, Tabs, Accordion, Dialog, Toast, Progress, ProgressCircle, Table, Tree, Sidebar/Toolbar shell, TextInput/TextArea, etc.) themed with a custom Co Learn `Kit` palette/tokens (light + dark). Use Rune's `Titlebar`/`Chrome` support for the custom window frame and caption buttons.
- **Fonts**: Bundle **Inter** (English UI; Rune default sans family) and **Vazirmatn** (Arabic-script fallback for Persian/Arabic course titles, filenames, notes, and subtitles) via `AppSpec::fonts` / `include_bytes!`. No Google Fonts / CDN; no network font loading.
- **Animation**: Rune's built-in spring/motion system (e.g. `motion::SNAPPY` spring tracks, presence transitions) + `Live<T>` for per-frame values; respect Rune's reduced-motion environment setting.
- **State**: `AppState` owns view state and a cheap handle to the service layer (`AppService`, backed by `Arc<Mutex<Connection>>` and the app directories). All persistent data lives in SQLite; no client-side cache is the source of truth.
- **Database**: SQLite via `rusqlite` with `bundled` feature, WAL mode, `PRAGMA foreign_keys = ON`.
- **Video Player**: Native `rune-media-av` `Player` playing local files directly (`Player::file(path)` / `MediaSource`), displayed via `El::video(&player, SurfaceFit::Contain)` with custom controls. No custom URI scheme or HTTP streaming; no transcoding. On Linux it uses runtime-loaded GStreamer (`playbin3`/`playbin` + `appsink`); on Windows it uses Media Foundation/WASAPI. Codecs unsupported by the installed OS/GStreamer backend produce a clear English playback error (§8.2).
- **Subtitles**: Convert SRT/ASS to normalized VTT in the app cache (§4.4), then parse the VTT into in-process cues and render the active cues as a timed text overlay on top of the video surface. Do not use `Player::add_text_track`: Rune's native text-track API is web-only (returns `None`/unsupported on Windows/Linux).
- **Note Editor**: Native rich text editor based on `rune-edit` `TextEdit` (as exposed through `rune-kit` `TextArea` rich mode): Bold, Italic, Underline, Strikethrough, Code, Links, Headings, Lists, Quote, Code block, Undo/Redo. Store sanitized HTML (`content_html`) and plain text (`content_text`) using `TextEdit::to_html` / HTML import.
- **Charts**: Native `rune-kit` `LineChart` and `BarChart` (plus simple native bar rows for per-course breakdowns). No ECharts/JS.
- **PDF Viewer**: In-app PDF rendering via **PDFium** (`pdfium-render` crate + bundled PDFium shared library per platform, loaded from app resources), rasterizing pages off the UI thread to RGBA images rendered as Rune images; page navigation and zoom. (`rune-image`'s built-in `PdfPreview` is macOS-only and is not used for the Linux/Windows feature.) If PDFium fails, show an error state with an "Open with system" fallback.
- **Markdown**: Render `.md` files with `rune-kit`'s native `Markdown` component (CommonMark + GFM tables); raw HTML is dropped (default behavior, never executed).
- **Plain text / Markdown / PDF reading**: All through the Rust service layer, never via frontend filesystem APIs.
- **PPTX / other resources**: Open with the OS default application using Rune's built-in `open_path` support (`Tx::open_path` / `rune::open_path`), resolved from a DB resource ID and validated inside the course root.
- **File pickers / save dialogs**: Rune's native file dialog API only (`Tx::open_folder`, `Tx::open_file`, `Tx::save_file` with `FileDialogOptions`); returned paths are validated in Rust.
- **Opening URLs**: Only `http`/`https`/`mailto` links open in the system browser via `Tx::open_url`; no embedded browser.
- **CI/CD**: GitHub Actions + Rust toolchain + `rune` CLI (`rune check`, `rune bundle`). No Node/npm pipeline.
- **Packaging** (formats supported by `rune bundle`):
  - Windows: `.msix` + `win-setup` self-extracting setup `.exe` (portable `.zip` optional). No MSI/NSIS.
  - Linux: `.deb` + `.AppImage`. No RPM.
- **Tests**: `cargo test` (Rust unit/integration + Rune headless runtime/snapshot tests). No Vitest.
- **Lockfiles / pins**: `Cargo.lock` and the exact Rune revision pin are committed; every Rune dependency and `[patch]` entry uses the same URL and rev.

## 2. Language, Locale, and Time Rules
- **UI language is English, LTR.** All user-facing strings (labels, buttons, toasts, errors, scan warnings, empty/loading states, confirmation dialogs, settings) are English and live in one strings module (`src/ui/strings.rs`); no hard-coded user-facing strings in view code. UI layout is left-to-right regardless of content language.
- **Course content may be any language**, including Persian/Arabic. File and folder names may be Persian, English, contain spaces, use Persian/Arabic-Indic digits, and require RTL/bidi shaping where displayed (course titles, chapter/video titles, notes, subtitle overlay). Use Rune's bidi-aware text rendering; do not assume ASCII titles. Subtitle cue text direction is auto-detected per cue (RTL for Persian/Arabic) and aligned right; UI chrome remains LTR.
- Use Natural Sort for chapters, videos, and resources (§2.1).
- Display dates and numbers in English format with Gregorian calendar and Latin digits (e.g. `Dec 18, 2026`, `1h 23m`, `1,234`). Store everything in standard formats:
  - **Timestamps** (`created_at`, `updated_at`, `started_at`, `ended_at`, `completed_at`, `first_watched_at`, `last_watched_at`, `applied_at`): UTC ISO 8601 with milliseconds, e.g. `2026-12-18T10:15:30.000Z`.
  - **`date_key`**: local calendar date `YYYY-MM-DD` (Latin digits) computed from the local timezone at the moment the event/session is recorded; all daily statistics use `date_key`, never UTC timestamps.
  - **Durations / positions**: seconds as REAL (milliseconds precision for positions, whole seconds acceptable for durations).
- **Week definition (decided):** local week starts **Monday** and ends Sunday. `date_key` week buckets are Monday–Sunday. Month/year buckets use local calendar month/year (Gregorian).
- Timezone: use the OS local timezone; if the timezone changes between sessions, each `watch_sessions.date_key` remains as originally recorded.

### 2.1 Natural Sort (exact algorithm)
1. Normalize both strings with Unicode NFKC.
2. Map Persian (`۰-۹` U+06F0–U+06F9) and Arabic-Indic (`٠-٩` U+0660–U+0669) digits to ASCII `0-9` for comparison only (titles keep original characters).
3. Case-fold to lowercase (Unicode).
4. Split into alternating non-digit / digit runs; compare non-digit runs lexicographically (code-point order after folding), compare digit runs numerically using arbitrary-length integer comparison (leading zeros ignored; `01` == `1`, then shorter original first).
5. Tie-break: shorter string first, then original byte order (deterministic).
6. Extensions are always compared case-insensitively; `.MP4` and `.mp4` are the same extension.

## 3. Course Folder Structure and Scanning

### 3.1 Expected Structure
The app must detect this structure without requiring a hand-written dataset file:

```text
English Conversation Course/
├── Chapter 1 - Intro/
│   ├── 01 - Greetings.mp4
│   ├── 01 - Greetings.srt
│   ├── 01 - Greetings.pdf
│   └── 02 - Goodbye.mp4
├── Chapter 2 - Shopping/
│   ├── 01 - At the store.mp4
│   └── 01 - At the store.md
└── ...
```

### 3.2 Scan Rules
- Direct subfolders of the course root = chapters. Only depth 1 is scanned: videos inside nested sub-subfolders are ignored (a scan warning is emitted in the preview).
- Video files directly inside each chapter folder = that chapter's videos.
- If a video sits directly in the course root, place it in a virtual chapter with `folder_path = NULL`, title `Uncategorized` (display label; `folder_path IS NULL` is the authoritative flag), and `sort_index` after all real chapters.
- A chapter folder with no videos is ignored unless it is declared in `course.json`.
- Supported video extensions (case-insensitive): `mp4, mkv, webm, avi, mov, m4v`.
- Ignore hidden files/folders (leading `.`), and system folders: `$RECYCLE.BIN`, `System Volume Information`, `__MACOSX`, `@eaDir`, `.git`, `node_modules`.
- **Symlinks are not followed** (neither files nor directories); a warning is emitted if encountered.
- The scan must never write to or modify anything inside the course folder — read-only access only.
- Chapters and videos are sorted with Natural Sort (§2.1); explicit orders from `course.json` take precedence for declared items.
- Scan is performed in the Rust service layer, off the UI thread; views never touch the filesystem.

### 3.3 Optional Dataset File
No hand-made dataset is required. If `course.json` exists in the course root, use it; otherwise fall back to the automatic scan.

Example `course.json`:

```json
{
  "version": 1,
  "title": "English Conversation Course",
  "description": "Optional description",
  "cover": "cover.jpg",
  "chapters": [
    {
      "title": "Chapter 1 - Intro",
      "path": "Chapter 1 - Intro",
      "order": 1,
      "videos": [
        {
          "title": "Greetings",
          "file": "01 - Greetings.mp4",
          "order": 1
        }
      ]
    }
  ]
}
```

Rules:
- `version` must be `1`; if unreadable/invalid JSON or unsupported version, ignore `course.json`, run the automatic scan, and show a non-blocking warning in the scan preview.
- If valid: its titles, descriptions, cover, chapter order, and video order take priority for declared items.
- **Newly discovered files are still added**: videos on disk not listed in `course.json` are appended to their chapter in Natural Sort order after declared videos; chapter folders on disk not listed are appended in Natural Sort order after declared chapters.
- `course.json` entries whose files do not exist are ignored (warning recorded).
- `path` and `file` are relative names only; any entry containing `..`, an absolute path, or resolving outside the course root is ignored with a warning.
- Cover path must resolve inside the course root; otherwise ignored.

### 3.4 Scan Preview and Reconciliation
Scanning produces a `CourseScanPreview` with: course title/description/cover, chapter/video/resource counts, full chapter tree (titles, paths, videos, resources, missing flags), per-chapter total duration (existing DB durations or 0), and `warnings: Vec<String>` (English).

**First import** (`confirm_course_scan(root_path)`):
- The service rescans the folder and inserts everything in one transaction. The preview is only UI information; the UI cannot submit a modified tree.
- `root_path` is canonicalized and stored; adding a path already registered as a course opens/returns that existing course instead of duplicating it (reported via an `already_exists` flag on preview).

**Update Structure** (`scan_course_update(course_id)` then `confirm_course_update(course_id)`):
- Match chapters by folder path relative to the course root (case-insensitive comparison, normalized `/` separators; store actual on-disk casing), videos by canonical absolute `file_path`, resources by canonical absolute `file_path`.
- Preserve `videos.id` and all progress/notes/bookmarks for matched videos. If a file moved/renamed, it is treated as removed + added (progress is not migrated automatically).
- **Deleted files are removed from the DB** (videos, their notes/bookmarks/resources, empty/removed chapters, orphaned resources) via cascade; the preview reports exact `added` / `removed` counts before confirmation. Files are never modified on disk.
- New videos/chapters/resources are inserted; changed titles/orders come from `course.json` if present, otherwise from the disk.
- Recomputed `chapters.duration_sec` = sum of known `videos.duration_sec` for that chapter.
- DB mutations for confirm happen in a single transaction.

## 4. Per-Video Side Resources

### 4.1 Resource Kinds
During scanning, detect same-name files next to each video in the same folder:

| Kind (`resources.kind`) | Extensions | Behavior |
|---|---|---|
| `subtitle` | `.srt`, `.vtt`, `.ass` | Auto-load in player (converted and overlaid) |
| `pdf` | `.pdf` | Render in-app via PDFium |
| `markdown` | `.md`, `.markdown` | Render in-app (native Markdown component, no raw HTML) |
| `txt` | `.txt` | Show in side panel / modal |
| `pptx` | `.ppt`, `.pptx` | Open with the system default app |
| `other` | anything else | Show in the resources list with an "Open with system" action |

### 4.2 Detection Rules
- Compare file stems case-insensitively (Unicode NFKC + case-fold) within the video's own folder.
- Base match: `01 - Greetings.mp4` → `01 - Greetings.srt`, `01 - Greetings.pdf`, `01 - Greetings.pptx`, etc.
- Language-tagged match: `<video-stem>.<lang>.<ext>` where `<lang>` matches `^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$` (e.g. `video.fa.srt`, `video.en.vtt`, `video.pt-BR.srt`); language stored normalized lowercase (`fa`, `en`, `pt-br`).
- The video file itself is never a resource. Files in other folders are never matched.
- If two videos share the same stem with different extensions in one folder, matching resources are attached to all of them (edge case; deterministic).

### 4.3 Subtitle Selection and `is_primary`
- Per video, subtitle choices are ordered: exact base-name match (no language) first, then `.vtt` > `.srt` > `.ass`; within the same extension, sorted by language code then Natural Sort.
- After scanning, set `is_primary = 1` on exactly one subtitle per video: the first subtitle in the order above (exact base match preferred; on ties `.vtt` before `.srt` before `.ass`). If a video has no subtitles, none is primary. Previously primary subtitles are cleared before re-selection.
- Player subtitle picker lists: "Off", the primary language (if any), and all other subtitles grouped by language; labels use English language names where known (e.g. `Persian`, `English`) else the raw code. Default selection: primary subtitle on load.
- `.srt`/`.ass` conversion happens in the app cache, never inside the course folder (§4.4).

### 4.4 Subtitle Conversion Pipeline (Rust, no external binaries)
- Pure-Rust conversion; ffmpeg is not required or invoked.
- **Encoding detection**: honor UTF-8 / UTF-16LE / UTF-16BE BOM; otherwise try strict UTF-8; if invalid, detect with `chardetng` + decode via `encoding_rs`. If detection picks a legacy encoding, prefer `windows-1256` when the byte distribution is consistent with Persian/Arabic text; default fallback `windows-1252`.
- **SRT → VTT**: output valid WebVTT with `WEBVTT` header, dot decimal separators, and cue timestamps; preserve line breaks; escape/strip invalid constructs; strip UTF-8 BOM and HTML-unfriendly sequences. Best-effort parsing of malformed timing lines (skip bad cue with warning, never crash).
- **ASS/SSA → VTT (best effort)**: read `[Events]` `Dialogue:` lines, convert `H:MM:SS.cc` to WebVTT timestamps, strip `{...}` override tags and `\N`→line break; if parsing yields no cues, mark resource `convertible = false` (UI keeps it in the list with "Open with system").
- **Cache location**: `<AppDirs::new("co-learn").cache>/subtitles/<sha256(file_path + "|" + mtime_ms + "|" + size_bytes)>.vtt`. Cache is keyed by content identity, so changed files produce a new entry. Never write to the course folder.
- **VTT files** need no conversion; they are read as-is (UTF-8 normalization only if invalid bytes are present).
- **Cue loading for playback**: after conversion/cache, parse the VTT into `Vec<SubtitleCue { start_sec: f64, end_sec: f64, text: String }>` (render any inline `<...>` markup as plain text, unescape HTML entities, normalize line breaks, join simultaneous cues with newline). The player overlay renders active cues from this list using `Player::time()`; no browser `<track>` or native text-track API is used. Cue text is displayed with bidi-aware Rune text layout (RTL detection per cue for right alignment and correct shaping) with a high-contrast outline/shadow over the video surface.
- Conversion/parse errors return a structured error; the resource remains listed and openable with the system app.
- `clear_subtitle_cache()` deletes the cache directory contents (safe while no player is loading a subtitle).

## 5. Database

- Location: `AppDirs::new("co-learn")` data directory (`data/co-learn.db`). Fallback path resolution must be deterministic; the resolved DB path is shown read-only in Settings. (No env override in MVP; tests use a temp directory with `AppDirs::rooted`.)
- Connection setup per launch: `PRAGMA journal_mode = WAL;`, `PRAGMA foreign_keys = ON;`, `PRAGMA synchronous = NORMAL;`, `PRAGMA busy_timeout = 5000;`.
- One `Mutex<Connection>` inside the service layer; writes are serialized. Scans, subtitle conversion/parsing, PDF rasterization, and exports run on Rune background tasks (or `std::thread` via `rune::task::spawn`) and open a short transaction only for reads/writes; the UI thread never blocks on disk or heavy CPU work.
- **Migrations**: `schema_migrations` table; an ordered embedded array of SQL migrations (v1..vN) applied in a transaction, each recorded with `applied_at`. On startup, apply all pending migrations; if DB `schema_version` is newer than the app's latest, refuse to write and show an English error ("This database was created by a newer version of Co Learn.").
- **Backup** uses the SQLite online backup API (`rusqlite::backup`) to a temporary file then atomically renames to the destination — never a raw file copy while WAL is active. **Restore** validates the source is a readable SQLite DB with a supported schema, saves the current DB as `co-learn.db.bak` in the data directory, swaps files, and requires app restart; the UI asks the user to restart (or calls `restart_app`).

### 5.1 Schema (v1)

```sql
CREATE TABLE schema_migrations (
  version INTEGER PRIMARY KEY,
  applied_at TEXT NOT NULL
);

courses (
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL,
  root_path TEXT NOT NULL UNIQUE,
  description TEXT,
  cover_path TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  last_opened_at TEXT,
  metadata_json TEXT              -- reserved for course.json extras (unused in MVP UI)
);

chapters (
  id INTEGER PRIMARY KEY,
  course_id INTEGER NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  folder_path TEXT,               -- path relative to course root ("/"-separated); NULL = virtual chapter
  sort_index INTEGER NOT NULL,
  duration_sec INTEGER NOT NULL DEFAULT 0
);

videos (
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

notes (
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

bookmarks (
  id INTEGER PRIMARY KEY,
  video_id INTEGER NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
  timestamp_sec REAL NOT NULL,
  label TEXT,
  created_at TEXT NOT NULL
);

resources (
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

watch_sessions (
  id INTEGER PRIMARY KEY,
  course_id INTEGER NOT NULL REFERENCES courses(id) ON DELETE CASCADE,
  video_id INTEGER NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
  started_at TEXT NOT NULL,
  ended_at TEXT,
  duration_sec REAL NOT NULL DEFAULT 0,
  start_position_sec REAL,
  end_position_sec REAL,
  date_key TEXT NOT NULL             -- local YYYY-MM-DD at session start
);

settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
```

Constraints and notes:
- `notes.course_id` / `notes.chapter_id` are derived by the service layer from `video_id`; views never pass them.
- `resources.video_id` is nullable to allow future course-level resources, but MVP always sets it.
- `UNIQUE(video_id, file_path)` prevents rescan duplicates.
- The virtual chapter is identified by `folder_path IS NULL`; only one virtual chapter per course may exist (enforced in code inside the reconciliation transaction, plus `CREATE UNIQUE INDEX idx_chapters_virtual ON chapters(course_id) WHERE folder_path IS NULL`).
- `videos.file_path`, `resources.file_path`, and `courses.cover_path` store canonical absolute paths; `chapters.folder_path` stores a normalized `/`-separated path relative to the course root (never absolute, safe against root moves within a session and portable).
- Chapter matching (`course_id`, case-insensitive `folder_path`) and uniqueness are enforced in code inside the reconciliation transaction. Video/resource path uniqueness is enforced by the `UNIQUE` constraints above.
- A course root cannot be re-registered under another row (`courses.root_path UNIQUE`, canonicalized before insert).

Required indexes:
```sql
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
```

### 5.2 Settings Keys (whitelist)
`settings` stores JSON-encoded values. Allowed keys:
- `theme`: `"dark" | "light" | "system"` (default `"system"`)
- `shortcuts`: JSON object mapping action → key combo; validated against the default action list (§7.3), unknown actions/duplicates rejected with an English error
- `locale`: fixed `"en"` in MVP
- `close_confirmation`: fixed `"true"` in MVP (read-only; not user-editable)
- `db_path`: read-only informational value derived at runtime (not stored/editable)
- `window_state`: `{ width, height, x?, y?, maximized }` persisted on close (optional UI persistence)
- Unknown keys are rejected by `set_setting`.

## 6. Application Service Layer API

General rules:
- The UI calls plain Rust service functions/methods directly (no IPC, no remote commands, no URL protocol); there is no webview boundary. The service layer still validates every input and returns `Result<T, AppError>`.
- `AppError` is `{ code: AppErrorCode, message: String }` where `message` is a clear English message suitable for a toast. Internal details are logged, not leaked.
- All paths are canonicalized and checked to be inside a registered course root (except backup/restore/export destinations chosen by the user, which are validated as absolute paths and never inside any course root).
- IDs are used instead of raw paths wherever possible; view-facing DTOs omit absolute paths unless explicitly informational (e.g. Info tab shows the video path, Settings shows the DB path).
- `open_with_system(resource_id)` is **not** a general path API: it resolves the path from the DB by ID, verifies it is inside the course root, and only then calls Rune's `open_path`. Same rule for `open_course_folder(course_id)`.
- Long-running calls (scan, reconcile, subtitle convert/parse, PDF rasterize, export/backup/restore) are invoked off the UI thread; their completion updates state and requests a frame via the Rune waker (`Waker` / `AppHandle::update` / `poll`). Service functions are synchronous and testable without a UI.

### 6.1 Courses & Scanning
- `scan_course_folder(root_path: &Path) -> Result<CourseScanPreview, AppError>` — dry-run scan for import; no DB writes; includes `already_registered: bool`, warnings (English), counts, chapter tree.
- `confirm_course_scan(root_path: &Path) -> Result<Course, AppError>` — rescan + insert in one transaction (returns existing course with `already_exists` semantics if root already registered).
- `scan_course_update(course_id: i64) -> Result<CourseScanPreview, AppError>` — diff preview (added/removed/changed) against DB.
- `confirm_course_update(course_id: i64) -> Result<Course, AppError>` — rescan + apply reconciliation transaction.
- `list_courses() -> Result<Vec<CourseSummary>, AppError>` — id, title, root_path, cover available flag (cover image bytes/RGBA loaded separately by `load_cover_image(course_id)`; no URL scheme), total_watched_sec, total_duration_sec, remaining_sec, progress_pct (video completion %), time_progress_pct, unknown_duration_count, video_count, completed_count, last_opened_at, last_watched_video (title + video_id + position), last_watched_at.
- `get_course(course_id: i64) -> Result<CourseDetail, AppError>` — course metadata, stats, chapters with videos, resource badges summary, cover image.
- `update_course_metadata(course_id: i64, payload: CourseMetadataPatch) -> Result<Course, AppError>`
- `remove_course(course_id: i64) -> Result<(), AppError>` — deletes DB rows only (cascade); never touches files on disk.
- `mark_course_opened(course_id: i64) -> Result<(), AppError>` — updates `courses.last_opened_at`.
- `open_course_folder(course_id: i64) -> Result<(), AppError>` — opens course root in OS file manager via Rune `open_path`.
- `load_cover_image(course_id: i64) -> Result<Option<CoverImage>, AppError>` — validates `cover_path` inside root, reads and decodes image bytes into an RGBA image for Rune's image cache; returns `None` when no cover.
- `list_resources(video_id: i64) -> Result<Vec<Resource>, AppError>` — id, kind, language, is_primary, display_name, in_app_viewable, convertible (for subtitle), plus safe display metadata; paths stay internal.
- `open_with_system(resource_id: i64) -> Result<(), AppError>` — for `pptx`, `other`, and unconvertible `ass` (and PDF/other fallback on viewer failure).
- `get_video(video_id: i64) -> Result<VideoDetail, AppError>` — video row + chapter/course info + validated local file path for `Player::file` + subtitle candidates + notes/bookmarks counts + resources.
- `report_video_duration(video_id: i64, duration_sec: f64) -> Result<VideoDurationResult, AppError>` — stores/updates duration when previously unknown (or when the new value differs and old was unknown/0); recomputes chapter/course totals and completion threshold; rejects `<= 0` or non-finite.
- `update_video_progress(video_id: i64, position_sec: f64, duration_sec: Option<f64>, watched_delta_sec: f64) -> Result<VideoProgress, AppError>` — see §10 for clamping/session/completion rules; returns new `last_position_sec`, `watched_sec`, `completed`, `completed_at`, `progress_pct`.
- `set_video_completed(video_id: i64, completed: bool) -> Result<VideoProgress, AppError>` — manual completion toggle per §10.2.

### 6.2 Notes & Bookmarks
- `create_note(video_id: i64, timestamp_sec: Option<f64>, content_html: &str, content_text: &str, title: Option<&str>) -> Result<Note, AppError>` — service sets `course_id`, `chapter_id` from `video_id`, sanitizes HTML (§8.3), sets timestamps.
- `update_note(note_id: i64, payload: NotePatch) -> Result<Note, AppError>` — HTML sanitized; `updated_at` refreshed.
- `delete_note(note_id: i64) -> Result<(), AppError>`
- `list_notes(filter: Option<NoteFilter>) -> Result<Vec<Note>, AppError>` — ordered by video's course/chapter/video order then `timestamp_sec ASC`; `query` searches `content_text` and `title` case-insensitively.
- `create_bookmark(video_id: i64, timestamp_sec: f64, label: Option<&str>) -> Result<Bookmark, AppError>`
- `delete_bookmark(bookmark_id: i64) -> Result<(), AppError>`
- `list_bookmarks(video_id: i64) -> Result<Vec<Bookmark>, AppError>`

### 6.3 Player Resources & Subtitles
- `load_subtitle_track(resource_id: i64) -> Result<SubtitleTrack, AppError>` — converts/caches VTT per §4.4 if needed and returns parsed `{ resource_id, language, label, cues: Vec<SubtitleCue> }`; conversion errors are structured and leave the resource openable with the system app. (`convert_subtitle_to_vtt(resource_id) -> CachedSubtitle { cache_path }` may exist internally for caching/tests.)
- `load_text_resource(resource_id: i64) -> Result<TextDocument, AppError>` — for `txt`/`markdown`: validates inside root, decodes text (BOM/UTF-8/chardetng fallback, cap 5 MiB with truncation flag), returns text for rendering.
- `open_pdf_document(resource_id: i64) -> Result<PdfDocumentHandle, AppError>` — validates inside root, loads bytes via PDFium off the UI thread, returns page count and metadata handle.
- `render_pdf_page(document: &PdfDocumentHandle, page_index: usize, scale: f32) -> Result<PdfPageImage, AppError>` — rasterizes the page off the UI thread to RGBA pixels for Rune image rendering; bounded edge/pixel limits; PDFium errors become user-safe errors.
- `clear_subtitle_cache() -> Result<(), AppError>` — deletes cached VTT files (safe to call while idle).

### 6.4 Statistics
- `get_stats(range: StatsRange) -> Result<StatsResponse, AppError>`
  - `StatsRange`: `{ granularity: "daily" | "weekly" | "monthly" | "yearly", anchor_date: "YYYY-MM-DD" }` (anchor optional, defaults today local).
  - Response: summary cards `total_watch_sec`, `this_week_sec`, `this_month_sec`, `current_streak_days`, `comparison_pct` vs previous equivalent period, `series: { date_key, seconds }[]` for the selected granularity (daily = last 30 days; weekly = last 12 Monday-based weeks; monthly = last 12 months; yearly = all years with data), `by_course: { course_id, title, seconds }[]`, `course_progress: { course_id, title, progress_pct, watched_sec, total_sec }[]`.
  - "Today"/"this week"/"this month" use local timezone and Monday week start (§2).
- `get_continue_watching() -> Result<Vec<ContinueWatchingItem>, AppError>` — in-progress videos (`completed = 0`, `last_position_sec > 0`) ordered by `last_watched_at DESC`, limit 5, with course/chapter titles and progress %.

### 6.5 Settings, Backup, Export, Window
- `get_settings() -> Result<AppSettings, AppError>` — theme, shortcuts (defaults filled), db_path, app_version.
- `set_setting(key: &str, value_json: &str) -> Result<AppSettings, AppError>` — whitelist validation per §5.2.
- `backup_database(destination_path: &Path) -> Result<(), AppError>` — online backup API; destination must be absolute, outside course roots, and is chosen via Rune's native `save_file` dialog. Overwrite confirmation is handled by the picker/UI.
- `restore_database(source_path: &Path) -> Result<(), AppError>` — validates and stages restore, current DB saved to `co-learn.db.bak`; caller must call `restart_app`.
- `export_notes(course_id: i64, format: ExportFormat, destination_path: &Path) -> Result<ExportResult, AppError>` — `md`: UTF-8 Markdown grouped by chapter → video → timestamped notes (timestamps as `[HH:MM:SS]`); `json`: notes array with metadata. Destination must not be inside the course folder; chosen via `save_file` dialog.
- **Window actions** are handled with Rune's `Tx` APIs in the UI layer (no custom IPC commands): `tx.minimize()`, `tx.toggle_maximized()`, `tx.toggle_full_screen()` / `tx.set_full_screen(bool)`, `tx.drag_window()`, `tx.close_window()`. `window_close_confirmed` is an app function invoked from the confirmation modal that persists `window_state`, closes the active watch session, and calls `tx.close_window()` (dirty close is intercepted first, §9).
- `restart_app()` — stages a relaunch by spawning the current executable (`std::env::current_exe()` with the same args) and then exiting the current process cleanly (persist state, close watch session, flush WAL via normal SQLite close). Used after restore if the user chooses Restart.
- `get_window_state()` and restore at startup are internal; persisted under `settings.window_state`.

## 7. UX and Main Screens

### 7.0 Global
- **English UI throughout**; all labels, toasts, errors, confirmations, tooltips, empty states, and warnings are English and come from `src/ui/strings.rs`. No Persian UI chrome.
- Custom native titlebar (Rune `Titlebar`/`Chrome` API): app icon + "Co Learn" title, Minimize, Maximize/Restore, Fullscreen, Close; draggable titlebar; double-click toggles maximize.
- Close is always intercepted via Rune's `App::on_close_request` returning `CloseResponse::Defer`: show a confirmation modal (English). If a video is playing, the message warns that playback is in progress. Cancel keeps the window open; Confirm calls `window_close_confirmed` (persists state, final progress/session close, then `tx.close_window()`). System close paths (Alt+F4, titlebar X, OS close) go through the same hook.
- Global loading skeletons for async views (Rune-kit `Skeleton`/`Spinner`); every failed service call shows an English error toast with retry where meaningful.
- All screens have empty, loading, and error states. No dead buttons or placeholder UI.
- Theme switch (Dark / Light / System) persisted via `settings.theme`; resolved and applied in `App::init`/first view from the loaded settings so there is no flash; smooth transition via Rune motion (reduced motion respected).
- Course root path is read-only; never exposed for editing in the UI.

### 7.1 Course Library
- Header with title, "Add Course" button, theme switch.
- "Add Course" opens Rune's native folder picker (`Tx::open_folder`) → runs `scan_course_folder` off the UI thread → scan preview modal (title, chapters/videos/resources counts, warnings, optional `course.json` info) → Confirm → `confirm_course_scan` → navigate to course page.
- Per-course card:
  - title and cover (decoded cover image or generated gradient placeholder if no cover)
  - progress percentage + progress bar
  - total / watched / remaining time (English formatting)
  - last watched video (title + position) or "Not started"
  - Continue button (opens Player at saved position; if no last video, opens first uncompleted video)
  - three-dot menu: Update Structure, Open Folder, Remove (confirm modal; removes from library only, files untouched)
- Empty state with a clear CTA to add the first course.
- Stagger animation for card entry (Rune springs; disabled under reduced motion).
- Cards sorted by `last_opened_at DESC` then title Natural Sort.

### 7.2 Course Page
- Header with title, progress ring (`ProgressCircle` or custom), Update Structure button (runs preview → confirm modal showing added/removed counts).
- Stat cards: total time, watched, remaining, video count, completion %.
- Chapters as an accordion with height animation; open/closed state kept in `AppState` (session only).
- Each video: title, duration, completion status, resource icons (subtitle/pdf/md/txt/pptx/other), progress %.
- Clicking a video opens the Player. Completed videos show a checkmark; manual toggle via context menu ("Mark completed" / "Mark unfinished").
- Unknown-duration videos show `—` until metadata loads.

### 7.3 Player
Layout:
- Video area: Rune `Player` surface (`El::video`) with custom controls drawn natively
- Progress bar with markers for notes and bookmarks
- Side panel with tabs: Notes / Resources / Info
- Floating "Add Note" button when the video is paused (spring animation)
- Show the current timestamp in the note editor; creating a note captures the timestamp at click time and pauses playback (paused state is required to show the button)
- Note editor: Rune native rich text editor (`rune-edit` `TextEdit` via `rune-kit` `TextArea` rich mode) supporting Bold, Italic, Underline, Strikethrough, Code, Links, Headings, Lists, Quote, Code block, Undo/Redo; autosave (debounce 800 ms) + confirmation toast; edits to an existing note update in place; Persian/Arabic content in notes renders bidi-correct
- Clicking a note or bookmark seeks to that timestamp and highlights it
- Controls: Play/Pause, ±5s, speed 0.75x–2x (0.75, 1, 1.25, 1.5, 1.75, 2 via `Player::set_rate`), Volume (mute + slider via `set_muted`/`set_volume`), Fullscreen, Focus Mode
- Subtitles: on/off ("Off") + language picker; uses `load_subtitle_track` cues; overlay rendered at the bottom of the video area with readable outline/shadow, per-cue RTL detection, bidi shaping, and font fallback (Vazirmatn for Arabic script, Inter for Latin); updates as playback time advances (polled from `Player::time()`)
- Resources tab: in-app preview via modal:
  - PDF via PDFium page viewer (prev/next, page N of M, zoom fit/in/out; loading/error states; fallback "Open with system")
  - Markdown via `rune-kit` `Markdown` (raw HTML dropped)
  - TXT plain text
  - Subtitle files listed but not previewed
  - PPTX/other show "Open with system"
- Info tab: file path (read-only), duration, progress, completed toggle
- Next/previous video navigation at end of video (if any), with a manual "Next video" button.

Keyboard shortcuts (defaults; editable in Settings → shortcut management, stored in `settings.shortcuts`):

| Action | Default | Scope |
|---|---|---|
| Play/Pause | Space | player (not in input/editor) |
| Seek back/forward 5s | ← / → | player (not in input/editor) |
| Volume up/down | ↑ / ↓ | player (not in input/editor) |
| Mute | M | player (not in input/editor) |
| Fullscreen | F | player |
| New note | N | player (pauses + focuses editor) |
| Exit fullscreen / Focus Mode / modal | Esc | global |
| Save note | Ctrl/Cmd+Enter | note editor |

Shortcut handling rules:
- Use Rune key handling (`.on_key` / key layers / `AppSpec::on_key`). When focus is inside a text input, text area, or rich editor, all single-key player shortcuts are disabled (except Esc and Ctrl/Cmd+Enter in the editor).
- Conflicts are rejected when saving shortcut settings; reset-to-defaults provided.

Playback/state rules:
- On open: create `Player::file(path)` (validated inside course root), resume at `last_position_sec` unless within 5 seconds of the end (rule: if `completed = 1` and position >= duration − 5s, start at 0). Seek only after duration is known/loaded; queue seek until then if necessary.
- Save progress every 5 seconds while playing and on pause/seek/ended/unmount/window-close. Use a `poll` function to watch `Player::state()`/`time()` and trigger periodic saves.
- Unknown duration: when `Player::duration()` becomes available (after load), call `report_video_duration(video_id, duration)`. If the backend cannot determine duration, keep showing `—` and retry on next open.
- End of video: mark position at end, send final progress; service handles completion (§10).
- `Player` exposes the file directly (no URI scheme); UI receives only a validated path from `get_video`, never browses the filesystem itself.
- Books/note markers: notes/bookmarks sorted by timestamp are drawn on the progress bar; click seeks via `Player::seek`.
- Focus Mode hides titlebar and non-essential chrome/panel with animation; Esc exits.
- Playback errors (missing file, unsupported codec) pause the controls and show an English inline error with retry/open-with-system where applicable.

### 7.4 Statistics
- Stat cards:
  - total watch time
  - this week (Monday–Sunday local)
  - this month
  - daily streak (consecutive local days with > 0 watch time, ending today or yesterday)
  - comparison vs. previous period (this week vs last week, this month vs last month; show `—` when previous is 0)
- Charts:
  - daily / weekly / monthly / yearly granularity tabs showing series from `get_stats`, rendered with native `rune-kit` `LineChart`/`BarChart`
  - time distribution across courses: horizontal bar list / `BarChart` (no donut required)
  - per-course progress: `BarChart`/bar rows
- Count-up animation for numbers and draw animation for charts using Rune motion; respect reduced motion.

### 7.5 Settings
- Theme: Dark / Light / System
- Database path (read-only display; copy button via Rune clipboard support)
- Backup / Restore (destination/source via Rune native file dialogs; restore triggers restart prompt → `restart_app`)
- Shortcut management (list of actions + current keys, edit/validate/reset)
- Close confirmation: fixed enabled in MVP (shown disabled with explanation)
- Clear subtitle cache (with confirmation and success toast)
- App version
- About/credits (bundled fonts, PDFium license notice)

## 8. Security, File Access, and Data Integrity

### 8.1 Filesystem Boundaries
- All filesystem access lives in the Rust service layer. There is no webview and no JS/remote content runtime; nothing outside the app can call file APIs.
- Course scan/read: read-only. Never create, modify, rename, or delete anything inside a course folder (including temporary files).
- Path validation helper `resolve_within(root: &Path, candidate: &Path) -> Result<PathBuf, AppError>`:
  1. Canonicalize both root and candidate (reject nonexistent files).
  2. Reject if candidate is not under root (component-wise prefix check, not string `starts_with`).
  3. Reject `..`, absolute, or symlink-escaping components; symlinks inside course roots that resolve outside root are rejected.
- Service functions validate that any DB-derived path is still inside its course root before reading/opening/playing/rendering (protects against tampered DB rows).
- `open_with_system` only opens resources belonging to the DB and inside the course root; backup/restore/export validate destinations and explicitly forbid writing inside any registered course root.
- File dialogs (`Tx::open_folder`/`open_file`/`save_file`) only return paths to the service layer for validation; the UI never uses a path directly for file I/O.
- App data lives under `AppDirs::new("co-learn")`: `data/` (database, backup), `cache/` (subtitle VTT cache, image cache), `logs/` (`co-learn.log`). Only these locations are written, plus explicit user-chosen backup/export destinations.

### 8.2 Native Media Playback
- Video plays from local files through `rune-media-av` `Player`; no HTTP server, no custom URL scheme, no `assetProtocol`, no transcoding.
- Validate the resolved file path inside the course root before constructing `Player::file`; missing/unreadable files return an English error without leaking raw paths to toast text.
- **Linux**: Rune loads GStreamer 1.0 at runtime (`libgstreamer-1.0.so.0`, `libgstapp`, `libglib`, `libgobject`, `libgstvideo`; plugins for H.264/AAC/MKV/WebM etc. come from the system's GStreamer plugins). The `.deb` package declares runtime dependencies on GStreamer runtime + good/bad/ffmpeg plugins; the AppImage documentation notes that the host needs GStreamer runtime/plugins (no `bundleMediaFramework` equivalent is provided by `rune bundle`; if CI can bundle GStreamer into the AppDir it must be validated and documented, otherwise the AppImage relies on host GStreamer). Missing runtime libraries/plugins surface as a clear English playback error with a hint (Rune reports `PlayerState::Failed`).
- **Windows**: Media Foundation/WASAPI via Rune's Windows media feature. Formats/codecs supported depend on the OS-installed codecs (H.264/AAC MP4 baseline); unsupported files show an English error. No codec packs are bundled.
- **PDFium**: bundled shared library loaded from app resources; its path is resolved from the app resource directory, not from user input. Parse untrusted PDFs off the UI thread with bounded size/page limits; PDFium failures surface as a safe error and offer "Open with system". Keep the pinned PDFium version documented and checksum-verified in CI.
- **Subtitles**: conversion runs in-process on decoded bytes from validated paths; never executes subtitle content; cue markup is stripped/rendered as plain text (no HTML/script execution).

### 8.3 HTML / Markdown Sanitization and Links
- Note `content_html` is sanitized on write in Rust with an allowlist matching the editor's output: `p, br, strong, em, u, s, h1-h3, ul, ol, li, a[href], code, pre, blockquote, hr` and plain attributes only where required (`href` on `a`); `javascript:` / `data:` / `vbscript:` links rejected; other tags/attributes/handlers/styles/iframes/images stripped. On load, sanitized HTML is imported into `TextEdit`; plain text is derived/stored in `content_text`.
- Links in notes and Markdown are opened only through `Tx::open_url` after scheme validation (`http`, `https`, `mailto`); relative/internal links are ignored or resolved only for in-app navigation if ever implemented (not in MVP).
- Markdown files are rendered with `rune-kit`'s native `Markdown` component; raw HTML is dropped by default (`html_as_text` off) and never executed. No remote images are fetched (offline app; images in markdown are shown as missing/placeholder or not loaded).
- Because the app has no webview, there is no CSP/HTML execution surface; these checks remain to keep exports/imports clean and prevent dangerous links or embedded active content.

### 8.4 Toasts / Error Messages / Logs
- All service errors surface as English toast messages; error codes map to human-readable messages in one place (`src/ui/strings.rs`). Log technical details to `<AppDirs logs>/co-learn.log` (rotating or size-capped). Never log silently dropped errors.

## 9. Window and Controls
- Window is resizable; default size 1280×800, minimum 960×600 (`AppSpec` size/min_size + `Tx::set_window_size_limits`).
- Custom native titlebar using Rune's `Titlebar`/`Chrome` API (no OS default chrome in the content area): drag region, double-click maximize, buttons Minimize, Maximize/Restore, Fullscreen, Close. Use `tx.minimize()`, `tx.toggle_maximized()`, `tx.toggle_full_screen()`, `tx.drag_window()`.
- Close always shows an English confirmation modal. If a video is playing, the confirmation text warns about it. Intercept system/window close with `App::on_close_request` → `CloseResponse::Defer` (commit a state change that opens the modal); on Confirm call `window_close_confirmed` (persist window state, close session, `tx.close_window()`). Per Rune semantics, `Tx::close_window()` bypasses the close request, so it is used only after confirmation.
- Fullscreen via Rune window APIs; exit with Esc; sync state when the OS exits fullscreen (observe `window_maximized()`/fullscreen state as available; update icon accordingly).
- Focus Mode: hide non-essential panels and controls with a smooth animation; Esc exits.
- Window state (`window_state` setting) persisted on confirmed close and restored on next launch (reasonable bounds clamped to visible display).

## 10. Progress, Sessions, Completion, and Statistics Rules

### 10.1 Progress Updates
- The player poll calls the progress service at most every 5 seconds while playing, plus on pause, seek end, `ended`, screen unmount, and before window close. `position_sec` is `Player::time()`; `watched_delta_sec` is media seconds actually played since the previous call (wall time × playback rate, only while playing, only when the previous state was playing and no seek jump > 2s occurred; speed > 1 counts media seconds, i.e. speed 2x for 5s = 10 media seconds). Use `Player::rate()`/`is_playing()` and position deltas to compute this.
- Service clamps: ignore non-finite/negative values; `watched_delta_sec` capped at 15 seconds per call; `position_sec` clamped to `[0, duration_sec]` when duration known; `watched_sec` clamped to `duration_sec` when duration known, otherwise capped at `watched_sec + clamped_delta`.
- `last_position_sec` always updates to `position_sec` (even if delta is 0). `first_watched_at` set on first positive watched delta or first position > 0; `last_watched_at` updated on every progress call.
- A `watch_sessions` row is opened when a progress call arrives with `watched_delta_sec > 0` and there is no recent session: reuse the latest session for the same video if its `ended_at` is within 60 seconds of now (extend `ended_at = now`, update `end_position_sec`, add duration); otherwise create a new session with `started_at = now − delta`, `start_position_sec = position_sec − delta`, `date_key = local date of started_at`. `duration_sec` accumulates clamped deltas. On pause/ended/close, send a final call (delta as appropriate); sessions with no updates for 60 seconds are treated as closed on the next update (set their `ended_at` to last known; a startup cleanup task closes sessions older than 10 minutes by setting `ended_at = started_at + duration_sec`).
- Crash safety: progress writes are individual transactions; an interrupted session retains accumulated `duration_sec`.

### 10.2 Completion
- `completed` becomes `1` automatically when duration is known and `watched_sec >= 0.9 * duration_sec` (and `completed_at` set to now). This is checked in the same transaction as progress/duration updates.
- Auto-completion never flips completed back to 0.
- Manual `set_video_completed(video_id, completed: bool)`: setting `true` sets `completed = 1` and `completed_at = now` (if null); setting `false` sets `completed = 0` and `completed_at = NULL` while keeping `watched_sec`/position.
- Auto-completion only fires when the threshold is crossed from below during a progress update (`watched_sec` increases from `< 0.9 * duration` to `>= 0.9 * duration`). Since `watched_sec` is clamped at duration and never decreases, a manual un-complete remains un-completed until the user manually marks it complete again.
- `progress_pct = duration_known ? min(100, round(watched_sec / duration_sec * 100)) : 0` for stats; player position bar uses `last_position_sec`.

### 10.3 Statistics
- Daily/weekly/monthly/yearly buckets sum `watch_sessions.duration_sec` by `date_key`. A session belongs entirely to its start `date_key` (sessions rarely cross midnight; documented behavior). Weekly buckets are Monday–Sunday.
- Total watch time = sum of all sessions.
- Total course time = sum of known `videos.duration_sec`; unknown-duration videos are reported separately as `unknown_duration_count` and excluded from the total; the UI shows `—` where totals are incomplete.
- Completion % per course = completed videos / total videos: use **video completion percentage** `completed_count / video_count`, and separately show time progress `watched_sec / total_known_sec`; both in CourseSummary/CourseDetail.
- Daily streak = number of consecutive local days ending today (or yesterday if today has no watch time) with total `duration_sec > 0`.
- Comparison % = `(current - previous) / previous * 100`, `null` when previous = 0 (UI shows `—`).

## 11. Motion and Micro-interactions
- Smooth screen transitions
- Stagger for cards and lists
- Accordion with height animation
- Player controls fade/slide
- Add Note button spring animation
- Toasts with motion
- Animated progress bar
- Smooth theme transition
- Chart draw animation
- Gentle hover + active scale on buttons
- Switch / checkbox micro-interactions
- Implement with Rune's spring/motion primitives (`motion` tokens, retained spring tracks, `Live<T>` for high-frequency values); do not animate layout properties when transform/opacity suffices
- Respect Rune's reduced-motion environment (`reduce_motion`): disable transforms/springs, keep opacity transitions
- Keep animations GPU-friendly and smooth on low-end machines

## 12. CI/CD
Workflow: `.github/workflows/release.yml`

Triggers:
- push tag `v*`
- workflow_dispatch

Matrix:
- `ubuntu-22.04`
- `windows-latest`

Steps:
1. checkout
2. setup Rust stable (with cargo cache)
3. install Linux prerequisites (Linux only): `libxkbcommon0 libwayland-client0 libxkbcommon-x11-0 mesa-vulkan-drivers` (runtime dlopen libs for tests/windows), GStreamer runtime + plugins for media smoke tests (`libgstreamer1.0-0 libgstreamer-plugins-base1.0-0 gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav`), `appimagetool` for bundling; verify with `rune doctor`. Windows runner uses MSVC toolchain and available Windows SDK `makeappx`/`signtool` as needed by `rune bundle`.
4. `cargo fmt --check`
5. `cargo clippy --workspace --all-targets -- -D warnings`
6. `cargo test --workspace` (Rust unit/integration + Rune headless runtime/snapshot tests; no display server required)
7. `rune check` (verifies Rune git URL/rev, patch list, `Cargo.lock` alignment)
8. build release binary
9. `rune bundle` for the platform's formats:
   - Windows: `win-setup`, `msix` (and optionally `win-zip`)
   - Linux: `deb`, `appimage`
   Capture `<stem>.bundle.json` receipts.
10. upload artifacts
11. on tag: create GitHub Release with artifacts attached

Artifacts:
- Windows: `.msix`, `win-setup` self-extracting `.exe`
- Linux: `.AppImage`, `.deb`

Notes:
- `Cargo.lock` and the exact Rune revision pin (`.rune-pin.json`/manifest + any required `[patch.crates-io]` lines aligned to the same URL and rev) are committed; `rune check` must pass in CI.
- No Node/npm/TypeScript/Vitest steps exist.
- Release creation only on tag pushes; `workflow_dispatch` builds artifacts without a release.
- PDFium binaries are vendored or fetched from a pinned release with a verified SHA-256 during build, then bundled as app resources.

## 13. Suggested Project Structure
```text
co-learn/
├── src/
│   ├── main.rs                  # entry: App::new(AppSpec), startup (open DB, migrate, restore window state)
│   ├── app.rs                   # AppState, actions/reducer, AppSpec wiring, poll/waker, close-request hook
│   ├── ui/
│   │   ├── strings.rs           # all English user-facing strings + error-code messages
│   │   ├── theme.rs             # Co Learn Kit tokens (light/dark/system), fonts
│   │   ├── widgets.rs           # reusable views: StatCard, ProgressRing, ResourceBadge, NoteEditor, ConfirmModal, Toast wrapper, Titlebar
│   │   ├── library.rs
│   │   ├── course.rs
│   │   ├── player.rs
│   │   ├── stats.rs
│   │   └── settings.rs
│   ├── services/
│   │   ├── courses.rs           # scan/confirm/reconcile, library, metadata, cover loading
│   │   ├── notes.rs             # notes, bookmarks, export
│   │   ├── progress.rs          # progress/sessions/completion, duration reporting
│   │   ├── stats.rs             # stats queries, continue-watching
│   │   ├── settings.rs          # settings whitelist, shortcuts validation, backup/restore, restart
│   │   └── media.rs             # Player-facing subtitle loading/cues, text/markdown loading, PDFium, open-with-system
│   ├── db/                      # connection, migrations, repositories, backup/restore
│   ├── scanner/                 # walker, natural sort, course.json, reconciliation
│   ├── resources/               # resource detection, subtitle conversion/encoding, VTT cue parser, cache
│   ├── pdf/                     # PDFium loader, page rasterization worker
│   ├── security/                # resolve_within, HTML sanitization, link validation
│   ├── models.rs                # DTOs, AppError, enums
│   └── format.rs                # English date/number/duration formatters
├── assets/
│   ├── fonts/                   # Inter, Vazirmatn (bundled, include_bytes!)
│   └── pdfium/                  # pinned PDFium binaries per platform (or staged by bundle script)
├── tests/                       # integration tests (db, scanner, subtitles, progress, stats, security, pdf, UI headless)
├── .github/workflows/release.yml
├── Cargo.toml
├── Cargo.lock
├── .rune-pin.json               # Rune pin metadata (when generated/used by rune CLI)
├── PROJECT_SPEC.md
└── README.md
```

## 14. Testing and Verification
- **Rust service tests (mandatory):**
  - scanner: folder tree → chapters/videos, hidden/system ignore, symlink skip, case-insensitive extensions, virtual Uncategorized chapter ordering
  - natural sort: Persian digits (`ساعت ۲` before `ساعت ۱۰`), leading zeros, mixed Persian/Latin, case folding, tie-breaks
  - resource detection: base match, language tags, case-insensitivity, primary selection precedence, duplicate prevention
  - subtitle conversion: UTF-8, UTF-16 BOM, windows-1256 Persian sample, SRT → VTT structure, ASS best-effort and failure path, cache key invalidation on mtime/size change; VTT cue parser (timings, multiline, simultaneous cues, tags stripped/entities, bidi flags)
  - migrations: fresh DB → latest schema; each upgrade path; newer-version refusal
  - reconciliation: add/remove/move files, progress preservation, cascade deletion of notes/bookmarks/resources/sessions
  - progress/sessions: delta clamp, session reuse/expiry, completion threshold 0.9, manual uncomplete behavior, duration reporting recomputing chapter totals
  - stats: Monday-week bucketing, streak calculation, month/year boundaries, comparison null handling
  - security: `resolve_within` traversal/symlink rejection, `open_with_system` DB path validation, HTML sanitization allowlist, link scheme validation, Markdown raw HTML dropped
  - media support: subtitle cue selection at given times, text decoding/caps, PDFium unavailable/failure handling with injected fake/error renderer, missing/out-of-root file rejection
  - backup/restore: online backup consistency, restore validation/staging
- **Rune headless UI tests (mandatory):** use Rune's headless `Runtime` / `App::headless_runtime` and `--snap`/`--tree` tooling where useful:
  - formatters (English dates, durations, numbers), shortcut conflict validation, progress-watcher delta logic (pure function), stats mapping, subtitle overlay active-cue selection
  - key views render headlessly and contain expected elements/roles: library empty state, course page stats, settings, player controls, scan preview modal, close confirmation modal (`on_close_request` Defer behavior), settings changes
  - snapshot baselines for the main screens (light/dark), checked for no panic and stable element tree
- **CI runs all of the above** (§12). Manual MVP checklist covers actual playback of mp4/mkv/webm, subtitle overlay display (including Persian RTL lines), PDF/MD/TXT viewing, note rich text + bidi content, window controls, close confirmation, fullscreen, Focus Mode, backup/restore, export, and packaging install on Windows/Linux.

## 15. MVP Acceptance Criteria
1. The user can add a course folder via Rune's native dialog, preview the scan, and the app auto-scans chapters, videos, and resources without any dataset file.
2. The scanned structure is stored in SQLite and persists across restarts; adding the same root twice does not duplicate it.
3. The Update Structure action shows added/removed counts and adds new files, updates titles/order, and removes deleted ones without losing progress on existing videos.
4. Video plays via Rune's native `Player` from the validated local file with custom controls; playback position and watched time are saved and restored.
5. Unknown durations are reported after player metadata loads and shown in totals; chapter durations update.
6. The user can pause and create a timestamped rich-text note in the native editor; notes persist, are listed, and clicking one seeks to its timestamp.
7. Autosave updates/creates notes with a confirmation toast; notes can be deleted.
8. Bookmarks can be created/deleted and appear as markers; clicking seeks.
9. `.srt` / `.vtt` / best-effort `.ass` subtitles are detected, converted/cached, listed with a language picker, and rendered as a timed overlay with correct RTL/bidi for Persian/Arabic cues.
10. PDF renders in-app via PDFium; MD/TXT open in-app; PPTX/other open with the system app.
11. Daily / weekly (Monday-based) / monthly / yearly stats, stat cards, streak, comparison, course distribution, and per-course progress are shown with native Rune charts.
12. English UI throughout: Dark/Light/System modes, resize, maximize, minimize, fullscreen, Focus Mode, and close-with-confirm all work; playing state triggers the warning message; no Persian UI strings remain.
13. Core motion and micro-interactions are implemented with Rune springs/motion and respect reduced motion.
14. Settings work: theme, read-only DB path, backup/restore (with restart), shortcut management with conflict validation, clear subtitle cache.
15. Backup produces a consistent SQLite backup while WAL is active; restore validates and restores with restart.
16. All filesystem access lives in the Rust service layer; course folder is never modified; path traversal and out-of-root access are rejected; note HTML/markdown/link sanitization is enforced; the app makes no network requests and has no webview.
17. GitHub Actions passes `rune check`, tests, and produces Windows (`.msix`, `win-setup` `.exe`) and Linux (`.deb`, `.AppImage`) artifacts.

## 16. Out of Scope for MVP
- Accounts and cloud sync
- DRM
- Video transcoding
- Editing course files
- Mobile
- Online streaming / remote media URLs
- Speech-to-text
- Course folder watching (live file-system watch); updates are manual via Update Structure
- Reading course.json artwork beyond a single cover image
- PDF text selection/search (page raster viewing only in MVP)
- Donut charts (use bar breakdown)
- Auto-update / telemetry

## 17. Instructions for the Coding Agent
- Read Rune's `README.md`, `crates/rune/README.md`, `ARCHITECTURE.md`, and `REACT.md` before writing UI code; start from the repo's examples (`examples/hello`, `examples/video-player`, `kit-gallery`) and match the pinned revision's APIs. Rune is pre-release: pin one exact revision and do not mix revisions/URLs across dependencies or patches.
- Build one complete vertical slice first: add course → scan → persist → display → play → subtitle overlay → note. Check UI work headlessly (render/snapshot/element tree); use `.key(..)` consistently and enable strict keys in tests.
- Do not ship placeholder UI or dead buttons. Views are pure functions of state; mutate `&mut AppState` in handlers/reducers; never block the UI thread on I/O or CPU work (use Rune tasks/worker + waker/poll).
- All filesystem access goes through the Rust service layer; never expose raw paths to views when an ID suffices. Validate paths for security and prevent path traversal; never write anything inside the course folder.
- Show errors with clear English messages from `AppError`; log technical details. All UI strings belong in `src/ui/strings.rs`; UI is English and LTR while content text may be Persian/Arabic and must remain bidi-correct.
- Keep modules separated: `db`, `scanner`, `services`, `resources`, `pdf`, `security`, `ui`.
- Have database migrations from day one; every schema change adds a migration, never edits v1 in place after release.
- Use `Player` local-file playback; render subtitles from parsed cues as an overlay (native text tracks are web-only). Use PDFium for in-app PDF rendering on Linux/Windows. Tuple of allowed libraries: `rune`, `rune-kit`, `rusqlite` (bundled), `serde`/`serde_json`, `chrono`/`time`, `unicode-normalization`, `encoding_rs`, `chardetng`, `sha2`, `pdfium-render`. No network/HTTP crates for app features.
- Write Rust tests for the scanner, natural sort, resource detection, subtitle conversion/cues, progress/session rules, stats bucketing, security validation, PDF failure paths, and migrations, plus Rune headless UI tests/snapshots for key views.
- Build reusable views in `src/ui/widgets.rs`: `StatCard`, `ProgressRing`, `ResourceBadge`, `NoteEditor`, `ConfirmModal`, `Titlebar`, `Toast` wrapper.
- Commit `Cargo.lock` and the Rune pin; keep `rune check`, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `rune bundle` green in CI.
