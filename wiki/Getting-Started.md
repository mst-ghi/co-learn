# Getting Started

This page takes you from a fresh checkout to a running app and your first imported course.

## Prerequisites

### All platforms

- **Rust 1.99.1** (edition 2024) with Cargo. The pinned Rune revision is developed against this toolchain; CI uses the stable Rust toolchain and verifies the pin.
- Git.
- No Node.js, npm, or web bundler is needed. The UI is native Rust.

If your Rust toolchain lives in the usual `rustup` location and is not on `PATH`, prefix commands with:

```sh
export RUSTUP_HOME="$HOME/.rustup"
export CARGO_HOME="$HOME/.cargo"
export PATH="$HOME/.cargo/bin:$PATH"
```

### Linux (x86_64)

The release workflow installs these packages on Ubuntu 22.04:

```sh
sudo apt-get install -y \
  libxkbcommon0 libwayland-client0 libxkbcommon-x11-0 \
  mesa-vulkan-drivers \
  libgstreamer1.0-0 libgstreamer-plugins-base1.0-0 \
  gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav
```

- Rune renders natively (Vulkan/GPU), so Mesa drivers are needed.
- Video/audio playback on Linux uses GStreamer with the good/bad/libav plugin sets. Codec availability depends on the GStreamer plugins installed on the machine.
- PDF preview uses the bundled `assets/pdfium/linux-x64/libpdfium.so`.

### Windows 10/11

- Video/audio playback uses the system's Media Foundation/WASAPI stack. Format support depends on installed OS codecs.
- PDF preview requires `pdfium.dll` under `assets/pdfium/windows-x64/` (or a location found by the PDFium loader). Release CI stages this file automatically; for local builds you can download the `pdfium-win-x64` archive for Chromium build `8206` from `bblanchon/pdfium-binaries` and extract `bin/pdfium.dll` to `assets/pdfium/windows-x64/pdfium.dll`.
- If PDFium is missing, the rest of the app still works; PDF items show an error with an **Open with system** fallback.

## Build, run, test

```sh
cargo run                         # build and launch the app
cargo test                        # all unit + integration + headless UI tests
cargo fmt --check                 # formatting check
cargo clippy --all-targets -- -D warnings
```

Useful alternatives:

```sh
cargo check --all-targets         # fast type check
cargo test service_tests::        # run only service integration tests
cargo test headless_ui_course     # run one headless UI test by name
cargo build --release             # optimized build
```

The pinned Rune CLI can optionally verify dependency pins and bundle releases:

```sh
cargo install --git https://github.com/anomalyco/rune \
  --rev ebedb253f7053833a1dc6d0c00513977654bf944 rune-cli

rune check                        # validates Cargo.toml + Cargo.lock + .rune-pin.json
```

`rune check` is required in CI but is not needed for day-to-day `cargo build`/`cargo test`.

## First launch

1. Run `cargo run` (or launch the built binary / installed package).
2. The **Library** screen opens. If there are no courses, choose **Add Course**.
3. Pick a course root folder. Co Learn scans direct subfolders as chapters and direct video files inside them.
4. Review the **Scan Preview**:
   - title, root path, chapter/video/resource counts;
   - warnings (nested videos, symlinks, missing dataset entries, invalid dataset, etc.);
   - the chapter/video tree with any resources found.
5. Confirm with **Add Course**. The course page opens and the library is updated.

To reorganize your folder later, use **Actions → Update Structure** (on the course page) or the course card's **⋯** menu in the library. The preview shows added/removed items; existing progress, notes, and bookmarks for matched files are preserved.

## Your first course folder

The simplest supported layout needs no configuration:

```text
English Course/
├── 01 - Basics/
│   ├── 01 - Hello.mp4
│   ├── 01 - Hello.srt
│   └── 01 - Hello.pdf
├── 02 - Travel/
│   ├── 01 - Airport.mp4
│   └── 01 - Airport.en.srt
└── cover.png
```

- Direct subfolders become chapters, sorted naturally.
- Videos with extensions `mp4`, `mkv`, `webm`, `avi`, `mov`, or `m4v` are included.
- Same-name files in the same folder become resources (subtitles, PDF, Markdown, TXT, PPTX, other).
- Root-level videos go into an **Uncategorized** chapter shown last.
- An optional `course.json` can set titles, descriptions, ordering, and a cover. See [Course Datasets](Course-Datasets.md).
- A root file named `cover.png`, `cover.jpg`, `cover.jpeg`, or `cover.webp` is auto-detected as the course banner; otherwise the app uses the built-in default banner.

## Where your data lives

Co Learn uses Rune's app directories for the app id `co-learn`:

| Data | Purpose | Typical location |
| --- | --- | --- |
| SQLite database | Courses, progress, notes, bookmarks, stats, settings | `<data>/co-learn.db` |
| Restore backup | Previous database saved during restore | `<data>/co-learn.db.bak` |
| Restore staging | Temporary staged database before restart | `<data>/co-learn.db.restore` |
| Subtitle cache | Generated VTT files | `<cache>/subtitles/<sha256>.vtt` |
| Update staging | Downloaded, verified update payloads | `<cache>/updates/` |
| Updater state | Updater sequence and staged-ready state (not SQLite) | `<data>/updater-store.json` |
| Logs | Application logs directory | `<logs>` |

On Linux these resolve under `~/.local/share/co-learn`, `~/.cache/co-learn`, and `~/.local/state/co-learn` (or the platform-standard equivalents Rune resolves). The exact database path is always visible in **Settings → Database**. Update status and manual checks are under **Settings → Updates**; streamed update checks only run in packaged installs that support automatic updates (a source checkout shows updates as Disabled). If app directories cannot be resolved, the app falls back to `.co-learn/{data,cache,logs}` under the current working directory.

When testing with temporary data, set `HOME` (or the platform's app-data env) to a disposable directory so you never touch your real library database. Headless runs do not require a display server. See [Testing](Testing.md) and [Development](Development.md) for snapshot commands.

> **Real data warning:** `HOME=/home/<you>` points the app at your real database and course library. Back up the database before experiments, and prefer a copied temporary home for snapshots.

## Next steps

- Learn the screens and shortcuts in [User Guide](User-Guide.md).
- Learn the full folder/dataset contract in [Course Datasets](Course-Datasets.md).
- Start hacking with [Development](Development.md) and [Architecture](Architecture.md).
- If you are an agent, read [`AGENTS.md`](../AGENTS.md) and [Agent Onboarding](Agent-Onboarding.md) first.
