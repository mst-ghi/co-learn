# Packaging and Release

Co Learn is distributed as native desktop bundles for Linux x86_64 and Windows 10/11. Releases are produced by `.github/workflows/release.yml` using the pinned Rune CLI.

## Release workflow overview

- **Triggers:** push tags matching `v*`, plus manual `workflow_dispatch`.
- **Permissions:** `contents: write` (used to attach assets to a GitHub Release on tags).
- **Matrix:**

| Runner | `rune bundle --format` | Uploaded artifacts |
| --- | --- | --- |
| `ubuntu-22.04` | `deb`, `appimage` | `dist/*.deb`, `*.AppImage`, `*.bundle.json` |
| `windows-latest` | `win-setup`, `msix` | `*.msix`, `*.exe`, `*.bundle.json` |

No RPM, MSI, or NSIS packages are produced. Windows produces an MSIX package and a self-extracting setup `.exe` (with the `RNWININSTALL_V1` marker embedded via the `rune-update` `win-install` hook); Linux produces `.deb` and `.AppImage`.

### Steps (both jobs)

1. `actions/checkout@v4`.
2. Install Rust stable toolchain with `rustfmt` and `clippy` (`dtolnay/rust-toolchain@stable`).
3. Cache Cargo build artifacts (`Swatinem/rust-cache@v2`).
4. Platform setup:
   - **Linux:** `apt-get` installs `libxkbcommon0`, `libwayland-client0`, `libxkbcommon-x11-0`, `mesa-vulkan-drivers`, `libgstreamer1.0-0`, `libgstreamer-plugins-base1.0-0`, `gstreamer1.0-plugins-good`, `gstreamer1.0-plugins-bad`, `gstreamer1.0-libav`, `appimagetool`. It then downloads PDFium from `bblanchon/pdfium-binaries` (Chromium build `8206`, `pdfium-linux-x64.tgz`) and places `libpdfium.so` under `assets/pdfium/linux-x64/`.
   - **Windows (pwsh):** downloads the Chromium `8206` `pdfium-win-x64` archive and stages `pdfium.dll` at `assets/pdfium/windows-x64/pdfium.dll`.
5. **Quality gates:**
   - `cargo fmt --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
6. Install the pinned Rune CLI:
   ```sh
   cargo install --git https://github.com/anomalyco/rune \
     --rev ebedb253f7053833a1dc6d0c00513977654bf944 rune-cli
   ```
7. `rune check` — verifies Rune git URL/revision, patches, and Cargo.lock alignment using `.rune-pin.json` (no network needed for pins logic beyond installed CLI).
8. `cargo build --release`.
9. `rune bundle --format <formats> --out-dir dist`.
10. Upload artifacts with `actions/upload-artifact@v4` named `co-learn-${{ runner.os }}`.
11. On tag pushes, `softprops/action-gh-release@v2` publishes the release assets and bundle receipts (`.bundle.json` SHA-256/BLAKE3 metadata).

Check `.github/workflows/release.yml` for the exact current action versions and download URLs before changing release steps.

## Runtime requirements for packaged apps

### Linux

- x86_64 with Vulkan-capable graphics/Mesa (Rune renderer).
- Wayland/X11 libraries (`libxkbcommon`, `libwayland-client`, etc.).
- GStreamer 1.0 with good/bad/libav plugin sets for video playback. If a codec is unavailable, the player shows an English error instead of crashing.
- PDF preview uses the bundled `libpdfium.so`; no system PDFium required.

### Windows

- Windows 10/11 x64.
- Media Foundation codecs available on the OS; unsupported codecs show an English error.
- PDFium DLL is bundled alongside app resources; if missing/unloadable, PDFs show an error with "Open with system".

## Local packaging

To build bundles locally you need the pinned Rune CLI and platform packaging tools:

```sh
cargo build --release
rune bundle --format deb --out-dir dist
rune bundle --format appimage --out-dir dist
# Windows:
rune bundle --format msix --out-dir dist
rune bundle --format win-setup --out-dir dist
```

Notes:

- `appimagetool` must be available for AppImage bundling. CI downloads the official AppImage, extracts it without FUSE into `/opt/appimagetool`, and symlinks `AppRun` as `/usr/local/bin/appimagetool`.
- Windows MSIX bundling needs `makeappx.exe` from the Windows SDK on `PATH`; CI locates it in `Windows Kits\10\bin` and exports its directory to `GITHUB_PATH`.
- The Windows setup `.exe` self-extracts only when the launcher binary embeds the `RNWININSTALL_V1` marker. `src/main.rs` calls `rune_update::win_install::run_if_asked_with_product` at startup under `#[cfg(windows)]`, backed by the target-windows `rune-update` dependency with the `win-install` feature in `Cargo.toml`.
- PDFium binaries must be present at the expected `assets/pdfium/<platform>/` paths before building.
- `Cargo.lock` and the Rune pin are part of the release provenance; don't regenerate them casually.
- `[package.metadata.rune.bundle]` sets the packaged app name (`Co Learn`), category, and `icon = "assets/logo/colearn-logo.png"`; without `icon`, Rune falls back to a transparent placeholder for AppImage/MSIX and omits the icon from `.deb` desktop entries.
- `rune bundle` emits `.bundle.json` receipts (hashes/metadata) next to artifacts; CI uploads them too.

## Versioning and tagging

1. Update the crate version in `Cargo.toml` (and `Cargo.lock` via `cargo update -p co-learn --precise <version>` or a normal build) to match the intended release.
2. Ensure `README.md`/wiki/`AGENTS.md` reflect user-visible changes and app version references are dynamic (`app_version` comes from `CARGO_PKG_VERSION`).
3. Run local validation (`cargo fmt --check`, clippy, tests).
4. Commit and create an annotated tag `vX.Y.Z`, then push the tag:
   ```sh
   git tag -a v0.1.0 -m "Co Learn v0.1.0"
   git push origin v0.1.0
   ```
5. Watch the release workflow; verify all four bundles and `.bundle.json` receipts attach to the GitHub Release.
6. Optionally smoke-test installers:
   - Linux: install `.deb` or run `.AppImage`; confirm playback, subtitles, PDF preview.
   - Windows: install/run MSIX or setup `.exe`; confirm playback and PDF preview.

## Release checklist

- [ ] Version bumped consistently (`Cargo.toml`, lockfile).
- [ ] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass locally.
- [ ] `rune check` passes (if Rune CLI installed).
- [ ] PDFium is staged for both platforms by CI (or present locally).
- [ ] Linux GStreamer/Vulkan runtime dependencies documented/tested.
- [ ] App icon (`assets/logo/colearn-logo.png`) and default banner (`assets/banners/course-default.png`) decode and look correct.
- [ ] `README.md`, wiki pages, and `AGENTS.md` are up to date; no stale references to removed files.
- [ ] Tag pushed; workflow green; release artifacts verified.

## Third-party licenses

- Inter and Vazirmatn fonts are bundled under `assets/fonts/` (see upstream licenses when redistributing).
- PDFium third-party license notices are under `assets/pdfium/licenses/` (and platform binary directory license files).
- Rune and other Cargo dependencies are subject to their respective licenses; see `Cargo.toml`/crate metadata.
- The project itself is MIT licensed.
