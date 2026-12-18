# Course Datasets and Folder Scanning

Co Learn reads ordinary course folders. A hand-written dataset is optional; when you want explicit titles, descriptions, ordering, or a cover, add a `course.json` file at the course root.

## Folder layout

```text
My Course/
├── course.json                 # optional dataset (version 1)
├── cover.png                   # optional auto-detected cover
├── 01 - Introduction/          # chapter folder (direct child of course root)
│   ├── 01 - Welcome.mp4        # video
│   ├── 01 - Welcome.srt        # resource matched by stem
│   ├── 01 - Welcome.fa.srt     # language-tagged subtitle
│   └── 01 - Welcome.pdf        # resource matched by stem
├── 02 - Advanced/
│   └── 10 - Deep Dive.webm
└── bonus.mp4                   # root-level video -> Uncategorized chapter (last)
```

### Scan rules

- The course root is a folder. It is canonicalized and stored as the course `root_path`.
- Only **direct subfolders** of the root are chapter candidates. Videos nested deeper than a chapter's direct files are ignored with a warning (the scan counts them and warns).
- **Video extensions:** `mp4`, `mkv`, `webm`, `avi`, `mov`, `m4v` (case-insensitive).
- **Root-level videos** are placed in a virtual chapter with `folder_path = NULL` titled `Uncategorized`, always sorted last.
- **Empty chapter folders** are skipped unless they are declared in `course.json`.
- **Hidden entries** (names starting with `.`) are ignored.
- **System directories ignored:** `$RECYCLE.BIN`, `System Volume Information`, `__MACOSX`, `@eaDir`, `.git`, `node_modules`.
- **Symlinks are never followed**, for files or folders; a warning is emitted.
- The scan is **read-only**. Nothing in a course folder is created, modified, deleted, or renamed.
- Chapters and videos are sorted with Natural Sort unless explicit ordering is provided by `course.json`.

### Natural Sort

The same comparator is used across scanning, library listing, and tests:

1. Unicode NFKC normalization.
2. Persian digits `۰–۹` (U+06F0–U+06F9) and Arabic-Indic digits `٠–٩` (U+0660–U+0669) are mapped to ASCII digits for comparison.
3. Unicode lowercase.
4. Alternating non-digit and digit runs are compared:
   - non-digit runs compare lexically by code point;
   - digit runs compare numerically as arbitrary-length integers ignoring leading zeros; equal numeric values break ties by shorter original digit run first;
   - remaining ties break by shorter string, then original bytes.
5. File extensions are compared case-insensitively for type checks.

Example order: `1 - Intro`, `2 - Basics`, `003 - Demo`, `10 - Final`, `۲ - فصل` (sorts numerically).

## Optional `course.json` dataset

If `course.json` exists at the course root, Co Learn tries to parse it. It must be valid JSON with `"version": 1`; if it is unreadable, invalid, or another version, the scanner ignores it, falls back to the automatic folder scan, and adds a warning to the scan preview.

### Schema

```json
{
  "version": 1,
  "title": "English Conversation Course",
  "description": "Optional description shown on the course",
  "cover": "cover.png",
  "chapters": [
    {
      "title": "Chapter 1 - Introductions",
      "path": "01 - Introduction",
      "order": 1,
      "videos": [
        {
          "title": "Greetings",
          "file": "01 - Welcome.mp4",
          "order": 1
        }
      ]
    }
  ]
}
```

### Field reference

| Field | Type | Required | Behavior |
| --- | --- | --- | --- |
| `version` | number | yes | Must be `1`. Anything else triggers automatic scan + warning. |
| `title` | string | no | Overrides root folder name when non-empty. |
| `description` | string | no | Stored as course description (blank becomes none). |
| `cover` | string | no | Relative path inside the course root. See Cover rules below. |
| `chapters` | array | no | Declared chapter metadata/order. Undeclared disk folders are still appended. |
| `chapters[].title` | string | no | Display title; falls back to disk folder name. |
| `chapters[].path` | string | yes for declared chapter | Direct subfolder name relative to the course root. Must exist. |
| `chapters[].order` | number | no | Sort priority; declared chapters sorted by `order` then declaration order (default large value). |
| `chapters[].videos` | array | no | Declared video metadata/order for that chapter. |
| `videos[].title` | string | no | Display title; falls back to file stem. |
| `videos[].file` | string | yes for declared video | Direct file name inside the chapter folder. Must exist. |
| `videos[].order` | number | no | Sort priority within chapter; declared videos sorted by `order` then declaration order. |

### Rules

- **Declared entries take priority**, but disk discovery always continues:
  - Undeclared chapter folders on disk are appended after declared chapters in Natural Sort order.
  - Undeclared video files in a chapter are appended after declared videos in Natural Sort order.
- **Missing declared entries are ignored with warnings** (missing chapter folder, missing file, duplicate chapter, invalid path, etc.).
- **Safe relative paths only:** `path` and `file` must be simple relative names. Paths that are empty, absolute, contain backslashes/NUL, or contain `..`/non-normal components are rejected with a warning. They must resolve inside the course root.
- **Chapter path matching** is case-insensitive; the actual on-disk folder casing is stored.
- **Metadata on update:** when a valid dataset is present, confirming a structure update refreshes the course title/description from the dataset. Covers found during scan are applied on insert and update.

### Minimal dataset with a cover

For many courses a small dataset is enough:

```json
{
  "version": 1,
  "title": "آموزش مکالمه مقدماتی زبان انگلیسی",
  "cover": "cover.png"
}
```

Chapters and videos are still discovered automatically. This is the format used by the real sample courses on the development machine: each course root contains `cover.png` with a wide banner and a `course.json` like the one above.

### Cover and banner rules

The scan determines a course cover in this order:

1. `course.json` → `cover` relative path, resolved and verified to stay inside the course root and be a file.
2. Automatic root-file detection: a file whose stem is `cover` (case-insensitive) with extension `jpg`, `jpeg`, `png`, or `webp`.
3. Otherwise, no cover: the UI displays the embedded default course banner.

If the dataset cover is invalid or missing, a warning is added and detection falls through to automatic cover detection. Cover bytes are decoded into an RGBA image by the service when `load_cover_image` is called; the UI cache is refreshed after scans/updates. The UI prefers the loaded course cover over the built-in banner.

Recommended banner dimensions are 1600×600 (8:3); library cards render the image with `SurfaceFit::Fill` at the top of the card (136 px tall), cropping if needed. Keep the focal content away from the extreme left/right edges.

## Resource matching

Resources are files in the **same folder** as a video, other than the video itself, whose names match the video stem. They are never matched from other folders.

### Kinds

| Extension | Kind | In-app preview | Subtitle conversion |
| --- | --- | --- | --- |
| `.srt`, `.vtt`, `.ass` | `subtitle` | via subtitle overlay | yes (SRT/ASS → cached VTT) |
| `.pdf` | `pdf` | PDFium page viewer | n/a |
| `.md`, `.markdown` | `markdown` | rendered Markdown (raw HTML dropped) | n/a |
| `.txt` | `txt` | plain text (5 MiB limit) | n/a |
| `.ppt`, `.pptx` | `pptx` | open with system | n/a |
| anything else | `other` | open with system | n/a |

### Name matching

1. **Exact stem match:** NFKC + lowercase stem equals the video stem → resource with no language tag.
2. **Language-tagged match:** `<video-stem>.<lang>.<ext>` where `<lang>` matches `^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$` (e.g. `en`, `fa`, `pt-BR`). Stored lowercase.
3. Files with any other suffix are not attached.
4. If multiple videos share a stem in the same folder, matching files can attach to all of them.

### Subtitle ordering and primary track

Candidate subtitles are sorted:

1. exact base match (no language) first;
2. extension priority: `.vtt` → `.srt` → `.ass`;
3. language tag;
4. Natural Sort of display name.

The first subtitle candidate is marked `is_primary = 1`; all other subtitles are secondary. Exactly one primary subtitle exists per video after a scan. The UI subtitle picker shows:

- **Off**
- primary track first (marked primary)
- remaining tracks grouped/labeled by language

### Choosing subtitles in the player

The primary subtitle is active by default when a video opens. Select **Off** to hide subtitles or choose another attached track. Cues are parsed in memory from VTT and timed to the native player clock; the overlay draws the active cue text with RTL-aware alignment.

### Subtitle conversion and caching

- Native playback does not use browser text tracks. Co Learn parses subtitles itself.
- **VTT** is validated/read directly.
- **SRT** and **ASS/SSA** are converted to VTT in pure Rust:
  - decoding: BOM (UTF-8, UTF-16LE/BE) → strict UTF-8 → encoding detection (`chardetng` + `encoding_rs`) preferring Windows-1256 for Persian/Arabic consistency → Windows-1252 fallback;
  - SRT: strips sequence numbers/BOM, converts comma decimal timestamps to VTT, skips malformed cues;
  - ASS/SSA: reads `[Events]` format/Dialogue lines, converts timestamps, strips override tags and `\N` line breaks; if no usable cues remain, conversion fails cleanly and the file stays available via system open.
- Converted VTT is cached at `<cache>/subtitles/<sha256(file_path|mtime_ms|size_bytes)>.vtt`. The hash includes size/mtime, so editing the source naturally invalidates the cache entry.
- The course folder is never written to.
- **Settings → Local data → Clear subtitle cache** deletes cached VTT files safely.

## Structure updates and reconciliation

When you confirm **Update Structure**:

1. The folder is rescanned from disk (the UI never submits an edited tree).
2. Existing chapters are matched by relative folder key (case-insensitive, `/` normalized); videos and resources by canonical absolute file path.
3. A preview shows exact counts of added/removed videos, chapters, and resources.
4. On confirm, one transaction:
   - inserts new chapters/videos/resources;
   - updates titles/orders from the dataset when present, otherwise from disk names/natural order;
   - recomputes chapter durations from known video durations;
   - updates course metadata/cover when a valid dataset/cover is present;
   - removes missing videos/resources/chapters and cascades their notes, bookmarks, and progress;
   - keeps IDs and all study data for matching files.

Removed course roots (e.g. drive unmounted) do not delete data until you explicitly confirm the update showing removals.

## Example datasets in the wild

The development machine has two real courses under `~/Learning/Maktabkhooneh/`:

- `آموزش مکالمه مقدماتی زبان انگلیسی` — 11 chapters, 204 videos, Persian/English content, `cover.png` + `course.json`.
- `بوت‌کمپ جامع مهندسی هوش مصنوعی 2026` — 8 chapters, 105 videos, `cover.png` + `course.json`.

They use minimal datasets (version, title, cover) so chapters/videos scan automatically while the cover and title come from the dataset. Their cover images are the only per-course banners; the repository ships only the generic default banner in `assets/banners/course-default.png`.

## Validation checklist for dataset edits

1. Save `course.json` as UTF-8 JSON.
2. Ensure `version` is the number `1`.
3. Ensure every `cover`, `path`, and `file` resolves inside the course root with no `..`.
4. In Co Learn, run **Update Structure** and review warnings in the preview.
5. Confirm no unexpected chapters disappeared; fix paths and rerun if warnings mention missing entries.
