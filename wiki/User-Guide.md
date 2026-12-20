# User Guide

Co Learn is organized around four ideas: a **Library** of local course folders, a **Course** page for seasons and videos, a distraction-free **Player**, and local **Stats** that show your study habits. Everything stays on your computer.

## Navigation

A left sidebar is available on every screen except the full-bleed player. It holds the five main actions:

- **Library**, **Stats**, **Settings** — switch screens; the current one is highlighted.
- **Add Course** — opens the native folder picker (see below).
- **Theme button** — cycles System → Dark → Light.

The toggle at the bottom of the sidebar minimizes it to an icon-only rail or expands it back to show labels. Your choice is saved and restored on the next launch.

## Library

The Library is the home screen, laid out as a dashboard.

- **Overview** — at-a-glance counts for Courses, Videos, Completed videos, and Time watched, plus overall progress in the welcome banner.
- **Courses** — responsive grid of course cards under **Your courses**. Each card shows:
  - a top banner: your course cover (`course.json` `cover`, or a root file named `cover.*`), falling back to the built-in Co Learn banner;
  - the course title (supports Persian/Arabic text);
  - video/completion/watched summary;
  - total duration, remaining time, and last watched position;
  - completion progress bar and percentage;
  - **Open** and **⋯** actions.
Use **Add Course** in the sidebar to open the native folder picker, scan the folder, and show a preview before importing. Navigation and the theme button are also in the sidebar.

Course card **⋯** menu:

- **Update Structure** — rescan the folder and reconcile changes (see below).
- **Open Folder** — open the course root in your system file manager.
- **Remove** — remove the course from Co Learn's database (progress, notes, bookmarks, and stats for it) without touching any files on disk.

## Adding and updating courses

### Add a course

1. Click **Add Course** and choose a folder.
2. Co Learn scans the folder and opens the **Scan Preview** modal with counts, chapter/video/resources tree, and warnings.
3. Click **Add Course** to import. The scan runs again on confirmation and all inserts happen in one database transaction.
4. If the folder is already registered, Co Learn opens the existing course instead of duplicating it.

### Update structure

If you add, remove, or rename files/folders in a course directory:

1. Use **Update Structure** from the course page's **Actions** menu or the library card's **⋯** menu.
2. The preview lists what will be added and removed (videos, chapters, resources).
3. Confirm with **Apply Update**.

What is preserved:

- Videos matched by canonical file path keep their ID, progress, completion state, notes, and bookmarks.
- Chapters are matched by relative folder path (case-insensitive); videos and resources by canonical path.
- New files are added using dataset ordering if declared, otherwise natural sort.
- Deleted files are removed from the database, including their notes/bookmarks/resources and empty chapters. Files on disk are never modified.
- If a file was moved or renamed, it is treated as removed + new (progress is not migrated automatically).

> **Tip:** Export notes before major folder reorganizations if you rely on them.

## Course page

The Course page has a compact header and **Actions ▾** menu:

- **Update Structure**
- **Open Folder**
- **Export Notes as Markdown**
- **Export Notes as JSON**
- **Remove Course** (confirmation required; database only)

Below the header, the course is split into two columns: a fixed **seasons** list on the left (next to the dashboard sidebar) and a **videos** area on the right.

- Each season card in the left column shows its leading chapter number/badge, title, completion progress, completed count, and total duration.
- Click a season to select it. The selected season's videos appear in a responsive grid in the right-hand area.
- Selecting a season remembers it for the session; the course's default selection is the first season. If a course has no seasons, the left column shows "No seasons found"; if none is selected, the right area prompts you to select a season.

### Video cards

Each video card displays an icon-only check-circle completion toggle, the title, duration, watch progress, and resource type badges (`SUB`, `PDF`, `MD`, `TXT`, `PPT`, `FILE`). There is no "Complete/Uncomplete" text button; the check-circle color and tooltip show the state:

- **Green check** — completed; click to mark the video as not completed.
- **Blue check** — in progress (watched but not completed); click to mark it completed.
- **Muted check** — not started; click to mark it completed.

Clicking the title opens the player and starts playback automatically (resuming at the saved position when one exists).

Completed state rules:

- A video auto-completes when watch progress crosses 90% of its known duration from below, or when playback reaches the end.
- Auto-tracking never automatically un-completes a video.
- You can manually mark a video complete or incomplete at any time; a manual un-complete stays until you manually re-complete it (auto-completion will not override your manual choice until then, per progress rules).
- Duration is recorded the first time the player reports it; chapter and course totals update as durations become known.

## Player

The player is a full-bleed video surface with overlay controls that stay out of the way.

### Controls

- **Top bar:** back to course, title chip, Complete toggle, Notes, Add Note (captures the current timestamp and opens the Notes drawer), Resources, Info, Focus Mode.
- **Bottom controls:** seek slider with current time and duration, play/pause, seek back/forward, mute, volume slider, playback speed cycle button, fullscreen.
- **Auto-hide toolbar:** while a video is playing, the top and bottom controls fade/hide after 3 seconds without mouse activity; moving the mouse over the player or hovering reveals them again. Pausing keeps the controls visible. Subtitles remain visible when the toolbar hides.
- The subtitle overlay sits near the bottom above the controls. When Focus Mode is on, all chrome and the drawer hide and only the subtitles (and any Up next card) remain.
- **Space always pauses/plays** while in the player, even when a toolbar button has focus. Space is ignored only while typing in a note field (or while a modal/shortcut capture is open).
- Playback starts automatically when a video opens with sound unmuted (the mute button still toggles audio; a new video starts audible).
- **End of video / Up next:** when a video finishes and there is another video in the same season, playback marks the finished video completed and shows an **Up next** card with a 10-second countdown. **Play now** skips the timer and opens the next video immediately; otherwise it advances automatically when the countdown reaches zero. The last video in a season has no countdown.
- Pressing **Esc** closes the drawer first, then exits Focus Mode, then leaves the player.

### Keyboard shortcuts (defaults)

Shortcuts are remappable in **Settings → Keyboard shortcuts**, except while typing in a note field, where normal text input takes precedence. Conflicting bindings are rejected.

| Action | Default | Notes |
| --- | --- | --- |
| Play / Pause | `Space` | Player |
| Seek back | `ArrowLeft` | −5 seconds |
| Seek forward | `ArrowRight` | +5 seconds |
| Volume up | `ArrowUp` | Player |
| Volume down | `ArrowDown` | Player |
| Mute | `M` | Player |
| Fullscreen | `F` | Player |
| New note | `N` | Pauses/saves, captures timestamp, opens Notes drawer |
| Exit / Close | `Escape` | Modal, drawer, focus mode, or player |
| Save note | `Ctrl+Enter` | While editing a note |

### Notes

- Open the **Notes** tab in the player drawer to see timestamped notes and bookmarks for the current video.
- **Add Note** captures the current playback time, pauses playback briefly to save progress, and opens the editor.
- The editor has a title field and rich text area with toolbar actions: bold, italic, underline, strikethrough, inline code, bullet list, numbered list, quote.
- Notes auto-save 800 ms after edits stop while you are editing; **Save Note** saves immediately; **Cancel** discards the current edit.
- Stored notes contain sanitized HTML plus plain text (used for display/export/search). Unsafe markup is stripped.
- Click a note's timestamp chip to seek the video to that moment. Use Edit or Delete for individual notes.
- Add bookmarks at the current time with **Add Bookmark**; click a bookmark timestamp to seek or delete it.

### Resources and subtitles

The **Resources** drawer tab shows subtitle tracks and attached files for the current video.

- **Subtitles:** choose **Off** or a track. The primary subtitle is selected by default. Readable labels include language and a primary marker.
- **Files:** each resource shows its kind badge and actions:
  - **Preview** for PDF, Markdown, and TXT resources that are viewable in-app;
  - **Open with system** / **System** for PPTX and other files (and as fallback for any file).
- In-app previews:
  - **Markdown** is rendered with raw HTML dropped for safety.
  - **TXT** is shown as text; files are truncated at 5 MiB with a visible warning.
  - **PDF** opens in a modal page viewer with previous/next page, zoom out/in, page count, and an "Open with system" fallback. PDFs larger than 64 MiB are rejected with an error; pages render at bounded resolution.

Subtitle behavior:

- Supported subtitle formats: `.vtt`, `.srt`, `.ass`.
- SRT and ASS are converted to VTT in pure Rust and cached under the app cache directory keyed by file path + modification time + size. Course folders remain read-only.
- Text decoding handles BOM/UTF-8/UTF-16, detects encodings, prefers Windows-1256 for Persian/Arabic content, and falls back to Windows-1252. RTL cues are detected for right-to-left presentation.
- If a subtitle cannot be converted or has no cues, the resource remains available to open with the system application.
- **Settings → Local data → Clear subtitle cache** deletes the generated cache; subtitles are regenerated next time they are needed.

### Info tab

The Info drawer tab shows the video's read-only file path, course and chapter names, duration, progress, and completion status.

## Statistics

Open **Stats** to see local watch-time analytics:

- **Daily** — last 30 days.
- **Weekly** — last 12 weeks, Monday-start weeks.
- **Monthly** — last 12 months.
- **Yearly** — all years with recorded activity.

Summary cards show total watch time, this week, this month, current streak (consecutive active days ending today or yesterday), and comparison with the previous period. Charts include a watch-time line series, watch time by course, and course completion progress.

How watch time is recorded:

- Time only counts while playback is actually playing, scaled by playback speed.
- Large discontinuities from seeking (jumps over 2 seconds in a single update) are ignored; each update contributes at most 15 seconds.
- Watch sessions are stored with a local `date_key` (the session's local start date). Consecutive activity within 60 seconds reuses the open session; sessions are capped to video duration.
- On startup, stale open sessions older than 10 minutes are closed.

## Settings

### Appearance

- UI language is English (fixed).
- Theme: **Dark**, **Light**, or **System** (default).

### Database

- Shows the read-only database path.
- **Backup database…** writes a consistent online SQLite backup to a destination you choose outside your course folders. The parent directory must exist.
- **Restore database…** validates the chosen SQLite file, stages it, saves the current database as `co-learn.db.bak`, and asks to restart the app to apply it.

> Backups use SQLite's backup API, not raw file copy. Do not copy `co-learn.db` while the app is running in WAL mode if you want a consistent snapshot—use Backup database.

### Keyboard shortcuts

- Each shortcut action shows its current combo.
- Choose **Rebind**, press the desired key combination, or **Cancel** capture.
- **Reset shortcuts** restores defaults.
- Shortcuts are not captured while a note/title input is focused; conflicts are rejected.

### Updates

- Co Learn checks for signed updates at launch and every 6 hours. Newer updates are downloaded and verified in the background.
- The titlebar shows a small update indicator next to the window controls: a spinner while checking, a circular progress ring while downloading, and an **Install & Restart** button once an update is ready. Clicking that badge opens the confirmation dialog.
- **Installation always asks first.** When an update is downloaded and verified, a confirmation dialog offers **Restart & Install** or **Later**. Restarting saves your progress and window state, closes the app, applies the update, and relaunches.
- **Settings → Updates** shows the current version, live status/progress, and a **Check for Updates** button. **Install Update…** opens the confirmation dialog for a ready update.
- Update support depends on how Co Learn is installed: writable AppImages and per-user Windows setup installs can update in place. `.deb` installs, read-only AppImages, and layouts Co Learn cannot replace safely show **Open Download Page** instead; the download opens in your browser only after you confirm. MSIX installs are updated manually.
- Updates use HTTPS to GitHub Releases with Ed25519-signed manifests and SHA-256-verified payloads. There is no telemetry, remote course content, or study-data upload.

### Local data

- **Clear subtitle cache** asks for confirmation and removes generated VTT cache files. The next subtitle load regenerates them.
- Close confirmation is always enabled: closing while a video is playing warns before quitting (and closing saves current progress).
- Updater state (`updater-store.json`) lives in the app data directory and staged updates live under the app cache `updates/`; course folders are never modified.

### About

Shows the app version, an offline-first note with signed update checks as the only network feature, bundled fonts (Inter, Vazirmatn), and PDFium attribution note.

## Exporting notes

From the course page's **Actions** menu, export all notes for that course:

- **Markdown (`.md`)** — grouped by chapter and video, with timestamps and sanitized content rendered as Markdown.
- **JSON (`.json`)** — structured course + note records.

Exports are written atomically to a destination you choose outside the course folder.

## Studying with Persian/Arabic content

- UI chrome stays English and left-to-right.
- Course/video titles, subtitles, notes, and resources can contain Persian/Arabic text with bidirectional rendering.
- Subtitles detect RTL cues for alignment; resource language suffixes like `.fa` or `.en` are recognized and displayed in the subtitle picker.
- Natural sorting maps Persian and Arabic-Indic digits for ordering, so `۲ - فصل` and `2 - فصل` sort numerically rather than byte-wise.

## Everyday troubleshooting

| Symptom | What to check |
| --- | --- |
| Video will not play | Linux: install GStreamer good/bad/libav plugins; Windows: codec support depends on installed Media Foundation codecs. Unsupported files show an English error. |
| PDF says viewer unavailable | Ensure `assets/pdfium/<platform>/libpdfium.so` (Linux) or `pdfium.dll` (Windows) exists, or set `CO_LEARN_PDFIUM_DIR`; use Open with system as fallback. |
| Subtitle shows but seems wrong encoding | The converter prefers Windows-1256 for Persian/Arabic; verify the source encoding. Clear subtitle cache after fixing files, then Update Structure. |
| Course cover not showing | Ensure `course.json` `cover` points to a relative file inside the course root, or place `cover.png/.jpg/.jpeg/.webp` in the root, then Update Structure. |
| Chapter/video order looks wrong | Use natural naming (`1`, `2`, `10`) or declare explicit `order` values in `course.json`. |
| Removed a file on disk but still see it | Run Update Structure and confirm the removal. |
| Need to recover from a bad restore | The previous database is saved as `co-learn.db.bak` in the data directory; replace the DB while the app is closed. |
