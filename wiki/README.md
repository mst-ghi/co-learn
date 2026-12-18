# Co Learn Wiki

Welcome to the Co Learn documentation. This wiki is the onboarding path for **users**, **contributors**, and **coding agents** working on the project.

Co Learn is an offline desktop companion for local video courses. Point it at a course folder, and it builds a library with native video playback, subtitle support, timestamped notes, bookmarks, per-video resources, and study statistics. It is built in Rust with [Rune](https://github.com/anomalyco/rune) and has no webview, no server, and no network dependency.

> New here? Start with [Getting Started](Getting-Started.md) for setup, then read [User Guide](User-Guide.md) to learn the app. Agents should also read [Agent Onboarding](Agent-Onboarding.md) and the root [`AGENTS.md`](../AGENTS.md).

## Documentation map

| Page | What it covers | Best for |
| --- | --- | --- |
| [Getting Started](Getting-Started.md) | Prerequisites, building, running, first launch, and data locations | Everyone |
| [User Guide](User-Guide.md) | Library, courses, player, subtitles, notes, resources, stats, settings, backup/restore | Users |
| [Course Datasets](Course-Datasets.md) | Folder layout, automatic scanning, natural sorting, `course.json`, covers, resource matching, reconciliation | Users, course authors, agents |
| [Architecture](Architecture.md) | Layers, module map, state flow, Rune lifecycle, player/progress pipeline, error handling | Contributors, agents |
| [Data and Storage](Data-and-Storage.md) | App directories, SQLite schema, migrations, progress/completion rules, sessions, stats, backup/restore, exports | Contributors, agents |
| [Security and Privacy](Security-and-Privacy.md) | Offline guarantees, read-only scanning, path containment, sanitization, PDF limits, backup safety | Contributors, security reviewers |
| [UI and Design](UI-and-Design.md) | Visual system, screen layouts, titlebar, player overlay/drawer, motion, icons, banners, accessibility, test keys | Designers, contributors, agents |
| [Development](Development.md) | Workflow, conventions, change recipes, debugging, headless tooling, pitfall list | Contributors, agents |
| [Testing](Testing.md) | Test suites, coverage map, adding tests, headless Rune tests, snapshots, CI checks | Contributors, agents |
| [Packaging and Release](Packaging-and-Release.md) | GitHub Actions release matrix, PDFium staging, Rune CLI, deb/AppImage/msix/win-setup, release checklist | Maintainers |
| [Agent Onboarding](Agent-Onboarding.md) | Fast context pack, where to change what, guardrails, definition of done | Coding agents |

## Project at a glance

- **Product:** Co Learn (`co-learn` package and data directory, CoLearn installer/binary)
- **Platforms:** Linux x86_64 and Windows 10/11
- **Language:** Rust (edition 2024); UI written in Rune view functions with `rune-kit` widgets
- **Storage:** Local SQLite database (`co-learn.db`) in the OS app-data directory
- **Media:** Native video playback via Rune media, subtitles converted in Rust, PDF preview via bundled PDFium
- **Privacy:** Offline by design; course folders are read-only and nothing is uploaded
- **License:** MIT

## Ground rules

1. **No network at runtime.** The app makes no HTTP requests and loads no remote assets.
2. **Never write inside a course folder.** Scanning, subtitle conversion, and note storage never modify course files.
3. **Validate at the service boundary.** Every file path is canonicalized and checked against its allowed root.
4. **Keep the Rune pin.** Rune is pinned to an exact git revision in `Cargo.toml` and `.rune-pin.json`.
5. **Document behavior changes.** If you change scanning, storage, commands, or UI behavior, update the relevant wiki page and `README.md`/`AGENTS.md` when appropriate.

## Repository layout

```text
.
├── assets/                 # bundled fonts, logo, default banner, PDFium binaries/licenses
├── src/
│   ├── main.rs             # Rune app entry, scenes, fonts, titlebar
│   ├── app.rs              # AppState, actions, lifecycle, polling, keyboard
│   ├── ui.rs               # all screens, widgets, modals, icons, theming
│   ├── service.rs          # validated application API + transactions
│   ├── scanner.rs          # course folder scanner + course.json dataset
│   ├── resources.rs        # resource matching, subtitle decoding/conversion, VTT
│   ├── db.rs               # SQLite connection, PRAGMAs, migrations, schema
│   ├── models.rs           # shared DTOs and AppError
│   ├── format.rs           # time/date formatting, natural sort, stats buckets
│   ├── security.rs         # path containment, URL validation, HTML sanitization
│   └── pdf.rs              # PDFium loader and page rendering
├── tests/                  # service, UI smoke, PDF integration tests
├── wiki/                   # this documentation
├── .github/workflows/      # release workflow
├── Cargo.toml / Cargo.lock
├── .rune-pin.json
├── AGENTS.md
└── README.md
```
