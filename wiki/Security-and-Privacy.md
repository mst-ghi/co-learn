# Security and Privacy

Co Learn is designed as a local-first, offline desktop app. This page documents the security model, what is enforced in code, and the boundaries users should understand.

## Privacy guarantees

- **No network runtime:** the app makes no HTTP requests and includes no HTTP client/telemetry/CDN dependencies. Fonts, icons, logo, default banner, and PDFium are bundled or loaded locally.
- **Local data only:** database, subtitle cache, and logs live in the OS app directories for `co-learn`. Nothing is uploaded or synced.
- **Course folders are read-only:** scanning, subtitle conversion, PDF rendering, notes, and progress never create, edit, delete, or rename files inside a course folder.
- **Explicit external actions:** only user-triggered actions open files/folders with the OS (`open_course_folder`, `open_with_system`) or open an allowlisted URL via Rune (`open_url` with `http`/`https`/`mailto` validation).

## Memory safety and dependencies

- `src/main.rs` uses `#![forbid(unsafe_code)]`; the project code contains no `unsafe` blocks.
- Dependencies are focused: Rune + rune-kit (UI/media/edit/charts), `rusqlite` (bundled SQLite), serde/chrono, text encoding/Unicode crates, `ammonia`, `image`, and `pdfium-render`.
- Rune is pinned to an exact git revision in `Cargo.toml` and `.rune-pin.json`, with `Cargo.lock` committed. CI runs `rune check` to verify pins and lock alignment.
- PDFium binaries are vendored for Linux (with third-party license texts) and staged from a pinned Chromium build during CI for Windows.

## Filesystem containment

All filesystem access happens in the Rust service layer, not in UI code.

### Reads inside a course root

`security::resolve_within(root, candidate)`:

1. canonicalizes both the root and the candidate;
2. requires the canonical candidate to stay inside the canonical root;
3. rejects traversal, symlink escapes, missing paths, and non-rooted paths with structured errors (`root_missing`, `file_missing`, `outside_root`).

This guard is used for:

- opening videos/resources by database id (`openable_resource_path`, `open_with_system`);
- opening the course folder (`openable_course_root`);
- loading cover images (`load_cover_image`);
- viewing text/Markdown resources and subtitle files;
- PDF reading.

The scanner additionally rejects symlinks at the directory-entry level and validates dataset paths without following escapes (`resolve_dataset_path`).

### Writes outside course roots

Backups, restores, and note exports must choose an absolute destination path whose parent exists and that is **not inside any registered course root**. `security::resolve_destination_outside_roots` normalizes path components and rejects entries inside course roots with `inside_course`. Writes go to a temp file in the destination directory and are atomically renamed.

Subtitle cache writes only under the app cache directory and is keyed by a hash of the source path/metadata; it never writes next to source files.

### Paths in the database

- `courses.root_path`, `courses.cover_path`, `videos.file_path`, and `resources.file_path` store canonical absolute paths.
- `chapters.folder_path` stores only a relative `/`-separated folder name (or NULL for the virtual chapter), never an absolute path.

When course folders move, the saved absolute paths become stale; use **Update Structure** to reconcile (moved files are treated as removed + added).

## Input validation and injection resistance

- All SQL uses parameterized statements (`?1`, `?2`, …); no user strings are interpolated into SQL.
- IDs are integers; paths are validated server-side rather than trusted from UI payloads.
- Scan confirmation rescans from disk instead of accepting a client-submitted tree.
- Settings keys and values are whitelisted and validated (theme enum, shortcut map, window bounds, read-only keys rejected).
- Scan previews are read-only and do not write to the database.
- External URLs are validated (`validate_external_url`): only `http:`, `https:`, and `mailto:` with non-empty content, no control characters, and not scheme-only.
- `course.json` paths are restricted to safe relative entries resolving inside the root; invalid/missing entries produce warnings rather than partial paths or writes.

## Content sanitization

### Notes HTML

Notes are rich text edited in-app. Before storage:

- HTML goes through `ammonia` with an allowlist of structural/formatting tags (`p`, `br`, `strong`, `em`, `u`, `s`, `h1`–`h3`, `ul`, `ol`, `li`, `a`, `code`, `pre`, `blockquote`, `hr`).
- Links keep only `href` with `http`/`https`/`mailto`; other attributes are dropped; `rel="noopener noreferrer"` is added.
- Scripts, styles, event handlers, comments, and dangerous URLs are removed.
- Plain text is extracted separately for display/export.

### Markdown resources

Markdown preview uses rune-kit’s Markdown renderer with raw HTML dropped, so a course Markdown file cannot inject scripts or arbitrary elements into the UI.

### PDF

Untrusted PDFs are parsed with PDFium using bounded limits:

- maximum source size: **64 MiB** (`pdf_too_large` above this);
- page index validated;
- zoom/scale finite and clamped to **0.25–4.0**;
- rendered dimensions bounded to max **4096 px** per side; RGBA output validated;
- PDFium load failures return `pdf_unavailable` and the UI offers **Open with system**.

### Subtitles and text files

- Text/subtitle decoding is bounded and sanitized before rendering: VTT cue text strips inline tags and unescapes entities; ASS override blocks are removed; text files are truncated at 5 MiB with a warning.
- Subtitle overlays are rendered as plain text, not HTML.

## Backup and restore safety

- Backups use SQLite’s online backup API, never raw file copy while WAL is active.
- Backups write to a temporary file and rename atomically.
- Restores validate the source database before staging; the current database is preserved as `co-learn.db.bak`; a restart is required so no half-swapped connection state is used.
- A database created by a newer app version is refused instead of modified.

## Trust boundaries and limitations

- **Course content is untrusted input** for parsing (subtitle text, Markdown, PDFs, PPTX/other files), but Co Learn only parses bounded formats itself; PPTX and unknown files are opened by the user’s OS handler, whose sandboxing/security is outside this app.
- **PDFium** is a third-party native parser; its bundled version and license notices are in `assets/pdfium/`. Keep it updated through the pinned CI download.
- **System open** passes a validated local path to the OS default application. Only do this for files you trust.
- **No encryption at rest:** the database and cache are normal user-readable files in app directories. Use OS disk/user encryption if you need confidentiality at rest.
- **No multi-user isolation:** the app assumes a single local user account; database access relies on filesystem permissions.
- **UI language** is fixed to English; this is a product decision, not a security control.
