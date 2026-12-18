# Co Learn

Offline desktop companion for watching video courses: automatic course-folder scanning, native
video playback, subtitles, timestamped notes and bookmarks, per-video resources, and study
statistics.

Built with Rust and [Rune](https://github.com/anomalyco/rune). See `PROJECT_SPEC.md` for the full
specification.

## Development

```sh
cargo test          # core services + Rune headless tests
cargo run           # launch the app
```

Fonts (Inter and Vazirmatn) are bundled under `assets/fonts/`. PDF previews use a bundled PDFium
library under `assets/pdfium/<platform>/` (see `.github/workflows/release.yml` for the pinned
source and checksum workflow).
