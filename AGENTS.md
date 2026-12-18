# AGENTS.md — Instructions for Coding Agents

This file is the shared operating manual for AI/coding agents working in the **Co Learn** repository (`/home/mostafa/Workspace/co-learn` or any clone). Read it before changing code. The wiki in [`wiki/`](wiki/README.md) and [`README.md`](README.md) are the documentation source of truth; `PROJECT_SPEC.md` has been intentionally removed — do not reference or recreate it.

## 1. Product and technical snapshot

- Co Learn is an **offline native Rust desktop app** for local video courses, built with the [Rune](https://github.com/anomalyco/rune) UI framework (no webview, no JS, no local server, no network).
- Platforms: Linux x86_64 and Windows 10/11. UI language: English LTR; course content may be Persian/Arabic with bidi support.
- Toolchain: Rust **1.99.1**, edition 2024. If `cargo` is missing from `PATH`, use:

  ```sh
  export RUSTUP_HOME="$HOME/.rustup"
  export CARGO_HOME="$HOME/.cargo"
  export PATH="$HOME/.cargo/bin:$PATH"
  ```

- Rune and `rune-kit` are pinned to git rev `ebedb253f7053833a1dc6d0c00513977654bf944` in `Cargo.toml`; `.rune-pin.json` records repo/rev/required patches. `Cargo.lock` is committed. The pinned Rune CLI is only needed for `rune check`/bundling (CI installs it).
- SQLite via `rusqlite` (bundled, WAL, foreign keys, online backup). PDF preview via `pdfium-render` with bundled platform PDFium. Subtitles converted in pure Rust.
- Docs: root `README.md` + `wiki/`:
  - [wiki/Getting-Started.md](wiki/Getting-Started.md)
  - [wiki/User-Guide.md](wiki/User-Guide.md)
  - [wiki/Course-Datasets.md](wiki/Course-Datasets.md)
  - [wiki/Architecture.md](wiki/Architecture.md)
  - [wiki/Data-and-Storage.md](wiki/Data-and-Storage.md)
  - [wiki/Security-and-Privacy.md](wiki/Security-and-Privacy.md)
  - [wiki/UI-and-Design.md](wiki/UI-and-Design.md)
  - [wiki/Development.md](wiki/Development.md)
  - [wiki/Testing.md](wiki/Testing.md)
  - [wiki/Packaging-and-Release.md](wiki/Packaging-and-Release.md)
  - [wiki/Agent-Onboarding.md](wiki/Agent-Onboarding.md)

## 2. Standard commands and validation

```sh
cargo fmt
cargo fmt --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo test
cargo run
```

- CI uses `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`, so local equivalents above are mandatory before declaring work done.
- Run focused tests while iterating (`cargo test service_tests::`, `cargo test headless_ui_course_and_library_flow`), then the full suite before committing.
- Headless snapshots/debug (debug binary includes Rune headless flags; no display server required):

  ```sh
  ./target/debug/co-learn --list-scenes
  ./target/debug/co-learn --snap /tmp/opencode/out.png --scene library --settle --size 1280x800
  ./target/debug/co-learn --snap /tmp/opencode/out.png --scene player --at 0.5 --settle --size 1280x800
  ./target/debug/co-learn --tree /tmp/opencode/tree.json --scene library --settle
  ./target/debug/co-learn --script /tmp/opencode/script.json --frames 24 --every 3
  ```

  Scenes: `library`, `course`, `course-menu`, `player`, `stats`, `settings`.

### Real-data safety

- On this development machine, the real app database is under `~/.local/share/co-learn/co-learn.db` and real courses are under `~/Learning/Maktabkhooneh/`. **Never mutate, migrate, or rescan real data in tests or experiments without a backup.**
- Tests and snapshots must use `tempfile` temp dirs / `AppPaths::new(temp...)` / a temp `HOME`. If you need realistic visual checks, copy the DB/courses to `/tmp/opencode/...` and point `HOME` there.
- The real app may be running; do not kill/restart user processes unless the task explicitly requires it.

## 3. Architecture map

| File | Responsibility | Key rules |
| --- | --- | --- |
| `src/main.rs` | Rune `AppSpec`, scenes, fonts, icon, 36px custom titlebar, close hooks | Contains `#![forbid(unsafe_code)]`; keep startup thin |
| `src/app.rs` | `AppState`, `Screen`, `Modal`, actions, `setup`/`poll`/`on_key`/close hooks, progress tracking, covers | Owns state transitions; calls service; never raw SQL/fs |
| `src/ui.rs` | All views/widgets/colors/titlebar/screens/modals/player overlay+drawer/icons | **Pure view code**; reads state, dispatches actions; no file/DB/process I/O |
| `src/service.rs` | Validated app API, transactions, scan/reconcile orchestration, backup/restore/export, PDF/subtitle/notes/stats methods | Validate everything; return `AppResult`; single `Mutex<Connection>` |
| `src/scanner.rs` | Course scan, `course.json`, Natural Sort ordering, resource attachment, cover detection | Read-only; skip symlinks/hidden/system; warnings |
| `src/resources.rs` | Resource kinds/language tags, encoding detection, SRT/ASS→VTT, VTT parsing, active cues, cache filename | Pure Rust; no ffmpeg; no writes to course dirs |
| `src/db.rs` | SQLite open/PRAGMAs, schema v1, ordered embedded migrations | Never edit a released migration; append new |
| `src/models.rs` | Serde DTOs, `AppError {code,message}`, `AppResult<T>`, enums | Keep codes stable and messages user-readable English |
| `src/security.rs` | `resolve_within`, `resolve_destination_outside_roots`, URL allowlist, HTML sanitize/strip | Security-critical; add tests for every change |
| `src/pdf.rs` | PDFium discovery, size/page/scale limits, RGBA rendering | Bounded limits; fallback-friendly structured errors |
| `src/format.rs` | UTC/local date formats, durations/clocks, Natural Sort, week/month/stats bucketing | Shared helpers; don't duplicate formatting |
| `tests/service_tests.rs` | Service integration (scan/update/progress/subtitles/notes/stats/settings/backup) | Temp dirs only |
| `tests/ui_smoke.rs` | Rune headless UI flows (library/course, player/notes/resources, PDF modal/settings/stats) | Uses stable `.key(...)` lookups |
| `tests/pdf_tests.rs` | Minimal PDF rendered via bundled PDFium | Needs `assets/pdfium/linux-x64/libpdfium.so` or `CO_LEARN_PDFIUM_DIR` |
| `.github/workflows/release.yml` | CI: fmt/clippy/test + `rune check` + bundles (Linux deb/AppImage, Windows win-setup/msix) | Pinned PDFium Chromium 8206; pinned Rune CLI; `--out-dir dist`; appimagetool extracted to `/opt/appimagetool`; Windows SDK `makeappx` located on PATH |

Key assets: `assets/fonts/{Inter.ttf,Vazirmatn.ttf}`, `assets/logo/colearn-logo.{svg,png}` (simple navy rounded square, open book + play cutout, 1024 RGBA), `assets/banners/course-default.{svg,png}` (1600×600 fallback), `assets/pdfium/linux-x64/` + licenses. Course-specific covers live in course folders (`cover.png` + `course.json`), not in the repo. `Cargo.toml` `[package.metadata.rune.bundle]` points `rune bundle` at `assets/logo/colearn-logo.png` (plus name/category) so Linux/Windows installers carry the logo; keep it if adding/moving icons. Windows builds include a target-windows `rune-update` dependency (`win-install` feature) and call `run_if_asked_with_product` early in `src/main.rs` so `win-setup` `.exe` embeds `RNWININSTALL_V1` and self-extracts; keep that hook/revision in sync when updating the Rune pin.

## 4. Non-negotiable engineering constraints

1. **Offline at runtime:** add no HTTP/network/telemetry/remote asset code or crates. Bundled assets only.
2. **Course folders are read-only:** scanning/conversion/notes/etc. never create/modify/delete/rename files inside a course root. Subtitle cache → app cache; DB → app data.
3. **No `unsafe`:** keep `#![forbid(unsafe_code)]`; do not add unsafe blocks anywhere.
4. **Path containment:** canonicalize and verify reads inside course roots (`resolve_within` / scanner dataset path validation). Backup/restore/export destinations must be absolute, existing-parent, and outside all registered course roots. No path traversal or symlink escapes.
5. **Parameterized SQL only:** no string-interpolated user values; use transactions for multi-statement invariants.
6. **UI purity:** `ui.rs` must not touch files, SQLite, or spawn processes. Business updates go through `AppState` actions → `AppService`.
7. **Rune pin integrity:** don't hand-edit `Cargo.lock`/`.rune-pin.json`; if Rune must change, use pinned `rune pins sync`/`rune check` workflow and update both files + CI revision + docs. Never silently pull a newer Rune.
8. **Migrations:** append a new migration and bump `LATEST_SCHEMA_VERSION` in `db.rs`; never edit released migrations.
9. **Progress/completion/session rules** (implemented in `service.rs`, driven by `app.rs` poll):
   - count delta only while playing, scaled by playback rate; ignore seek jumps >2 s in UI; clamp each event to 15 s in service;
   - clamp positions/watched to duration; auto-complete when crossing 90% from below or when playback reaches the end (`poll` detects `PlayerState::Ended`, marks complete, arms the 10 s same-season Up next countdown); never auto-uncomplete; manual `set_video_completed` overrides;
   - report duration only once (when unknown) and recompute chapter duration;
   - reuse watch session within 60 s, fixed local `date_key` at session start; close stale open sessions >10 min at startup.
10. **Subtitles/resources:** same-folder matching only; exact stem first; language tag regex `^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$`; priority exact base → `.vtt` → `.srt` → `.ass`; exactly one primary subtitle per video; cache key `<sha256(path|mtime_ms|size)>`.
11. **Sanitization:** notes HTML through the `ammonia` allowlist; Markdown preview drops raw HTML; never render unsanitized HTML; external URLs only `http`/`https`/`mailto` via `validate_external_url`.
12. **PDF bounds:** ≤64 MiB source, scale clamped 0.25–4.0, max dimension 4096 px, graceful `pdf_unavailable` + "Open with system" fallback.
13. **Settings whitelist:** writable only `theme`, `shortcuts`, `window_state`; `locale`, `close_confirmation`, `db_path` are read-only and must return `read_only_setting`; unknown keys error.
14. **Natural Sort:** keep NFKC + Persian/Arabic digit mapping + lowercase + numeric runs/tie-breaks for all user-facing filename/title ordering.
15. **UI language:** English strings inline in UI/app/service (no `strings.rs`). Keep content bidi/RTL support intact (subtitles/notes/titles).
16. **Stable keys:** `.key("...")` values are test/script API. Renaming requires updating `tests/ui_smoke.rs`, wiki key tables, and any scripts.

## 5. Change recipes

- **New service command:** DTO in `models.rs` → validated implementation in `service.rs` (SQL helpers/rows) → action/state update in `app.rs` → tests in `tests/service_tests.rs` → update `wiki/User-Guide.md` + `wiki/Data-and-Storage.md`.
- **New DB field/table:** append migration in `db.rs`, bump version → update row mapping/DTOs → migration test (fresh + upgrade) → `wiki/Data-and-Storage.md`.
- **Scanning/dataset change:** `scanner.rs`/`resources.rs` → unit tests → service scan/update tests → `wiki/Course-Datasets.md`.
- **UI change:** state/action `app.rs` → widget/screen `ui.rs` using `Colors` + helpers (`button`, `tiny_button`, `progress_bar`, `responsive_grid`, modal sheet) → keys/accessibility labels → `tests/ui_smoke.rs` + headless snapshot dark/light → `wiki/UI-and-Design.md`.
- **Asset/logo/banner change:** edit SVG → render PNG (logo 1024×1024 RGBA transparent; banner 1600×600) → keep `include_bytes!` paths/sizes consistent → `app::tests::embedded_image_assets_decode` → `wiki/UI-and-Design.md`. Per-course banners do not belong in the repo.
- **PDFium/runtime:** `pdf.rs` candidate search order: `CO_LEARN_PDFIUM_DIR`, exe resources/pdfium, exe pdfium, exe assets/pdfium, CARGO_MANIFEST_DIR/assets/pdfium, cwd assets/pdfium. Don't remove vendored Linux lib or license notices.

## 6. Testing expectations

- Test at the lowest layer that proves the change:
  - pure logic → unit tests next to code;
  - DB/service → `tests/service_tests.rs` with temp `AppPaths`;
  - scanner/dataset → `scanner.rs` tests + service where persistence matters;
  - UI flow/keys → `tests/ui_smoke.rs` headless `Runtime`;
  - PDF → `tests/pdf_tests.rs` / `pdf.rs` limits.
- Include error paths and edge cases (invalid dataset/path escape/malformed subtitle/newer DB/seek jump/deleted file/oversized PDF/Persian digits/RTL cues).
- Tests must be deterministic, use temp dirs, never sleep/poll wall-clock, never depend on real home/course data.
- Prior suite: ~38 tests (27 unit, 1 PDF, 7 service, 3 UI smoke). Don't reduce coverage; add assertions when fixing bugs.
- UI changes require visual verification via headless snapshot(s), not only key assertions.
- Update `wiki/Testing.md` if suite structure/commands change.

## 7. Documentation maintenance

- `README.md` is the front-door guide; `wiki/` is the deep reference; `AGENTS.md` is agent instructions.
- If behavior/UX/schema/commands/assets/CI changes, update the matching wiki page(s) and any affected README/AGENTS statements in the same change.
- Keep relative Markdown links valid. No stale references to `PROJECT_SPEC.md`. Avoid claiming features that are not implemented; inspect code when unsure (e.g., actual UI uses a slide-in player drawer, inline strings, seasons grid, Windows `win-setup`/`msix`, Linux `deb`/`AppImage`).
- Keep this file concise and actionable; move long explanations to wiki pages.

## 8. Pitfalls checklist before committing

- [ ] `cargo fmt --check` clean.
- [ ] `cargo clippy --all-targets -- -D warnings` clean.
- [ ] `cargo test` passes completely.
- [ ] No `unsafe`, no network additions, no writes to course folders.
- [ ] All new read paths validated within root; new write destinations outside roots and atomic.
- [ ] New user-visible input sanitized / bounded.
- [ ] Rune pin/lockfile untouched unless intentionally updated with pinned tooling.
- [ ] UI keys/tests/docs updated; headless snapshots reviewed for UI changes.
- [ ] Wiki/README/AGENTS synced with the change.
- [ ] Tests/snapshots used temp data; no real user DB/courses modified or committed.
- [ ] `git diff` reviewed for scope creep, accidental assets, or leftover debug code.

## 9. Quick reference for common gotchas

- `course_banner(course)` prefers loaded course cover (`covers` cache) else embedded default banner; after scan confirmation invalidate `covers.remove(&id)` before `refresh_library()` (handled in `confirm_scan_modal`).
- `chapters.folder_path` is relative `/` (or NULL for the single virtual `Uncategorized` chapter, enforced by partial unique index `idx_chapters_virtual`); `courses.cover_path`, `videos.file_path`, `resources.file_path` are canonical absolute.
- Backups use rusqlite online backup + temp + atomic rename; restore validates source, stages to `co-learn.db.restore`, saves `co-learn.db.bak`, and requires restart (`restart_process`).
- `src/main.rs` registers scenes for headless snapshots and calls `rune::set_app_icon(include_bytes!("../assets/logo/colearn-logo.png"))`.
- Window is a 36px custom titlebar with native controls disabled; window controls (`win-minimize`, `win-maximize`, `win-close`) and drag live in `ui.rs`.
- Player starts automatically in `open_video`; progress accounting lives in `poll`; Escape order: drawer → focus mode → leave player.
- Linux PDF test expects `assets/pdfium/linux-x64/libpdfium.so` (or `CO_LEARN_PDFIUM_DIR`); Windows local runs need `pdfium.dll` staged under `assets/pdfium/windows-x64/`.
- PDFium on CI is downloaded at Chromium build `8206`; release triggers on tags `v*` + `workflow_dispatch`.
