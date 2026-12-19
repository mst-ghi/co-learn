# Agent Onboarding

A compact orientation for coding agents. The normative instructions live in [`AGENTS.md`](../AGENTS.md); this page gives the fastest path to being productive without breaking the app.

## 60-second context

- **What it is:** Co Learn, an offline-first native Rust desktop app for local video courses, built with the Rune UI framework (no webview, no JS or local server). The only network path is the signed GitHub-release updater via pinned `rune-update`; course data stays local.
- **Stack:** Rust edition 2024; Rune + `rune-kit` + `rune-update` pinned to git rev `ebedb253f7053833a1dc6d0c00513977654bf944`; SQLite via `rusqlite` (bundled, WAL); PDFium via `pdfium-render`; `image`; `ammonia`; pure-Rust subtitle conversion.
- **State/UI pattern:** one `AppState` in `src/app.rs`; pure `view` in `src/ui.rs`; all validation/storage in `src/service.rs` + modules.
- **Data:** local SQLite DB at Rune `AppDirs("co-learn")` data dir (`co-learn.db`), updater state (`updater-store.json`), subtitle and update caches under the cache dir (`subtitles/`, `updates/`); course folders are read-only.
- **Docs:** this wiki + root `README.md`. `PROJECT_SPEC.md` has been removed; do not resurrect or reference it.

## Commands

```sh
export RUSTUP_HOME="$HOME/.rustup" CARGO_HOME="$HOME/.cargo" PATH="$HOME/.cargo/bin:$PATH"  # if needed
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run
```

Headless snapshots (debug binary; no display server needed):

```sh
./target/debug/co-learn --list-scenes
./target/debug/co-learn --snap /tmp/opencode/out.png --scene library --settle --size 1280x800
./target/debug/co-learn --snap /tmp/opencode/out.png --scene player --at 0.5 --settle --size 1280x800
./target/debug/co-learn --tree /tmp/opencode/tree.json --scene library --settle
```

Use a temp `HOME`/copied DB for anything data-mutating. Never corrupt a real user DB.

## File finder

| Task | Look at |
| --- | --- |
| Add/modify UI screen or widget | `src/ui.rs`, `src/app.rs`, `tests/ui_smoke.rs` |
| Add/modify service command | `src/service.rs`, `src/models.rs`, `tests/service_tests.rs`, `src/app.rs` |
| Folder scanning / `course.json` / covers | `src/scanner.rs`, `tests` unit tests, `wiki/Course-Datasets.md` |
| Subtitle/resource logic | `src/resources.rs`, `tests/service_tests.rs`, `src/service.rs` |
| DB schema / migration | `src/db.rs`, `src/service.rs`, `wiki/Data-and-Storage.md` |
| Path/URL/HTML security | `src/security.rs`, `src/scanner.rs` (`resolve_dataset_path`), `src/pdf.rs` |
| PDF preview | `src/pdf.rs`, `src/ui.rs` modal, `tests/pdf_tests.rs` |
| Progress/stats/sessions | `src/service.rs`, `src/format.rs`, `src/app.rs` poll logic |
| Backup/restore/export | `src/service.rs`, `src/security.rs`, `wiki/Data-and-Storage.md` |
| Icons/logo/banners/fonts | `src/ui.rs` icons, `assets/`, `src/main.rs`, `src/app.rs` |
| Automatic updates | `src/updater.rs`, `src/app.rs` hooks/state, `src/main.rs` supervisor + Linux `--version` stage-warm banner hooks, `src/ui.rs` Settings Updates/modals, `tests/ui_smoke.rs`, `tests/version_probe.rs`, `.github/workflows/release.yml`, `wiki/Security-and-Privacy.md`, `wiki/Packaging-and-Release.md` |
| CI / packaging | `.github/workflows/release.yml`, `Cargo.toml`, `.rune-pin.json`, `wiki/Packaging-and-Release.md` (win-zip, signed `latest.json`, `UPDATE_SIGNING_KEY` secret) |

## Non-negotiable guardrails

1. **Offline-first; signed updater-only network:** the only outbound HTTP is the pinned `rune-update` updater fetching the Ed25519-signed GitHub-release manifest and SHA-256-verified payloads over HTTPS. No other HTTP/network code, remote assets/CDNs, or telemetry; installation always requires explicit confirmation.
2. **Course folders are read-only:** scanning, previews, subtitles, and notes never write into them. Subtitle cache goes to app cache; DB/notes to app data.
3. **No `unsafe`:** `#![forbid(unsafe_code)]`.
4. **Validate at service boundary:** canonicalize and contain every read path; destinations for backup/restore/export must be absolute, parent-existing, and outside all course roots.
5. **UI never does I/O:** no `std::fs`, SQL, or process spawning in `src/ui.rs`.
6. **Keep the Rune pin and lockfile:** don't bump Rune/`rune-update` or rewrite `Cargo.lock` by hand; keep `rune`, `rune-kit`, and `rune-update` on the same pinned revision and use pinned tooling if updating.
7. **Don't edit released migrations:** add a new migration + bump `LATEST_SCHEMA_VERSION`.
8. **Sanitize HTML and drop raw Markdown HTML:** notes via `ammonia` allowlist; Markdown preview raw HTML dropped; PDF limits enforced.
9. **Progress/session rules live in service:** 15 s clamp, 2 s seek-jump ignore (UI), 90% auto-complete crossing and end-of-video completion without auto-uncomplete, 60 s session reuse, local `date_key`.
10. **Settings whitelist:** add keys with validation/defaults; preserve read-only errors for `locale`, `close_confirmation`, `db_path`.
11. **Stable test keys:** `.key("...")` values are used by headless tests/scripts; update tests/wiki when renaming.
12. **Documentation:** update the relevant wiki page(s) and README/AGENTS for behavioral or workflow changes.

## Standard workflow for a change

1. Read `AGENTS.md`, then the relevant wiki page(s) and source files.
2. Make the smallest coherent change in the right layer.
3. Add/adjust tests at the right layer (unit, service, UI smoke, PDF).
4. Run `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
5. For UI: inspect headless snapshot(s) (dark/light, relevant size) using safe temporary data.
6. Update docs/wiki if behavior, keys, assets, schema, or commands changed.
7. Summarize changes, validation evidence, and any follow-ups.

## Definition of done

- Behavior implemented with validation and structured errors.
- Tests cover the new behavior and key edge cases.
- Formatting/clippy/tests clean.
- UI verified headlessly when applicable.
- Wiki/README/AGENTS accurate (no stale `PROJECT_SPEC.md` links).
- No secret/real-user data committed; assets and PDFium licensing intact.

## Known traps

- `ImageCache` images must be built via Rune with its waker; keep them in `AppState`.
- Backups must use SQLite online backup, never raw copy while WAL is active.
- Virtual chapter is unique per course via partial index; `folder_path` is relative while video/resource/cover paths are canonical absolute.
- Exactly one primary subtitle per video; ordering priority is exact stem → `.vtt` → `.srt` → `.ass`.
- Course cover cache keyed by course id must be invalidated after a rescan (`covers.remove(&id)` before `refresh_library`).
- Rune views are pure; dispatch mutations through `&mut AppState` actions/closure helpers.
- Real data lives under `~/.local/share/co-learn` on Linux and real courses under `~/Learning/Maktabkhooneh`; never mutate them in tests or headless experiments without a backup and temporary home.

## Where to read next

- [Architecture](Architecture.md) — layer map and data flows.
- [Data and Storage](Data-and-Storage.md) — schema and persistence rules.
- [Course Datasets](Course-Datasets.md) — scan/dataset contract.
- [Security and Privacy](Security-and-Privacy.md) — containment/sanitization rules.
- [UI and Design](UI-and-Design.md) — screen structure, keys, assets.
- [Development](Development.md) — recipes and pitfalls.
- [Testing](Testing.md) — suite map and headless patterns.
- [Packaging and Release](Packaging-and-Release.md) — CI, release formats, and signed update manifest.
