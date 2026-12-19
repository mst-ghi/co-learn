# Development

This page is the contributor workflow guide: setup, conventions, common change recipes, debugging, and pitfalls. For agent-specific instructions see [`AGENTS.md`](../AGENTS.md) and [Agent Onboarding](Agent-Onboarding.md).

## Environment

- **Rust 1.99.1** (edition 2024), Cargo.
- Rune, `rune-kit`, and `rune-update` are pinned to git rev `ebedb253f7053833a1dc6d0c00513977654bf944` in `Cargo.toml`; `.rune-pin.json` records the same rev and required patches (`[]`). The `rune-update-sign` tool at the same rev is installed only in CI to sign update manifests.
- Optional Rune CLI for pin checking/bundling:

  ```sh
  cargo install --git https://github.com/anomalyco/rune \
    --rev ebedb253f7053833a1dc6d0c00513977654bf944 rune-cli
  rune check
  ```

- If rustup lives outside `PATH`:

  ```sh
  export RUSTUP_HOME="$HOME/.rustup"
  export CARGO_HOME="$HOME/.cargo"
  export PATH="$HOME/.cargo/bin:$PATH"
  ```

- Linux system libraries for local runtime: see [Getting Started](Getting-Started.md#linux-x86_64).
- PDFium: Linux binary is in `assets/pdfium/linux-x64/`; Windows local builds need `pdfium.dll` in `assets/pdfium/windows-x64/` or `CO_LEARN_PDFIUM_DIR`.

## Daily commands

```sh
cargo fmt
cargo fmt --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo test
cargo run
```

Before committing, the minimum bar is:

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Do not skip tests because the change is "just UI" — headless UI smoke tests and snapshots catch key regressions. Do not skip clippy because a warning looks unrelated; CI treats warnings as errors.

## Code layout and ownership

| File | Owns | Do not put here |
| --- | --- | --- |
| `src/main.rs` | App entry, Rune `AppSpec`, scenes, fonts, icon, titlebar config, updater supervisor/quit hooks, Linux `--version` stage-warm banner | Business logic |
| `src/app.rs` | `AppState`, screens/modals, user actions, lifecycle hooks, updater state, polling, shortcuts | SQL, filesystem access, raw widget styling |
| `src/ui.rs` | View functions, widgets, colors, titlebar, screens, modals, update settings/dialogs, icons | DB/filesystem calls, network, stateful side effects |
| `src/updater.rs` | Signed GitHub-release update checks/downloads, Ed25519 trust policy, persistent updater state, confirmation-gated install handoff | UI code, extra network clients, telemetry, course writes |
| `src/service.rs` | Public app API, validation, transactions, scanning orchestration, backup/restore, export | Direct UI/Rune widget code |
| `src/scanner.rs` | Folder scan, `course.json`, natural ordering, resource attachment, cover detection | Database writes |
| `src/resources.rs` | Resource kinds, language tags, decoding, SRT/ASS→VTT, VTT parser, cue matching, cache name | UI or DB |
| `src/db.rs` | Connection/PRAGMAs, schema, migrations | Business rules beyond schema |
| `src/models.rs` | DTOs, `AppError`, `AppResult` | Logic-heavy helpers |
| `src/security.rs` | Path containment, destination rules, URL validation, HTML sanitization | Feature-specific behavior |
| `src/pdf.rs` | PDFium discovery, PDF validation, page rendering | UI modal |
| `src/format.rs` | Time/date formatting, natural sort, stats range math | Rune views |
| `tests/` | Service, PDF, headless UI, and updater version-probe integration tests | Production code |

Rules of thumb:

- **UI is pure.** `ui.rs` reads `AppState` and returns an element tree. It never touches the filesystem, opens a DB connection, or shells out.
- **Service is authoritative.** Validate every path/id/input at the service boundary even if the UI already checked it. Confirmation flows rescan from disk rather than trusting UI state.
- **Keep modules narrow.** Add parsing/conversion helpers next to their domain (e.g., subtitle logic in `resources.rs`) and add unit tests there.

## Conventions

### Errors

- Return `AppResult<T>` = `Result<T, AppError>`.
- `AppError { code, message }`: stable snake_case `code`, user-facing English `message`.
- In UI actions, catch errors and call `toast_error(...)` or set a modal error state. Never panic for user-driven failures (missing files, bad PDFs, malformed datasets).
- Log/surface helpful context without leaking secrets (there are none).

### Filesystem and paths

- Never follow symlinks during scanning; skip with a warning.
- Course folders are strictly read-only. Subtitle conversion uses the app cache; DB/notes stay in app data.
- Canonicalize and verify every path that is read within a course root (`resolve_within`) and every destination outside roots (`resolve_destination_outside_roots`).
- Store canonical absolute paths for `courses.cover_path`, `videos.file_path`, `resources.file_path`; store chapter folder paths relative with `/`.

### Time and formatting

- Store timestamps UTC ISO-8601 with milliseconds (`now_utc()` in `format.rs`).
- `date_key` is local `YYYY-MM-DD` fixed at session start.
- Weeks are Monday-based local time; durations are seconds (`REAL` in DB, `f64` in UI).
- Use existing formatters in `format.rs` for display; don't hand-roll duration/date formatting in views.
- Use the shared natural sort comparator; don't use `sort()` on user-facing filenames/titles.

### Data and settings

- Add schema changes as a **new migration**; bump `LATEST_SCHEMA_VERSION`; never edit a released migration. Update [Data and Storage](Data-and-Storage.md).
- New settings keys must be added to the service whitelist with validation and defaults, and documented.
- Backup/restore/export writes must be atomic (temp + rename), destination outside all course roots.
- Progress math belongs in `service.rs` (bounds, 15 s clamp, completion crossing, duration reporting, session reuse).

### Security

- No general network crates, runtime fetch, telemetry, or CDN assets. The only allowed network dependency is the pinned `rune-update` updater (HTTPS to GitHub Releases for the signed manifest and verified payloads).
- No `unsafe` code (`#![forbid(unsafe_code)]`).
- New HTML rendering must sanitize or drop raw HTML; notes allowlist lives in `security.rs`.
- External URLs go through `validate_external_url` (`http`, `https`, `mailto` only).
- New file preview types must enforce size/dimension limits like PDF and text previews.

### UI

- English UI strings, concise labels; content may be Persian/Arabic with bidi support.
- Use theme colors from `Colors`/Rune tokens, not hard-coded colors (except intentional player black/video surface).
- Reuse widget helpers (`button`, `tiny_button`, `progress_bar`, `responsive_grid`, menus, modal sheet) instead of duplicating styles.
- New interactive elements need `.key(...)`, accessible `.role/.label/.focusable` where appropriate, and ideally a headless test assertion.
- Respect reduced motion; use Rune spring/transition helpers as existing screens do.
- Keep keys stable; they are test/script API. Update `tests/ui_smoke.rs` and wiki key tables if you rename one.

### Dependencies and pinning

- Prefer existing crates. Do not add an HTTP client, async runtime, or heavyweight framework; the pinned `rune-update` updater is the only network exception.
- Keep `Cargo.lock` committed.
- Do not bump Rune or `rune-update` manually without checking `.rune-pin.json` and CI; keep `rune`, `rune-kit`, and `rune-update` on the same revision and use the pinned CLI workflow if updating.

## Common change recipes

### Add or change a service command

1. Define/adjust DTOs in `models.rs` if needed.
2. Implement validation and SQL/transaction logic in `service.rs` (use helper functions for shared row mapping).
3. Add or update an `AppState` action in `app.rs` to call it and update UI state/toasts.
4. Add a service test in `tests/service_tests.rs` with a temporary `AppPaths` and temp course folder.
5. Document user-visible behavior in [User Guide](User-Guide.md) and API/storage details in [Data and Storage](Data-and-Storage.md).

### Add a database column or table

1. Append `MIGRATION_V2` (or next version) SQL in `db.rs`; add it to the migration list and bump `LATEST_SCHEMA_VERSION`.
2. Never edit `MIGRATION_V1` once released.
3. Update row mappers/queries in `service.rs` and DTOs in `models.rs`.
4. Add migration test coverage (fresh DB + upgrade from previous version if applicable).
5. Update [Data and Storage](Data-and-Storage.md).

### Change scanning or `course.json`

1. Edit `scanner.rs` (and `resources.rs` for resource/subtitle rules).
2. Preserve read-only behavior, symlink skipping, hidden/system ignores, and warnings.
3. Add scanner unit tests for valid, invalid, and edge cases.
4. Update [Course Datasets](Course-Datasets.md).
5. Run service scan/update tests to ensure reconciliation preserves IDs/progress.

### Add or change a UI screen/component

1. Add any needed state/action in `app.rs`.
2. Build pure view code in `ui.rs` using `Colors` and shared widgets.
3. Ensure responsive behavior with `responsive_grid` or bounded widths.
4. Give interactive elements keys/labels and add `tests/ui_smoke.rs` coverage (and update `/tmp` snapshots).
5. Update [UI and Design](UI-and-Design.md) and `--list-scenes` if adding a scene.
6. Check both dark and light themes (e.g., `--snap` with system dark/light or `--theme`).

### Updater / update UI change

1. Adjust updater configuration, trust policy, state mapping, or runtime orchestration in `src/updater.rs` (keep Ed25519 signature verification required and `auto_install_on_ready=false`).
2. Wire state/actions and quit hooks in `src/app.rs`; keep Linux/Windows `--apply-update` supervisor and installer hooks early in `src/main.rs` before GUI startup.
3. Keep Settings → Updates and update modals in `src/ui.rs` pure (clients dispatch actions only); preserve stable keys (`update-status`, `update-progress`, `update-check`, `update-install`, `update-download`, `update-install-confirm`, `update-download-confirm`, etc.).
4. Add updater logic unit tests in `src/updater.rs` and UI smoke coverage in `tests/ui_smoke.rs`; never use network or real signing keys in tests.
5. Update CI manifest packaging in `.github/workflows/release.yml` (`win-zip`, signed `latest.json`, `UPDATE_SIGNING_KEY` secret) and sync `wiki/Security-and-Privacy.md`, `wiki/Packaging-and-Release.md`, `wiki/User-Guide.md`, and `wiki/UI-and-Design.md`.

### Replace the logo or default banner

1. Update SVG source under `assets/logo/` or `assets/banners/`.
2. Render PNG at the required size (logo 1024×1024 RGBA, banner 1600×600 RGB). See commands in [UI and Design](UI-and-Design.md#assets-and-how-to-update-them).
3. Rebuild; app icon is embedded in `main.rs` and UI logo/banner in `app.rs`.
4. `app::tests::embedded_image_assets_decode` validates dimensions; update expected sizes if you intentionally change them.
5. Keep per-course banners in course folders, not in the repo.

### Add an icon

1. Add an inline SVG `rune::Icon` static in `ui.rs`.
2. Use an icon button helper with a text accessible label and key.
3. Ensure it renders clearly at small sizes in dark/light themes (snapshot check).

## Debugging and headless tooling

Debug builds expose Rune’s headless CLI flags (no display server required):

```sh
./target/debug/co-learn --list-scenes
./target/debug/co-learn --snap out.png --scene library --settle --size 1280x800
./target/debug/co-learn --snap out.png --scene course --settle --size 1280x800
./target/debug/co-learn --snap out.png --scene player --at 0.5 --settle --size 1280x800
./target/debug/co-learn --tree tree.json --scene library --settle
./target/debug/co-learn --snap out.png --scene stats --settle --size 1280x800
./target/debug/co-learn --snap out.png --scene settings --settle --size 1280x800
```

Registered scenes (`main.rs`): `library`, `course`, `course-menu`, `player`, `stats`, `settings`.

- `--script file.json --frames N --every K` drives input scripts against the deterministic virtual clock (see notes in [Testing](Testing.md)).
- Use the tree dump to verify element presence, bounds, and text when a snapshot is hard to read.
- **Protect real data:** running with your normal `HOME` opens your real library DB. For visual checks with real courses, copy the database and/or courses to a temp home (e.g., `/tmp/opencode/...`) or set a temporary home; don't point experimental builds at your only DB without a backup.
- The real app can be run with `cargo run` or the debug binary; window titlebar is custom (`controls(false)`), so window controls and dragging are implemented in-app.

### Debugging a UI interaction headlessly

1. Add/keep stable keys on elements (`.key("...")`).
2. Use `tests/ui_smoke.rs` pattern: create temp `AppPaths`, `open_with_paths`, `setup`, drive `AppState` actions, build `Runtime`, call `rt.frame(dt)`, assert keys exist/absent, simulate pointer events via `rt.find(key)` + `rt.pointer_down/up`.
3. Iterate with `cargo test headless_ui_ -- --nocapture`.

## Pitfalls

1. **Rune `ImageCache` lifetimes:** images must be created through `ImageCache` with the Rune waker and kept in `AppState`. Don't try to construct raw GPU images outside the runtime.
2. **View purity:** closures passed to widgets in `ui.rs` receive `&mut AppState`; don't capture stale clones of state that bypass updates.
3. **Player delta accounting:** use `player_snapshot()` and the existing `poll` math; do not compute watched time from wall time in the UI. Seeks/non-playing intervals must not count.
4. **WAL backups:** never copy `co-learn.db` directly; use online backup.
5. **Virtual chapter uniqueness:** database has a partial unique index on `chapters(course_id) WHERE folder_path IS NULL`; don't insert a second virtual chapter.
6. **Primary subtitles:** scanner assigns exactly one primary subtitle per video; updates/inserts must preserve this invariant (`is_primary` column).
7. **Path storage:** chapter `folder_path` is relative; video/resource/cover paths are canonical absolute. Mixing them breaks reconciliation and `resolve_within`.
8. **Natural sort:** Persian/Arabic digits and numeric runs are handled; don't revert to plain lexicographic sorting.
9. **Dataset path validation:** reject absolute/`..`/escaped paths and fall back cleanly on invalid JSON/version; warnings appear in preview.
10. **Covers cache:** after a rescan that may change a cover, invalidate the cached image for that course id and refresh covers.
11. **Settings whitelist:** read-only keys must still reject writes (`read_only_setting`); unknown keys error.
12. **Rune pin:** changing dependencies or Rune rev requires updating `.rune-pin.json`/lockfile through the pinned tooling, not ad-hoc edits.
13. **PDFium tests:** on Linux the test expects `assets/pdfium/linux-x64/libpdfium.so` (or `CO_LEARN_PDFIUM_DIR`); don't delete the binary.
14. **Tab/space formatting:** run `cargo fmt` before committing; CI enforces `--check`.

## Documentation maintenance

When behavior changes, update the closest wiki page plus any relevant section in `README.md` or `AGENTS.md`:

- user-facing behavior → `wiki/User-Guide.md`
- dataset/scanning → `wiki/Course-Datasets.md`
- architecture/modules → `wiki/Architecture.md`
- schema/progress/stats/backup → `wiki/Data-and-Storage.md`
- security boundaries → `wiki/Security-and-Privacy.md`
- screens/keys/assets → `wiki/UI-and-Design.md`
- test layout/commands → `wiki/Testing.md`
- CI/releases/packaging → `wiki/Packaging-and-Release.md`

Keep links relative and valid; there is no `PROJECT_SPEC.md` anymore — the wiki and `README.md` are the source of truth.
