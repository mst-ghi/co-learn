# Architecture

Co Learn is a single-process, native Rust desktop application built on [Rune](https://github.com/anomalyco/rune). It has no webview, no JavaScript bundle, no local server, and no network layer. The UI is described declaratively in Rust, state lives in one owned struct, and all persistence/filesystem logic sits behind a validated service API.

## Core stack

| Concern | Choice |
| --- | --- |
| UI framework | Rune (pinned git revision), `rune-kit` widgets (`markdown`, `chart` features) |
| Rendering / layout / text | Rune native renderer, inter/native spring motion, Inter + Vazirmatn fonts via `include_bytes!` |
| State | One `AppState`; pure `view(s: &AppState, cx: &mut Cx<AppState>) -> El`; actions mutate `AppState` |
| Database | `rusqlite` (bundled SQLite, `backup` feature), WAL mode, foreign keys ON |
| Video playback | Rune media `Player` on local files with custom overlay controls |
| Subtitles | Pure-Rust decoding/conversion to VTT + in-process cue parser + overlay rendering |
| Notes | Rune rich text editing (`TextEdit`), sanitized HTML + plain text storage |
| Charts | `rune-kit` line/bar charts |
| PDF | `pdfium-render` + bundled PDFium shared library per platform |
| Security helpers | `ammonia` sanitization, canonical path containment, URL allowlist |

Constraints encoded in the repo:

- `src/main.rs` starts with `#![forbid(unsafe_code)]`.
- Lockfiles (`Cargo.lock`) and the Rune pin (`.rune-pin.json`) are committed.
- No HTTP client, no CDN, no telemetry dependency.

## Layer map

```text
main.rs
  └─ Rune App::new(AppSpec)
       ├─ scenes (library, course, course-menu, player, stats, settings)
       ├─ fonts + app icon
       └─ lifecycle hooks: setup, poll, on_key, on_close_request, on_close
                │
                ▼
app.rs  (AppState, Screen, Modal, actions, keyboard, polling)
  │   owns domain/app state and calls service methods
  │   triggers UI re-render through state mutation
  ▼
ui.rs   (pure view functions, widgets, colors, titlebar, dialogs, icons)
  │   reads AppState, dispatches actions via closures
  ▼
service.rs  (AppService: validation, transactions, orchestration)
  ├─ scanner.rs    course folder walk + course.json + resources
  ├─ resources.rs  matching rules, subtitle conversion/cache, VTT parsing
  ├─ db.rs         SQLite open/PRAGMAs/migrations/schema
  ├─ security.rs   path containment, destination checks, URL allowlist, HTML sanitize
  ├─ pdf.rs        PDFium discovery, page count, page rendering
  ├─ format.rs     time/date helpers, natural sort, stats ranges
  └─ models.rs     DTOs + AppError
```

### Responsibilities

- **`main.rs`**: assembles the Rune `AppSpec`, registers fonts and scenes, sets the app icon, configures a 36 px custom titlebar (`controls(false)`), and wires close hooks.
- **`app.rs`**:
  - defines `Screen`, `PlayerTab`, `PreviewKind`, `Modal`, `Toast`, and the large `AppState`;
  - implements domain actions used by the UI (navigate, add/update/remove course, open video, play/pause/seek/volume/speed, notes, bookmarks, resources, PDF modal, stats, settings, backup/restore/export);
  - owns lifecycle functions `setup`, `poll`, `on_key`, `on_close_request`, `on_close`;
  - runs progress accounting and debounced note autosave in `poll`;
  - embeds logo/default banner images and loads covers into Rune’s `ImageCache`.
- **`ui.rs`** (single large module):
  - color tokens for dark/light themes (`Colors`);
  - reusable widgets (`button`, `tiny_button`, `progress_bar`, `responsive_grid`, menus, sliders, icon buttons);
  - screens: `library_view`, `course_view`, `player_view`, `stats_view`, `settings_view`;
  - `titlebar`, `top_nav`, `toast_bar`, `modal_view`, resource preview/PDF modal;
  - custom SVG `rune::Icon` definitions for player/action icons.
- **`service.rs`**:
  - single public API boundary calling `scanner`, `db`, `resources`, `security`, `pdf`;
  - validates every path/id/input, returns `AppResult<T>` with `AppError`;
  - keeps one SQLite connection behind a `Mutex`;
  - owns backup/restore/export/restart operations.
- **`models.rs`**: serializable DTOs shared across service/UI plus `AppError` and `AppResult<T>`.

## Request/data flow examples

### Adding a course

```text
UI "Add Course" button
  → app::start_add_course()
      → native folder picker
      → service.scan_course_folder(root)       // read-only preview, no writes
      → AppState.modal = Modal::ScanPreview { preview, root_path, ... }
  → user reviews modal and clicks confirm
  → app::confirm_scan_modal()
      → service.confirm_course_scan(root)      // rescan + single transaction insert
      → covers cache invalidated for that id
      → refresh_library()                      // list_courses + continue_watching + covers
      → navigate(Screen::Course(id))
```

The preview is informational only; confirmation always rescans server-side from disk, so the UI cannot inject a modified tree.

### Updating a course structure

```text
Course page / library menu "Update Structure"
  → service.scan_course_update(course_id)
      → scanner.scan_folder(root)
      → compute diff counts vs DB (added/removed chapters/videos/resources)
  → ScanPreview modal in update mode
  → confirm
      → service.confirm_course_update(course_id)
      → rescan + reconcile in one transaction
           match by relative folder key / canonical file path
           keep matched video ids + notes/bookmarks/progress
           insert new rows, cascade-remove missing rows
      → refresh library/covers → navigate to course
```

### Playing a video and tracking progress

```text
video card click
  → app.open_video(video_id)
      → service.get_video(id)
      → creates Rune Player with local file path
      → optional resume seek (last_position_sec)
      → player.play() (auto-play)
      → select primary subtitle if available, load cues
      → app.poll() runs while playing:
          compute media delta = wall_delta * playback_rate
          ignore large jumps (>2 s) from seeks
          clamp per update to 15 s
          update subtitle_text from active cues
          every ~5 s or on pause: service.update_video_progress(...)
          report duration once when first known
```

Keyboard actions and player controls mutate player state through `app.rs` actions; view functions only read `AppState`.

### Subtitle loading

```text
video open / subtitle selection
  → service.load_subtitle_track(resource_id)
      → if .vtt: parse/read directly
      → if .srt/.ass: decode text (BOM/UTF-8/chardet/windows-1256 fallback)
                      convert to VTT
                      cache under <cache>/subtitles/<sha256(path|mtime|size)>.vtt
      → parse VTT into Vec<SubtitleCue {start_sec, end_sec, text, rtl}>
  → AppState.subtitle_track / subtitle_text updated in poll
```

### Notes editor flow

```text
Add Note / Edit note
  → pause + save progress, capture current time
  → open player drawer on Notes tab with TextEdit/TextArea editor
  → edits mutate note_edit / note_title in AppState
  → key events update note_dirty_since
  → poll() autosaves 800 ms after last edit (persist_note)
      → service.create_note/update_note
          → sanitize HTML (ammonia allowlist), derive plain text
  → Save Note saves immediately; Cancel clears edit state
```

### PDF preview

```text
resource "Preview" (pdf)
  → service.open_pdf_document(resource_id) -> PdfDocumentHandle
  → service.render_pdf_page(handle, page_index, scale) -> PdfPageImage (RGBA)
  → ImageCache.rgba → preview modal renders image
  → zoom clamps 0.25..=4.0, max dimension 4096 px, source max 64 MiB
  → PDFium errors surface a structured message + "Open with system"
```

## State ownership and lifecycle

- **`AppState`** is created by `app::init()` using Rune app directories for `co-learn`. `open_with_paths` is used by tests and allows isolated temp paths.
- **`setup(s, waker)`** (Rune lifecycle) creates the `ImageCache`, loads the embedded logo and default banner, then calls `refresh_covers()` to decode course covers.
- **`poll(s, tx)`** (Rune lifecycle) handles:
  - toast auto-dismiss via `toast_deadline` and `tx.wake_after_key(...)`;
  - debounced note autosave;
  - progress delta accounting/saving while a player is active;
  - duration reporting once;
  - active subtitle cue lookup and `display_time` update;
  - requesting another poll when playing.
- **`on_key(s, key, tx)`** handles shortcut capture, modal Escape, global Escape behavior (player drawer → focus mode → leave player; other screens → Library), and player hotkeys.
- **`on_close_request`** defers close and opens `Modal::ConfirmClose`; **`on_close`** saves progress synchronously before exit.
- **`view(s, cx)`** returns an element tree solely from `AppState`; it never touches files/DB.

### Why `poll` instead of per-frame storage writes

Database writes are expensive and would jitter playback. Playback delta math runs in memory and flushes at a bounded cadence (≈5 s while playing) or when pausing/reporting. This also makes seek jumps distinguishable from true playback time and keeps watch-session accumulation robust.

## Error handling

- Service and helper APIs return `Result<T, AppError>` (`AppResult<T>`).
- `AppError { code, message }` carries a stable machine-friendly error code and an English, user-presentable message. Many SQLite/IO errors are converted with structured codes such as `invalid_pdf`, `pdf_too_large`, `pdf_unavailable`, `root_missing`, `outside_root`, `inside_course`, `read_only_setting`, `unknown_setting`, and database errors.
- UI catches `Err` at action boundaries and calls `toast_error` (red toast, 4.5 s) or modal error states; success messages use `toast_ok` (2.8 s).
- Recoverable startup database failure opens an in-memory fallback database and shows `startup_error` in the UI rather than crashing silently.

## Rendering and responsive behavior

- Window size is read via `cx.window_size()` and used by `responsive_grid(width, min_card, gap, items)` to compute 1–4 columns for library cards, continue-watching cards, seasons, and selected-season videos.
- Library course cards are built from a vertical stack: cover/banner image on top (136 px, `SurfaceFit::Fill`), then padding, title row with Open/menu, metadata, and progress.
- Player is full-bleed (`w_full/h_full`) with an absolutely positioned overlay layer; side content lives in a 380 px drawer.

## Assets

| Asset | Location | Usage |
| --- | --- | --- |
| Inter + Vazirmatn | `assets/fonts/` | embedded via `include_bytes!` in `AppSpec::fonts`; Latin + Persian/Arabic typography |
| App logo | `assets/logo/colearn-logo.svg/.png` (1024 RGBA) | window icon via `rune::set_app_icon`, titlebar logo key `app-logo` |
| Default course banner | `assets/banners/course-default.svg/.png` (1600×600) | fallback when a course has no cover |
| PDFium | `assets/pdfium/<platform>/` + `licenses/` | PDF preview; Linux vendored, Windows staged in CI/downloaded manually |

Per-course covers live inside each course folder (`cover.png` or dataset `cover` path) and are never stored inside the repository.

## Extending the architecture

When adding a feature, preserve these boundaries:

1. **New persistent data** → add a new schema migration in `db.rs` (do not rewrite released v1), update models, add service methods and tests.
2. **New filesystem behavior** → put path validation in `security.rs`/service, scanning rules in `scanner.rs`, file conversion/parsing in `resources.rs`.
3. **New UI** → add state/actions in `app.rs`, pure view in `ui.rs`; never call `std::fs` or SQLite from `ui.rs`.
4. **New external integration** → almost always the answer is no; the app is offline-only. OS integration is limited to Rune’s native dialogs, `open_path`, and `open_url` with an allowlisted URL scheme.

See [Development](Development.md) for recipes and [Testing](Testing.md) for the verification matrix.
