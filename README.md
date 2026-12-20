<p align="center">
  <img src="assets/logo/colearn-logo.png" width="112" alt="Co Learn logo">
</p>

<h1 align="center">Co Learn</h1>

<p align="center">
  <strong>Offline-first desktop companion for local video courses.</strong><br>
  Point it at a folder. Get a course library with playback, subtitles, timestamped notes, bookmarks, resources, and study statistics — all on your computer.
</p>

<p align="center">
  Rust · <a href="https://github.com/anomalyco/rune">Rune</a> · SQLite · Native (no webview; offline-first)
</p>

---

## Why Co Learn?

- **Zero setup importing.** Add any course folder; direct subfolders become chapters, videos and same-name resources are discovered automatically, and an optional `course.json` adds titles, ordering, and covers.
- **Native, fast, offline-first.** Built in Rust with the [Rune](https://github.com/anomalyco/rune) UI framework — no webview, no Electron, no server, no CDN. Fonts, logo, default banner, and PDFium are bundled. The only network path is the signed GitHub-release updater (HTTPS, Ed25519-signed manifest, SHA-256 verified payload).
- **Signed automatic updates.** Co Learn checks for updates at launch and every 6 hours, downloads verified releases in the background, and always asks for confirmation before restarting to install. The titlebar shows a small status indicator (checking spinner, download ring, or **Install & Restart** badge) next to the window controls; full status is under **Settings → Updates**. `.deb` and read-only AppImage installs open a download page instead of replacing themselves in place.
- **A player that stays out of the way.** Full-bleed video with overlay controls, auto-play/resume, focus mode, playback speed, and a slide-in drawer for notes, resources, and file info. Finished videos auto-complete and show tick marks; when another video exists in the same season, a 10-second Up next countdown appears with a **Play now** shortcut.
- **Subtitle support that handles real files.** Automatic `.srt` / `.ass` → `.vtt` conversion in pure Rust, encoding detection with Persian/Arabic support (`windows-1256` preference), RTL-aware overlay, language-tagged tracks, and primary-track selection.
- **Study tools that stick.** Rich timestamped notes with autosave and sanitized storage, bookmarks, per-video Markdown/TXT/PDF previews, and Markdown/JSON note export.
- **Understanding your habits.** Daily, weekly, monthly, and yearly watch-time charts, streaks, course time, and completion progress — computed from locally recorded watch sessions.
- **Your files stay untouched.** Course folders are read-only. Progress, notes, and settings live in a local SQLite database; subtitle conversions and updater staging go to the app cache; backups use SQLite's online backup API. Updater state and the update manifest are stored outside course folders.
- **Made for multilingual courses.** English LTR UI with bidi-aware content, Persian/Arabic digit-aware Natural Sort, Vazirmatn typography, and RTL subtitle detection.

## Quick start

### Requirements

- Rust **1.99.1** (edition 2024) with Cargo.
- Linux x86_64 or Windows 10/11.
- Linux runtime libraries: Vulkan/Mesa, `libxkbcommon`, Wayland/X11, and GStreamer 1.0 with good/bad/libav plugins. Exact package list and Windows notes are in [Getting Started](wiki/Getting-Started.md).
- No Node.js/npm and no Rune CLI are required to build or test (the CLI is only for optional `rune check` and bundling).

### Build and run

```sh
cargo run                         # launch Co Learn
cargo test                        # unit + service + PDF + headless Rune UI tests
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

If `cargo` is not on your `PATH`:

```sh
export RUSTUP_HOME="$HOME/.rustup"
export CARGO_HOME="$HOME/.cargo"
export PATH="$HOME/.cargo/bin:$PATH"
```

The Rune UI framework is pinned to a specific git revision in `Cargo.toml` and `.rune-pin.json`, with `Cargo.lock` committed. CI verifies the pin with the matching Rune CLI (`rune check`).

See [Getting Started](wiki/Getting-Started.md) for Linux packages, Windows PDFium setup, optional `rune check`, first launch, and data locations.

### Your first course

Any folder like this works without configuration:

```text
English Course/
├── 01 - Basics/
│   ├── 01 - Hello.mp4
│   ├── 01 - Hello.srt
│   └── 01 - Hello.pdf
├── 02 - Travel/
│   └── 01 - Airport.mp4
└── cover.png
```

Launch the app → **Add Course** → pick the folder → review the scan preview → **Add Course**. Videos start playing when opened; progress is saved automatically.

Add a `course.json` at the course root when you want explicit metadata or ordering:

```json
{
  "version": 1,
  "title": "English Conversation Course",
  "description": "Optional description",
  "cover": "cover.png",
  "chapters": [
    {
      "title": "Chapter 1 - Introductions",
      "path": "01 - Basics",
      "order": 1,
      "videos": [{ "title": "Hello", "file": "01 - Hello.mp4", "order": 1 }]
    }
  ]
}
```

Undeclared files and folders are still discovered and appended in Natural Sort order. See [Course Datasets](wiki/Course-Datasets.md) for the full contract, cover detection, resource matching, and reconciliation rules.

## Where your data lives

Co Learn uses Rune app directories for app id `co-learn`:

| Data | Typical Linux path | Notes |
| --- | --- | --- |
| Library database | `~/.local/share/co-learn/co-learn.db` | SQLite WAL, foreign keys on; exact path in Settings → Database |
| Restore backup | `<data>/co-learn.db.bak` | Saved automatically before a restore |
| Subtitle cache | `~/.cache/co-learn/subtitles/` | Generated VTT files keyed by path/mtime/size |
| Update staging | `~/.cache/co-learn/updates/` | Downloaded and verified update payloads |
| Updater state | `~/.local/share/co-learn/updater-store.json` | Anti-rollback sequence and staged-ready state |
| Logs | Rune logs directory | Local application logs |

Use **Settings → Database → Backup database** for consistent backups (never raw-copy a live WAL database). Course files themselves are never modified or removed when you remove a course from the library.

## Documentation wiki

The full documentation lives in [`wiki/`](wiki/README.md):

| Guide | What you'll find |
| --- | --- |
| [Wiki Home](wiki/README.md) | Documentation map, project snapshot, ground rules |
| [Getting Started](wiki/Getting-Started.md) | Prerequisites, build/run, first course, data locations, headless snapshots |
| [User Guide](wiki/User-Guide.md) | Library, course pages, player, subtitles, notes, bookmarks, resources, stats, settings, updates, backup/restore, export |
| [Course Datasets](wiki/Course-Datasets.md) | Folder layout, scan rules, Natural Sort, `course.json` schema, covers, resource matching, structure updates |
| [Architecture](wiki/Architecture.md) | Layer map, state/action flow, Rune lifecycle, player/progress pipeline, PDF, signed updater flow, error handling |
| [Data and Storage](wiki/Data-and-Storage.md) | App directories, SQLite schema v1, migrations, progress/completion/session rules, stats ranges, backup/restore |
| [Security and Privacy](wiki/Security-and-Privacy.md) | Offline-first guarantees, signed updater trust, path containment, read-only scanning, sanitization, PDF limits, trust boundaries |
| [UI and Design](wiki/UI-and-Design.md) | Visual system, screens, player overlay/drawer, modals, update settings/modals, motion, accessibility, icons, assets, test keys |
| [Development](wiki/Development.md) | Conventions, change recipes, debugging, headless tooling, pitfalls |
| [Testing](wiki/Testing.md) | Test suite map, headless UI patterns, PDF test setup, adding tests, CI checks |
| [Packaging and Release](wiki/Packaging-and-Release.md) | Release workflow matrix, PDFium staging, Rune CLI, deb/AppImage/msix/win-setup/win-zip, signed `latest.json`, release checklist |
| [Agent Onboarding](wiki/Agent-Onboarding.md) | Fast context pack for coding agents; see also [`AGENTS.md`](AGENTS.md) |

## Architecture at a glance

```text
main.rs        Rune entry: AppSpec, scenes, bundled fonts, app icon, 36px titlebar
└─ app.rs      AppState, screens/modals, actions, setup/poll/on_key/quit hooks, updater state
   ├─ updater.rs  Signed GitHub-release update checks/downloads, trust policy, install handoff
   └─ ui.rs    Pure Rune views, widgets, colors, modals, player overlay/drawer, icons
      └─ service.rs   Validated API boundary, transactions, backup/restore/export
         ├─ scanner.rs     course folder scan + course.json + cover detection
         ├─ resources.rs   resource matching, subtitle decoding/conversion, VTT parser
         ├─ db.rs          SQLite setup + migrations + schema v1
         ├─ security.rs    path containment, destination rules, URL/HTML safety
         ├─ pdf.rs         PDFium discovery + bounded page rendering
         ├─ format.rs      time/date formatting, natural sort, stats ranges
         └─ models.rs      shared DTOs + AppError/AppResult
```

- **UI never touches files or SQLite.** Views read `AppState`; actions call `AppService`.
- **All long-lived state is local SQLite** in WAL mode with foreign keys and ordered embedded migrations.
- **Runtime is offline-first.** The only outbound network path is the pinned `rune-update` updater checking the signed GitHub-release manifest and downloading verified update artifacts over HTTPS. There is no telemetry, no remote course assets, and no other HTTP client. External URLs are allowlisted to `http`/`https`/`mailto`; files and manual update download pages open through OS handlers only on explicit user action.
- **Course folders are read-only.** Scanner and service validate every path inside its canonical root and reject escapes/traversal.
- **Rune is native and pinned.** `src/main.rs` uses `#![forbid(unsafe_code)]`; `Cargo.lock` and `.rune-pin.json` keep builds reproducible.

## Project layout

```text
.
├── assets/
│   ├── banners/            # default fallback course banner (1600x600 SVG/PNG)
│   ├── fonts/              # Inter.ttf, Vazirmatn.ttf (embedded)
│   ├── logo/               # CoLearn logo (SVG/PNG 1024)
│   └── pdfium/             # per-platform PDFium library + license notices
├── src/                    # Rust application modules (see map above)
├── tests/                  # service_tests.rs, ui_smoke.rs, pdf_tests.rs
├── wiki/                   # onboarding and reference docs for users + agents
├── .github/workflows/      # release CI (Linux deb/AppImage, Windows msix/win-setup/win-zip + signed latest.json)
├── Cargo.toml / Cargo.lock
├── .rune-pin.json
├── AGENTS.md               # instructions for coding agents
└── README.md               # this guide
```

Per-course cover images live inside each course folder (e.g. `cover.png` referenced by `course.json`), not in the repository. The app embeds only the app logo and generic default course banner; see [UI and Design](wiki/UI-and-Design.md#assets-and-how-to-update-them) for regeneration commands.

## Development and releases

- **Validation:** `cargo fmt --check` · `cargo clippy --all-targets -- -D warnings` · `cargo test` (currently 41 tests across unit, service, PDF, and 4 headless Rune UI suites).
- **Headless UI checks:**

  ```sh
  ./target/debug/co-learn --list-scenes
  ./target/debug/co-learn --snap /tmp/opencode/library.png --scene library --settle --size 1280x800
  ./target/debug/co-learn --snap /tmp/opencode/player.png --scene player --at 0.5 --settle --size 1280x800
  ```

  Use a temporary `HOME`/copied data directory when experimenting with real course data.
- **CI / packaging:** tag pushes (`v*`) and manual dispatch run formatting, clippy, tests, `rune check`, release builds, and a single `rune bundle` invocation per OS for Linux (`.deb`, `.AppImage`) and Windows (`win-setup`, `.msix`, portable `win-zip`). On tags, a publish job signs `latest.json` with the `UPDATE_SIGNING_KEY` secret and attaches both platform receipts, all installers, and the manifest to the GitHub release. See [Packaging and Release](wiki/Packaging-and-Release.md).
- **Contributing and agents:** read [Development](wiki/Development.md), [Testing](wiki/Testing.md), [Agent Onboarding](wiki/Agent-Onboarding.md), and [`AGENTS.md`](AGENTS.md). Key rules: offline-first with only the pinned signed updater allowed network access, read-only course folders, no `unsafe`, validate at the service boundary, keep the Rune pin, and add tests + wiki updates for behavior changes.

## License

MIT © Co Learn contributors.

Bundled third-party components: Inter and Vazirmatn fonts under `assets/fonts/`; PDFium binaries and notices under `assets/pdfium/` (see `assets/pdfium/licenses/`).
