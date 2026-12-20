# Testing

Co Learn has no JavaScript test runner. All tests are Rust (`cargo test`), including service integration tests, PDF rendering, Rune headless UI smoke tests, and the Linux updater version probe. The current suite is **43 tests** (29 unit, 1 PDF, 7 service, 5 headless Rune UI, 1 updater version probe).

## Running tests

```sh
cargo test                                   # everything
cargo test --lib                             # unit tests in src modules only
cargo test --test service_tests              # service integration suite
cargo test --test ui_smoke                   # headless Rune UI tests
cargo test --test pdf_tests                  # PDFium render test
cargo test --test version_probe              # Linux staged-update --version banner
cargo test headless_ui_course_and_library_flow -- --nocapture
```

CI runs formatting, clippy, and the full workspace test suite, then builds release bundles and (on tags) publishes a signed update manifest (see [Packaging and Release](Packaging-and-Release.md)).

## Test suite map

### Unit tests (inside `src/`)

| Module | Focus |
| --- | --- |
| `format.rs` | Natural sort (Persian/Arabic digits, leading zeros, case, tie-breaking), durations/clock formatting, English number/date formatting, week/month/previous-period math |
| `resources.rs` | Resource kind mapping, language tags/labels, SRT→VTT, ASS→VTT, malformed subtitles, VTT parsing/cues/RTL, BOM/UTF-8/Windows-1256 decoding, cache filename identity |
| `db.rs` | Fresh database migrations, idempotent migrations, foreign-key cascades, newer-database refusal, virtual-chapter partial unique index |
| `security.rs` | `resolve_within` safe/escape/symlink cases, note HTML sanitization (`script`, dangerous links), external URL validation |
| `scanner.rs` | Basic folder scan (chapters, videos, resources, virtual chapter), subtitle primacy/order, dataset ordering and validation, invalid dataset fallback, undeclared natural sorting, nested-video warnings |
| `app.rs` | Embedded logo/default banner decode and dimensions (`embedded_image_assets_decode`) |
| `updater.rs` | Update config validation and required Ed25519 trust policy, progress percentage/byte formatting, update prompt mapping |

### Integration tests (`tests/`)

| File | Focus |
| --- | --- |
| `tests/service_tests.rs` | `scan_course_folder`/confirm/list/course detail; update structure preserving progress and removing deleted files; progress clamping, sessions, completion rules; subtitles/text/notes/bookmarks/export; stats buckets/weekly/streak/series; settings validation, backup/restore; stale open sessions cleaned on startup |
| `tests/ui_smoke.rs` | Headless Rune flows: course/library with scan modal + cover/banner rendering; player open, auto-play state, drawer opening with notes, subtitles; PDF modal via real minimal PDF, resource preview, settings/stats screens; Settings → Updates status/progress, Ready install action, Update Ready confirmation modal, and Disabled state; confirmation dialog action footer is right-aligned and Escape dismisses it |
| `tests/pdf_tests.rs` | PDFium loads the bundled Linux library and renders a minimal PDF page to RGBA |
| `tests/version_probe.rs` | Linux staged-binary probe: `RUNE_STAGE_WARM=1 --version` prints `co-learn <version> (stable)` and exits 0 without a display server |

Integration tests use `tempfile::tempdir()` for data/courses, `AppPaths::new(data, cache, logs)`, and `open_with_paths` so they never touch a user's real library. `tests/ui_smoke.rs` sets up `AppState` via `open_with_paths` + `setup(&mut state, Arc::new(|| {}))`, then builds a Rune `Runtime` with `Env { system_dark, scale }` and drives actions/pointer events. Because no app handle is attached, the updater stays `Disabled` in tests and no network worker starts; updater tests never make network requests. Tests also verify the course cover from a `course.json` dataset is detected and loaded.

### Headless UI test pattern

```rust
let dir = tempfile::tempdir().unwrap();
let root = dir.path().join("Course");
touch(&root.join("Chapter 1/01 - Intro.mp4"), b"not a real video");
touch(&root.join("cover.png"), include_bytes!("../assets/banners/course-default.png"));
touch(&root.join("course.json"), br#"{"version":1,"title":"Course","cover":"cover.png"}"#);

let mut state = new_state(dir.path());     // open_with_paths + setup
state.start_add_course(root);
assert!(matches!(state.modal, Some(Modal::ScanPreview { .. })));
state.confirm_scan_modal();

let mut rt = Runtime::new(state, co_learn::ui::view, (1280.0, 800.0), Env { system_dark: true, scale: 1.0 });
rt.frame(0.0);
assert!(rt.find("course-card-1").is_some());
```

Use `rt.update(|s, _| ...)` to mutate state between frames and `rt.find("key")` + `rt.pointer_down/up` to simulate clicks. See `tests/ui_smoke.rs` for full examples including the PDF preview modal and notes drawer.

## PDF test specifics

- Requires the bundled Linux x64 `assets/pdfium/linux-x64/libpdfium.so` or `CO_LEARN_PDFIUM_DIR` pointing at a directory containing `libpdfium.so`.
- The test constructs a tiny PDF in memory and calls `page_count` / `render_page` through `src/pdf.rs`; it validates RGBA output dimensions.
- On environments without PDFium the PDF test will fail with a clear error; ensure the binary is present in CI (the release workflow downloads Chromium `8206` PDFium for Linux and Windows) and in local checkouts.
- Windows local test runs need `pdfium.dll` under `assets/pdfium/windows-x64/` or `CO_LEARN_PDFIUM_DIR`.

## Adding tests

Choose the lowest-cost layer that proves the behavior:

1. **Pure logic** (sorting, formatting, parsing, sanitization, path checks) → unit test in the owning `src/*.rs` module near existing `#[cfg(test)]`.
2. **Service/database behavior** → add to `tests/service_tests.rs` with temp dirs and `AppService`. Assert database state across operations, ID preservation on updates, cascade behavior, and error codes.
3. **Scanning/dataset rules** → extend `scanner.rs` tests and, if DB persistence matters, `service_tests.rs`.
4. **UI wiring/key presence/flow** → extend `tests/ui_smoke.rs`; keep keys stable or update tests + docs.
5. **Visual/layout changes** → generate headless snapshots locally and inspect them; unit tests don't replace visual review.

Guidelines:

- No test should depend on the developer's home directory, real courses, or real database.
- Avoid timing sleeps; headless tests use deterministic frames and virtual time. Updater tests must not touch the network, real signing keys, or real app data.
- Test error paths and edge cases, not only happy paths (invalid dataset, path escapes, malformed subtitles, newer DB, oversized PDFs, deleted files on rescan, seek jumps in progress).
- Include Persian/Arabic text cases when touching sorting, subtitles, or bidi UI.

## Headless snapshots and scripts

Debug builds include Rune headless CLI flags. Useful commands:

```sh
./target/debug/co-learn --list-scenes
./target/debug/co-learn --snap /tmp/opencode/library.png --scene library --settle --size 1280x800
./target/debug/co-learn --snap /tmp/opencode/player.png --scene player --at 0.5 --settle --size 1280x800
./target/debug/co-learn --tree /tmp/opencode/tree.json --scene library --settle
./target/debug/co-learn --script /tmp/opencode/script.json --frames 24 --every 3 --strip /tmp/opencode/strip.png
```

- Scenes are registered in `main.rs` (`library`, `course`, `course-menu`, `player`, `stats`, `settings`).
- Add `--theme dark` / `--theme light` or test with `Env { system_dark }` for theme coverage where supported.
- Scripts replay pointer/key events against the virtual clock; pointer steps address elements by stable key (e.g. tap `add-note` to open the Notes drawer). The Rune checkout/docs describe the JSON script schema (`/tmp/opencode/rune/crates/rune/README.md` in this workspace's tooling environment is not part of the repo; use upstream Rune docs).
- Use a disposable home directory when snapshots need real-looking data: copy your DB/course fixture to `/tmp/...` and set `HOME` accordingly. Never run destructive tests against your main DB.

## CI validation

The release workflow runs on every trigger:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

plus `rune check` after installing the pinned Rune CLI, then builds release binaries and bundles. On tag pushes, a separate publish job downloads both platform artifacts, installs pinned `rune-update-sign`, signs `latest.json` with the `UPDATE_SIGNING_KEY` secret, and creates the GitHub Release. A PR should pass the three cargo commands locally before review.

## Definition of done for tests

- [ ] New/changed behavior has at least one test at the right layer.
- [ ] Error paths and boundary values are covered where relevant.
- [ ] `cargo fmt --check` passes.
- [ ] `cargo clippy --all-targets -- -D warnings` passes.
- [ ] `cargo test` passes entirely (no ignored failures); updater tests use no network or real secrets.
- [ ] UI changes were inspected via headless snapshot(s) in dark/light and relevant window sizes.
- [ ] Wiki/README/AGENTS updated if behavior or developer workflow changed.
