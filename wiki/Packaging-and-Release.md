# Packaging and Release

Co Learn is distributed as native desktop bundles for Linux x86_64 and Windows 10/11. Releases are produced by `.github/workflows/release.yml` using the pinned Rune CLI; tag releases also run a publish job that signs the update manifest `latest.json` with `rune-update-sign`.

## Release workflow overview

- **Triggers:** push tags matching `v*`, plus manual `workflow_dispatch`.
- **Permissions:** `contents: write` (used to attach assets to a GitHub Release on tags).
- **Matrix:**

| Runner | `rune bundle --format` | Uploaded artifacts |
| --- | --- | --- |
| `ubuntu-22.04` | `deb,appimage` | `dist/*.deb`, `*.AppImage`, `*.bundle.json` |
| `windows-latest` | `win-setup,msix,win-zip` | `*.msix`, `*.exe`, `*.zip`, `*.bundle.json` |

No RPM, MSI, or NSIS packages are produced. Windows produces an MSIX package, a self-extracting setup `.exe` (with the `RNWININSTALL_V1` marker embedded via the `rune-update` `win-install` hook), and a portable `win-zip` archive used as the in-place updater payload. Linux produces `.deb` and `.AppImage`. Each OS runs one `rune bundle` invocation with comma-separated formats (`deb,appimage` or `win-setup,msix,win-zip`) so the single `co-learn.bundle.json` receipt records every artifact.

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
9. Bundle in a single invocation per OS:
   - Linux: `rune bundle --format deb,appimage --out-dir dist`
   - Windows: `rune bundle --format win-setup,msix,win-zip --out-dir dist`
10. Upload artifacts with `actions/upload-artifact@v4` named `co-learn-${{ runner.os }}` (Linux: `.deb`, `.AppImage`, `.bundle.json`; Windows: `.msix`, `.exe`, `.zip`, `.bundle.json`).
11. On tag pushes, a separate `publish` job (`needs: build`, `ubuntu-22.04`) runs:
    - downloads `co-learn-Linux` to `dist/linux` and `co-learn-Windows` to `dist/windows` with `actions/download-artifact@v4`;
    - installs pinned `rune-update-sign`:
      ```sh
      cargo install --git https://github.com/anomalyco/rune \
        --rev ebedb253f7053833a1dc6d0c00513977654bf944 rune-update \
        --bin rune-update-sign --features manifest-sign --locked
      ```
    - generates the signed manifest from both receipts with the `UPDATE_SIGNING_KEY` secret:
      ```sh
      rune-update-sign manifest \
        --app co-learn --artifact co-learn --channel stable \
        --version "${GITHUB_REF_NAME#v}" --sequence "${{ github.run_number }}" \
        --from-bundle "dist/linux/co-learn.bundle.json@https://github.com/${{ github.repository }}/releases/download/${{ github.ref_name }}" \
        --from-bundle "dist/windows/co-learn.bundle.json@https://github.com/${{ github.repository }}/releases/download/${{ github.ref_name }}" \
        --key-env UPDATE_SIGNING_KEY --rollout 100 \
        --notes "Co Learn ${GITHUB_REF_NAME#v}" -o dist/latest.json
      ```
    - copies the receipts to unique names `co-learn-linux.bundle.json` / `co-learn-windows.bundle.json`;
    - publishes the GitHub Release with `softprops/action-gh-release@v2` named `Co Learn ${{ github.ref_name }}`, attaching `.deb`, `.AppImage`, setup `.exe`, `.msix`, `win-zip`, both renamed receipts, and `latest.json`.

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
# Linux:
rune bundle --format deb,appimage --out-dir dist
# Windows:
rune bundle --format win-setup,msix,win-zip --out-dir dist
```

Notes:

- `appimagetool` must be available for AppImage bundling. CI downloads the official AppImage, extracts it without FUSE into `/opt/appimagetool`, and symlinks `AppRun` as `/usr/local/bin/appimagetool`.
- Windows MSIX bundling needs `makeappx.exe` from the Windows SDK on `PATH`; CI locates it in `Windows Kits\10\bin` and exports its directory to `GITHUB_PATH`.
- The Windows setup `.exe` self-extracts only when the launcher binary embeds the `RNWININSTALL_V1` marker. `src/main.rs` calls `rune_update::win_install::run_if_asked_with_product` at startup under `#[cfg(windows)]`, backed by the target-windows `rune-update` dependency with the `win-install` feature in `Cargo.toml`.
- PDFium binaries must be present at the expected `assets/pdfium/<platform>/` paths before building.
- `Cargo.lock` and the Rune pin are part of the release provenance; don't regenerate them casually.
- `[package.metadata.rune.bundle]` sets the packaged app name (`Co Learn`), category, and `icon = "assets/logo/colearn-logo.png"`; without `icon`, Rune falls back to a transparent placeholder for AppImage/MSIX and omits the icon from `.deb` desktop entries.
- `rune bundle` emits `co-learn.bundle.json` next to artifacts with hashes/metadata. A single invocation with all comma-separated formats records every artifact; separate format invocations overwrite the same receipt, so use one call per OS.
- Update supervisors run early in `src/main.rs`: Linux uses `rune_update::linux::run_if_asked_with_config`, and Windows uses `rune_update::win_install::run_if_asked_with_product` plus the `--apply-update` supervisor (`rune_update::windows::run_if_asked_with`). Keep these hooks alongside the pinned `rune-update` revision.
- Linux staged-binary verification runs the unpacked/AppImage binary with `RUNE_STAGE_WARM=1 --version` under a display-free, scrubbed environment. `src/main.rs` therefore calls `rune::handoff::stage_warm_linux_on_version_if_asked` before Rune initialises so the binary prints `co-learn <version> (stable)` and exits 0; `tests/version_probe.rs` guards this contract.
- In-place auto-update support is platform/install dependent: writable AppImages and writable unpacked user installs (`<root>/bin/co-learn` + `install.json`) update on Linux; Windows per-user `win-setup` installs update in place with the `win-zip` payload. `.deb`, `.rpm`, read-only AppImages, and unsupported layouts show the manual download page; MSIX is not self-updating. Updater state lives in `<data>/updater-store.json` and staging in `<cache>/updates/`, never in course folders.
- `latest.json` is signed by the Ed25519 seed in the repository secret `UPDATE_SIGNING_KEY` (base64 32-byte seed). The matching public key is embedded as `UPDATE_PUBLIC_KEY` in `src/updater.rs`; never commit the seed or print it in logs.

## Versioning and tagging

1. Update the crate version in `Cargo.toml` (and `Cargo.lock` via `cargo update -p co-learn --precise <version>` or a normal build) to match the intended release.
2. Ensure `README.md`/wiki/`AGENTS.md` reflect user-visible changes and app version references are dynamic (`app_version` comes from `CARGO_PKG_VERSION`).
3. Run local validation (`cargo fmt --check`, clippy, tests).
4. Commit and create an annotated tag `vX.Y.Z`, then push the tag:
   ```sh
   git tag -a v0.3.2 -m "Co Learn v0.3.2"
   git push origin v0.3.2
   ```
5. Watch the release workflow (`build` Linux/Windows + `publish`); verify both renamed receipts, all installers (`.deb`, `.AppImage`, setup `.exe`, `.msix`, `win-zip`), and signed `latest.json` attach to the GitHub Release. Check `latest.json` contains the expected target keys (`linux-x64-appimage`, `linux-x86_64-deb`, `windows-x86_64`, `windows-x86_64-setup`, `windows-x86_64-msix`) and that Steps 4-5 report green.
6. Optionally smoke-test installers and updates:
   - Linux: install `.deb` or run writable `.AppImage`; confirm playback, subtitles, PDF preview, Settings → Updates status, and (for writable AppImage) signed update detection.
   - Windows: install/run MSIX or setup `.exe`; confirm playback, PDF preview, Settings → Updates status, and in-place update detection for setup installs.

## Release checklist

- [ ] Version bumped consistently (`Cargo.toml`, lockfile).
- [ ] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass locally.
- [ ] `rune check` passes (if Rune CLI installed).
- [ ] PDFium is staged for both platforms by CI (or present locally).
- [ ] Linux GStreamer/Vulkan runtime dependencies documented/tested.
- [ ] App icon (`assets/logo/colearn-logo.png`) and default banner (`assets/banners/course-default.png`) decode and look correct.
- [ ] `README.md`, wiki pages, and `AGENTS.md` are up to date; no stale references to removed files.
- [ ] `UPDATE_SIGNING_KEY` repository secret is configured and matches the embedded `UPDATE_PUBLIC_KEY`; `latest.json` is signed and attached.
- [ ] Tag pushed; workflow green (build + publish jobs); release artifacts verified (installers, renamed receipts, `latest.json`); updater smoke-tested with a prior version.

## Third-party licenses

- Inter and Vazirmatn fonts are bundled under `assets/fonts/` (see upstream licenses when redistributing).
- PDFium third-party license notices are under `assets/pdfium/licenses/` (and platform binary directory license files).
- Rune and other Cargo dependencies are subject to their respective licenses; see `Cargo.toml`/crate metadata.
- The project itself is MIT licensed.
