# UI and Design

Co Learn uses a compact, editorial desktop layout built entirely with Rune view functions and `rune-kit` primitives. There is no CSS or HTML templating; styling lives in helper builders and the `Colors` palette in `src/ui.rs`.

## Visual language

- **Compact and calm:** 36 px custom titlebar, dense but readable cards, rounded corners (6–10 px), subtle borders, and restrained shadows.
- **Light and dark themes:** `Colors` derives surfaces, text, muted text, borders, hover/press states from Rune’s theme tokens. Accent color uses an OKLCH blue:
  - dark: `oklch(0.72, 0.12, 250)`
  - light: `oklch(0.55, 0.16, 250)`
- **Typography:** Inter for Latin UI text and Vazirmatn for Persian/Arabic content; both bundled under `assets/fonts/` and registered in `AppSpec`.
- **Direction:** the UI is English LTR. Course/video titles that may be Persian are rendered with LTR direction in list cards to keep their layout predictable; subtitles, notes, and content use bidi text detection/alignment.
- **Motion:** Rune springs/transitions are used for screen/card/modal/menu/toast entrances, staggered card reveals, selected-season transitions, and button press scaling. Motion respects the platform reduced-motion setting.
- **Toasts:** success 2.8 s, error 4.5 s, auto-dismissed by `poll` with a wake timer; also manually dismissible.
- **Iconography:** custom inline SVG `rune::Icon` statics for player/action symbols (play, pause, rewind, forward, notes, file, info, focus, fullscreen, volume, speed, close, etc.) and sidebar symbols (library, stats, settings, add, theme, chevrons). No icon font/CDN.

## Window chrome

- Titlebar height: 36 px, native caption controls disabled (`Titlebar::new(36.0).controls(false)`).
- Left: app logo (`app-logo`, 19 px) + title `Co Learn — <Screen>`.
- Center: draggable region; a compact auto-update indicator (`update-indicator`) sits immediately left of the window controls. It mirrors the updater state: a rotating arc spinner (`update-indicator-spinner`) while checking or installing, a circular progress ring (`update-indicator-progress`) while downloading, and an "Install & Restart" button when an update is ready. Clicking the ready/failed badge opens the existing update confirmation modal or navigates to Settings Updates. It is hidden when idle/up to date.
- Window controls on the right use keys `win-minimize`, `win-maximize` (or fullscreen), `win-close`.
- Custom controls respect platform chrome insets and caption colors.
- Window state (size/position/maximized, plus sidebar minimized/expanded) persists via settings.

## Left sidebar

A persistent left sidebar (`sidebar`) next to the content (`app-body`) holds all five main actions, so they are available on every screen except the full-bleed player. It is a rounded card inset 12 px from the top, left, and bottom window edges (`sidebar-wrap`), so it reads as a floating panel instead of a strip glued to the window. The sidebar has no app logo, app label, or group section labels:

- Top navigation: Library (`nav-library`), Stats (`nav-stats`), Settings (`nav-settings`); the active screen is highlighted with the accent color.
- Bottom actions, below a flexible spacer: Add Course (`add-course`) and the theme cycle button (`theme-cycle`, System → Dark → Light).
- Bottom toggle (`sidebar-toggle`): minimizes the sidebar to a 64 px icon-only rail or expands it to 208 px with text labels. The state is saved to window settings and survives restarts.

## Screens

### Library / dashboard (`library`)

The home screen is a dashboard; the five main actions live in the left sidebar rather than a header bar.

- **Welcome hero** (`dashboard-hero`): greeting, tagline, and an overall progress bar (average of course progress).
- **Overview** (`dashboard-overview`): four metric cards — Courses, Videos, Completed, Time watched — keyed `dash-metric-courses`, `dash-metric-videos`, `dash-metric-completed`, `dash-metric-watched`. Each card has an accent bar and a staggered entrance.
- There is no **Continue watching** section; resume from the course page or the last-watched line on a course card.
- **Your courses** grid: responsive columns (min card width 360 px, 8 px gap, 1–4 columns).
  - Card (`course-card-{id}`) with motion/stagger entrance.
  - Top banner (`course-banner-{id}`): 136 px tall, full card width, `SurfaceFit::Fill` crop, clipped to card radius. Uses the course cover if loaded, otherwise the embedded default banner.
  - Body: title (LTR direction, wraps), **Open** (`course-open-{id}`), menu trigger `⋯` (`course-menu-{id}`), meta line (videos, completed, watched), duration/remaining/last-watched line, progress bar and percentage.
  - Card menu (`library-course-menu`): Update Structure, Open Folder, Remove.
- Empty state (`library-empty`) explains folder scanning; use **Add Course** in the sidebar.

### Course (`course`)

- Header: a single card (`course-header-card`) holds the back button (`course-back`), course title, optional description, **Actions ▾** (`course-actions`) opening an anchored menu:
  - `menu-update-course`, `menu-open-folder`, `menu-export-md`, `menu-export-json`, `menu-remove-course`.
- Inside that header card, a full-width stats row (`course-stats`) with equal-width stat elements (`stat-watched`, `stat-progress`, `stat-videos`, `stat-course-time`) for watched time, progress, videos, and course time.
- Main content elements use a larger vertical gap (18 px) between sections on the library, course, stats, and settings screens.
- Two-column body (`course-body`): a fixed-width seasons column on the left (`course-seasons`, 244 px) beside the videos area (`course-videos`), which grows to fill the remaining width.
- **Seasons list** (`course-seasons`): vertical cards keyed `chapter-toggle-{id}`:
  - leading number badge parsed from chapter label (`chapter_label_parts`), clean title (badge prefix removed if redundant), progress bar/percentage, completed/total and duration.
  - Selected season shows accent border; clicking selects it and displays its videos in the right-hand area. A "No seasons found" fallback appears when the course has none.
- **Selected season panel** (`selected-season`): responsive video card grid (min 290 px across the available right-hand width); selecting no season shows an empty-state prompt:
  - card `video-row-{id}`: icon-only circular check-circle completion toggle `video-complete-{id}` (icon key `video-tick-{id}`; green check = completed, blue/accent = in progress, muted = not started; state-specific `.label`/`.help` tooltip text), open button `video-open-{id}`, duration;
  - bottom row: progress bar/percent and resource kind badges (`SUB`, `PDF`, `MD`, `TXT`, `PPT`, `FILE`) — no "Complete/Uncomplete" text button.

### Player (`player`)

Full-bleed layout:

- Root `player` (black) contains `video-wrap` / `video-surface` rendering the Rune `Player` with `SurfaceFit::Fit`.
- Overlay `player-overlay` (absolute, full size) stacks top and bottom bars with `justify_between`:
  - **Top bar** `player-top`: back (`player-back`), title chip (`player-title-chip`), icon buttons: Complete (`player-complete`), Notes (`player-notes`), Add Note (`add-note`), Resources (`player-resources`), Info (`player-info`), Focus Mode (`focus-mode`).
  - **Up next** card `up-next-card` (only after the video ends when a next video exists in the same season): next title, countdown text, progress bar, and **Play now** (`up-next-play`) which skips the 10-second timer.
  - **Subtitle overlay** `subtitle-overlay`: centered text, max width 72% of player width, 19 px, dark translucent background, RTL-aware alignment.
  - **Controls** `player-controls`: current time, seek slider (`seek`), duration; row with play/pause (`play-pause`), seek back (`seek-back`), seek forward (`seek-forward`), mute (`mute`), volume slider (`volume-slider`), speed pill (`speed`), fullscreen (`fullscreen`).
- **Toolbar auto-hide:** while playing, top and bottom controls hide after 3 seconds without pointer activity; `player-idle-subtitles` keeps subtitles at the bottom with chrome hidden. Pointer movement or hover calls `player_pointer_activity` / `player_hover_changed` and restores the chrome; pausing keeps controls visible.
- **Space key:** `App::on_key_capture` (`app::on_key_capture`) handles Space in the player before focused controls consume it, toggling playback unless a modal, shortcut capture, or note text field is active; the player root also has an `on_key_preview` fallback.
- **Focus mode:** hides overlay chrome and drawer; shows only subtitles near the bottom (`player-focus-subtitles`), plus the Up next card when the countdown is active.
- **Drawer:** right-side slide-in panel (`player-drawer-layer`, scrim `player-drawer-scrim`, panel `player-side`, scroll body `player-side-body`, width 380 px capped to available space), created when a tab is opened:
  - header tabs `drawer-tab-notes`, `drawer-tab-resources`, `drawer-tab-info` and close `player-drawer-close`;
  - **Notes tab:** notes list, **Add Note** (`add-note`), editor (`note-editor`) with title input and rich text area; toolbar buttons `note-bold`, `note-italic`, `note-underline`, `note-strike`, `note-code`, `note-bullet`, `note-numbered`, `note-quote`; save `save-note`, cancel `cancel-note`; note cards `note-{id}` with seek chip `note-seek-{id}`, edit `note-edit-{id}`, delete `note-delete-{id}`; bookmarks list with add (`add-bookmark`), seek `bookmark-seek-{id}`, delete `bookmark-delete-{id}`.
  - **Resources tab:** subtitle **Off** (`subtitle-off`) and track buttons `subtitle-{id}` with primary/language labels; file rows `resource-{id}` with preview `resource-preview-{id}` (for PDF/Markdown/TXT) and open-with-system `resource-open-{id}` / `resource-system-{id}`.
  - **Info tab:** read-only file path, course/chapter, duration, progress, completion.
- View transitions animate the overlay/drawer; auto-play state shows the corresponding play/pause icon.

### Stats (`stats`)

- Header with a heading (navigation lives in the left sidebar); granularity tabs `stats-daily`, `stats-weekly`, `stats-monthly`, `stats-yearly`.
- Empty state with refresh button `stats-refresh`.
- Summary cards: total watch time, this week, this month, streak, previous-period comparison.
- `rune-kit` charts:
  - line chart `stats-series` (height 145) of watch time over the selected range, formatted as durations;
  - horizontal bar chart `stats-by-course` (watch time by course);
  - horizontal bar chart `stats-progress` (course completion).

### Settings (`settings`)

Header with a heading; navigation and the theme cycle live in the left sidebar.

Sections:

1. **Appearance:** UI language note (English), theme buttons `theme-dark`, `theme-light`, `theme-system`.
2. **Database:** read-only DB path, `backup-db`, `restore-db`, helper text about online backup and restart.
3. **Keyboard shortcuts:** rows `shortcut-row-{action}` with combo and `shortcut-rebind-{action}`; capture state shows "Press a key combination…" plus `shortcut-cancel-{action}`; `reset-shortcuts` button; conflict hint.
4. **Local data:** `clear-cache` button opening confirmation modal; note that close confirmation is always enabled.
5. **Updates:** current version and live updater status (`update-status`); while downloading shows `update-progress` plus step and byte counts; actions include `update-check` (Check for Updates), `update-install` (Install Update… when `Ready`), and `update-download` (Open Download Page… when `DownloadRequired`). `Disabled` explains that this installation cannot update automatically and links to the releases page. Automatic checks/downloads are noted in the section; installation always requires confirmation. The titlebar update indicator (`update-indicator`) mirrors this same updater state for at-a-glance feedback: checking/installing shows a spinner, downloading shows a circular progress ring, and a ready/failed badge opens the corresponding confirmation modal (or Settings Updates) on click.
6. **About:** app version and offline-first note; signed update checks are the only network feature; bundled fonts Inter + Vazirmatn and PDFium.

## Modals

`modal_view` renders a scrim plus a centered, 14 px rounded sheet (`modal-sheet`, width 560, max height 560, 18 px padding, 14 px gaps) with a scrollable body (524 × 360 max) and a separated action footer (`modal-actions`). Actions are right-aligned with larger dialog buttons; destructive confirmations (**Remove**, **Clear Cache**) use the danger color instead of the accent. Keys:

- **Scan preview:** `scan-cancel`, `scan-confirm` (label Add Course or Apply Update); shows root path, counts (or added/removed diff for updates), warnings (up to 8), chapter/video tree.
- **Remove course:** `remove-cancel`, `remove-confirm`; states database removal only and files untouched.
- **Clear subtitle cache:** `cache-cancel`, `cache-confirm`.
- **Confirm close:** `close-cancel`, `close-confirm`; warns when a video is currently playing.
- **Restart prompt:** `restart-later`, `restart-now`.
- **Update Ready:** `update-later`, `update-install-confirm` (label **Restart & Install**). Pops up automatically once per downloaded version when an update reaches `Ready`; confirming saves progress/window state and hands off to restart. Escape or **Later** dismisses without installing.
- **Manual Update Required:** `update-download-later`, `update-download-confirm` (label **Open Download Page**). Pops up once per version when the install layout requires a manual download (`.deb`, read-only AppImage, or unsupported layout).
- **Resource preview:** Markdown (`rune-kit::Markdown`, raw HTML dropped), TXT plain text with truncation warning, or PDF modal viewer:
  - keys `pdf-prev`, `pdf-next`, `pdf-zoom-out`, `pdf-zoom-in`, `pdf-open-system`, `preview-close`;
  - image key `pdf-page`, page count ("Page N of M"), error display + system fallback.

## Layout and responsive rules

`responsive_grid(window_width, min_card_width, gap, items)` chooses columns from available window width and wraps items in rows. Used for:

| Area | Min card width |
| --- | --- |
| Dashboard overview metrics | 180 px |
| Dashboard course grid | 360 px |
| Selected-season videos | 290 px |

The left sidebar is 208 px when expanded or 64 px when minimized, plus a 12 px left inset; the content width passed to the dashboard and course screens is the window width minus that outer sidebar width. The course seasons column is a fixed 244 px, and the videos grid uses the remaining width (minimum 290 px per video card). The player ignores the sidebar and uses the full window width. Player drawer width is capped to a fraction of window width, and modal bodies scroll rather than overflow.

## Accessibility and keyboard

- Interactive elements set `.role("button")`, `.label(...)`, and `.focusable(true)` where applicable, and expose stable keys used by headless UI tests and snapshots.
- All primary actions have text labels or accessible labels (e.g. `Course actions`, icon button labels).
- Hover/press feedback and press-scale animations; modals can be dismissed with Escape; focus/capture states are explicit.
- Keyboard shortcuts only trigger when focus is not inside a text input/editor, avoiding interference with typing. Modals take precedence over global shortcuts.
- Custom SVG icons are paired with labels on buttons; the minimized sidebar shows icon-only navigation/action buttons with accessible labels and tooltips.

## Assets and how to update them

### Logo

- Source: `assets/logo/colearn-logo.svg` (1024×1024 viewBox).
- Rendered: `assets/logo/colearn-logo.png` (1024×1024 RGBA, transparent outside rounded square).
- Used in `main.rs` via `rune::set_app_icon(include_bytes!(...))` and in `app.rs` (`LOGO_PNG`) for the titlebar (`app-logo`).
- Packaged installers read the same PNG through `[package.metadata.rune.bundle]` (`name = "Co Learn"`, `icon = "assets/logo/colearn-logo.png"`, `category = "AudioVideo;Education;"`), so `.deb`/AppImage desktop entries, MSIX assets, and Windows bundle metadata all use the Co Learn logo instead of Rune's fallback transparent icon.
- Design: simple navy rounded square with a two-tone open book and a play-triangle cutout — intentionally minimal, no gradients/glow ornaments.

Render the PNG from SVG with Chrome headless (transparent background):

```sh
/usr/bin/google-chrome --headless=new --no-sandbox --disable-gpu \
  --hide-scrollbars --force-device-scale-factor=1 \
  --default-background-color=00000000 --window-size=1024,1024 \
  --screenshot="$PWD/assets/logo/colearn-logo.png" \
  "file://$PWD/assets/logo/colearn-logo.svg"
```

### Default banner

- Source `assets/banners/course-default.svg`, rendered `course-default.png` at 1600×600 (RGB).
- Embedded in `app.rs` as `BANNER_DEFAULT_PNG`; shown when a course has no cover. Course-specific banners live in course folders as `cover.png` and should not be added back to the repo.

### Fonts

- `assets/fonts/Inter.ttf` for Latin UI, `assets/fonts/Vazirmatn.ttf` for Persian/Arabic. Registered in `main.rs` `AppSpec::fonts` with family list `"Inter, Vazirmatn"`. Do not introduce remote fonts.

### Icons

Player/action/sidebar icons are SVG path constants in `src/ui.rs` compiled through Rune’s `Icon`. Add a new `pub static ICON_*` and a helper button if a new icon is needed; keep labels/accessibility keys.

## Test keys and headless inspection

Key elements use descriptive `.key("...")` values referenced by `tests/ui_smoke.rs` and scripts. When renaming a key, update tests and scripts. Common keys:

- Shell: `titlebar`, `app-logo`, `app-body`, `content`, `toast`, `modal-scrim`, `modal-sheet`, `update-indicator`, `update-indicator-spinner`, `update-indicator-progress`.
- Sidebar: `sidebar`, `nav-library`, `nav-stats`, `nav-settings`, `add-course`, `theme-cycle`, `sidebar-toggle`.
- Library/dashboard: `library`, `dashboard-hero`, `dashboard-overview`, `dash-metric-courses`, `dash-metric-videos`, `dash-metric-completed`, `dash-metric-watched`, `course-card-{id}`, `course-banner-{id}`, `course-open-{id}`, `course-menu-{id}`.
- Course: `course-actions`, `course-body`, `course-seasons`, `course-videos`, `selected-season`, `chapter-toggle-{id}`, `video-row-{id}`, `video-open-{id}`, `video-tick-{id}`, `video-complete-{id}`.
- Player/drawer: `player`, `player-top`, `player-controls`, `player-complete`, `play-pause`, `seek`, `seek-back`, `seek-forward`, `mute`, `volume-slider`, `speed`, `fullscreen`, `focus-mode`, `subtitle-overlay`, `player-idle-subtitles`, `up-next-card`, `up-next-play`, `player-side`, `drawer-tab-*`, `note-editor`, `save-note`.
- Modals: `scan-cancel`, `scan-confirm`, `remove-confirm`, `close-confirm`, `restart-now`, `update-later`, `update-install-confirm`, `update-download-later`, `update-download-confirm`, `pdf-prev`, `pdf-next`.
- Settings → Updates: `settings-updates`, `update-status`, `update-progress`, `update-check`, `update-install`, `update-download`.

Generate screenshots locally with Rune’s headless CLI flags:

```sh
./target/debug/co-learn --list-scenes
./target/debug/co-learn --snap library.png --scene library --settle --size 1280x800
./target/debug/co-learn --snap player.png --scene player --at 0.5 --settle --size 1280x800
./target/debug/co-learn --tree tree.json --scene library --settle
```

Use a temporary `HOME` or copied data directory when testing against real course data; see [Development](Development.md) and [Testing](Testing.md).
