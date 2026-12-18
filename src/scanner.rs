//! Course folder scanner and resource detection (§3, §4).

use crate::format::natural_cmp;
use crate::models::AppResult;
use crate::resources::{is_valid_language_tag, is_video_extension, resource_kind_for_extension};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

const SYSTEM_DIRS: &[&str] = &[
    "$RECYCLE.BIN",
    "System Volume Information",
    "__MACOSX",
    "@eaDir",
    ".git",
    "node_modules",
];
const COVER_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];

#[derive(Debug, Clone)]
pub struct ScannedResource {
    pub kind: String,
    pub file_path: String,
    pub display_name: String,
    pub language: Option<String>,
    pub is_primary: bool,
    pub convertible: bool,
}

#[derive(Debug, Clone)]
pub struct ScannedVideo {
    pub title: String,
    pub file_path: String,
    pub file_name: String,
    pub extension: Option<String>,
    pub sort_index: i64,
    pub resources: Vec<ScannedResource>,
}

#[derive(Debug, Clone)]
pub struct ScannedChapter {
    pub title: String,
    pub folder_path: Option<String>,
    pub sort_index: i64,
    pub videos: Vec<ScannedVideo>,
}

#[derive(Debug, Clone)]
pub struct ScannedCourse {
    pub root_path: String,
    pub title: String,
    pub description: Option<String>,
    pub cover_path: Option<String>,
    pub chapters: Vec<ScannedChapter>,
    pub warnings: Vec<String>,
    pub has_dataset: bool,
}

impl ScannedCourse {
    pub fn video_count(&self) -> usize {
        self.chapters.iter().map(|c| c.videos.len()).sum()
    }

    pub fn resource_count(&self) -> usize {
        self.chapters
            .iter()
            .flat_map(|c| &c.videos)
            .map(|v| v.resources.len())
            .sum()
    }
}

#[derive(Debug, Default, Deserialize)]
struct CourseJson {
    #[serde(default)]
    version: u32,
    title: Option<String>,
    description: Option<String>,
    cover: Option<String>,
    #[serde(default)]
    chapters: Vec<ChapterJson>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct ChapterJson {
    title: Option<String>,
    #[serde(default)]
    path: String,
    order: Option<i64>,
    #[serde(default)]
    videos: Vec<VideoJson>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct VideoJson {
    title: Option<String>,
    #[serde(default)]
    file: String,
    order: Option<i64>,
}

fn is_hidden_or_system(name: &str) -> bool {
    name.starts_with('.') || SYSTEM_DIRS.iter().any(|s| s.eq_ignore_ascii_case(name))
}

fn normalize_key(value: &str) -> String {
    value.nfkc().flat_map(|c| c.to_lowercase()).collect()
}

fn extension_of(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn file_stem_of(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_name_of(path))
}

fn is_safe_direct_name(name: &str) -> bool {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains('\0') {
        return false;
    }
    let mut comps = Path::new(name).components();
    matches!(
        (comps.next(), comps.next()),
        (Some(Component::Normal(_)), None)
    )
}

fn resolve_dataset_path(root: &Path, relative: &str) -> Option<PathBuf> {
    if relative.is_empty()
        || relative.starts_with('/')
        || relative.contains('\\')
        || relative.contains('\0')
    {
        return None;
    }
    let mut joined = root.to_path_buf();
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(part) => joined.push(part),
            _ => return None,
        }
    }
    let real = fs::canonicalize(&joined).ok()?;
    if real.starts_with(root) && real.is_file() {
        Some(real)
    } else {
        None
    }
}

type VideoSpec = (
    String,
    PathBuf,
    Option<String>,
    Option<String>,
    i64,
    usize,
    bool,
);
type ResourceCandidate = (
    bool,
    u8,
    String,
    String,
    Option<String>,
    String,
    String,
    bool,
);

pub fn scan_folder(root: &Path) -> AppResult<ScannedCourse> {
    let root = fs::canonicalize(root).map_err(|_| {
        crate::models::AppError::new("root_missing", "The course folder could not be found.")
    })?;
    if !root.is_dir() {
        return Err(crate::models::AppError::new(
            "not_folder",
            "Choose a folder to add a course.",
        ));
    }

    let mut warnings = Vec::new();

    // Read optional course.json dataset.
    let mut dataset: Option<CourseJson> = None;
    let dataset_path = root.join("course.json");
    if dataset_path.is_file() {
        match fs::read_to_string(&dataset_path) {
            Ok(text) => match serde_json::from_str::<CourseJson>(&text) {
                Ok(parsed) if parsed.version == 1 => dataset = Some(parsed),
                Ok(_) => warnings.push(
                    "course.json has an unsupported version; using the automatic scan.".to_string(),
                ),
                Err(_) => warnings
                    .push("course.json is not valid JSON; using the automatic scan.".to_string()),
            },
            Err(_) => warnings
                .push("course.json could not be read; using the automatic scan.".to_string()),
        }
    }
    let has_dataset = dataset.is_some();

    let title = dataset
        .as_ref()
        .and_then(|d| d.title.clone())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| file_name_of(&root));
    let mut description = dataset.as_ref().and_then(|d| d.description.clone());
    if description.as_deref().is_some_and(|d| d.trim().is_empty()) {
        description = None;
    }

    // Cover: dataset declaration first, then an automatic cover image in the root.
    let mut cover_path = None;
    if let Some(cover) = dataset.as_ref().and_then(|d| d.cover.as_deref()) {
        match resolve_dataset_path(&root, cover) {
            Some(path) => cover_path = Some(path.to_string_lossy().into_owned()),
            None => warnings.push(format!(
                "Cover image not found or outside the course folder: {cover}"
            )),
        }
    }
    if cover_path.is_none()
        && let Ok(entries) = fs::read_dir(&root)
    {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let stem = Path::new(&name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let ext = extension_of(Path::new(&name)).unwrap_or_default();
            if stem.eq_ignore_ascii_case("cover")
                && COVER_EXTENSIONS.contains(&ext.as_str())
                && let Some(real) = resolve_dataset_path(&root, &name)
            {
                cover_path = Some(real.to_string_lossy().into_owned());
                break;
            }
        }
    }

    // Collect root-level entries without following symlinks.
    let mut dir_entries: Vec<(String, PathBuf)> = Vec::new();
    let mut root_files: Vec<(String, PathBuf)> = Vec::new();
    let entries = fs::read_dir(&root).map_err(|_| {
        crate::models::AppError::new("scan_failed", "The course folder could not be read.")
    })?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_hidden_or_system(&name) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            warnings.push(format!("Skipped unreadable entry: {name}"));
            continue;
        };
        if meta.file_type().is_symlink() {
            warnings.push(format!("Skipped symlink: {name}"));
            continue;
        }
        if meta.is_dir() {
            dir_entries.push((name, path));
        } else if meta.is_file() {
            root_files.push((name, path));
        }
    }
    dir_entries.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    root_files.sort_by(|a, b| natural_cmp(&a.0, &b.0));

    // Build disk chapter map keyed by case-folded folder name.
    let mut disk_chapters: HashMap<String, (String, PathBuf)> = HashMap::new();
    for (name, path) in &dir_entries {
        disk_chapters.insert(normalize_key(name), (name.clone(), path.clone()));
    }

    // Merge declared and discovered chapters.
    let mut chapter_specs: Vec<(Option<ChapterJson>, String, PathBuf)> = Vec::new();
    let mut used_chapters: HashSet<String> = HashSet::new();

    if let Some(ds) = dataset.as_ref() {
        let mut declared: Vec<(usize, i64, ChapterJson)> = ds
            .chapters
            .iter()
            .cloned()
            .enumerate()
            .map(|(idx, ch)| (idx, ch.order.unwrap_or(i64::MAX - 1), ch))
            .collect();
        declared.sort_by_key(|(idx, order, _)| (*order, *idx));
        for (_, _, ch) in declared {
            if ch.path.is_empty() {
                warnings.push("Ignored course.json chapter with an empty path.".to_string());
                continue;
            }
            if !is_safe_direct_name(&ch.path) {
                warnings.push(format!(
                    "Ignored course.json chapter with an invalid path: {}",
                    ch.path
                ));
                continue;
            }
            let key = normalize_key(&ch.path);
            if used_chapters.contains(&key) {
                warnings.push(format!(
                    "Ignored duplicate course.json chapter: {}",
                    ch.path
                ));
                continue;
            }
            let Some((disk_name, disk_path)) = disk_chapters.get(&key) else {
                warnings.push(format!(
                    "Declared chapter folder does not exist: {}",
                    ch.path
                ));
                continue;
            };
            used_chapters.insert(key);
            chapter_specs.push((Some(ch), disk_name.clone(), disk_path.clone()));
        }
    }
    for (name, path) in &dir_entries {
        let key = normalize_key(name);
        if used_chapters.contains(&key) {
            continue;
        }
        used_chapters.insert(key);
        chapter_specs.push((None, name.clone(), path.clone()));
    }

    let mut chapters: Vec<ScannedChapter> = Vec::new();
    let mut virtual_videos: Vec<(String, PathBuf)> = Vec::new();

    for (name, path) in &root_files {
        let ext = extension_of(path).unwrap_or_default();
        if is_video_extension(&ext) {
            virtual_videos.push((name.clone(), path.clone()));
        }
    }

    for (spec, disk_name, chapter_path) in chapter_specs {
        let (videos, nested) = scan_chapter_videos(
            &chapter_path,
            &disk_name.to_string(),
            spec.as_ref(),
            &mut warnings,
        );
        let title = spec
            .as_ref()
            .and_then(|s| s.title.clone())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| disk_name.clone());
        if videos.is_empty() && spec.is_none() {
            continue;
        }
        let _ = nested;
        let sort_index = chapters.len() as i64;
        chapters.push(ScannedChapter {
            title,
            folder_path: Some(disk_name),
            sort_index,
            videos,
        });
    }

    // Virtual "Uncategorized" chapter for root-level videos, always last.
    if !virtual_videos.is_empty() {
        let mut videos = build_videos(&root, &root_files, virtual_videos, None, &mut warnings);
        for (i, video) in videos.iter_mut().enumerate() {
            video.sort_index = i as i64;
        }
        let sort_index = chapters.len() as i64;
        chapters.push(ScannedChapter {
            title: "Uncategorized".to_string(),
            folder_path: None,
            sort_index,
            videos,
        });
    }

    Ok(ScannedCourse {
        root_path: root.to_string_lossy().into_owned(),
        title,
        description,
        cover_path,
        chapters,
        warnings,
        has_dataset,
    })
}

fn scan_chapter_videos(
    chapter_path: &Path,
    disk_name: &str,
    spec: Option<&ChapterJson>,
    warnings: &mut Vec<String>,
) -> (Vec<ScannedVideo>, usize) {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    let mut video_files: Vec<(String, PathBuf)> = Vec::new();
    let mut nested_found = 0usize;
    let Ok(entries) = fs::read_dir(chapter_path) else {
        warnings.push(format!("Chapter folder could not be read: {disk_name}"));
        return (Vec::new(), 0);
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_hidden_or_system(&name) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            warnings.push(format!("Skipped symlink: {disk_name}/{name}"));
            continue;
        }
        if meta.is_dir() {
            let nested = find_nested_videos(&path, &format!("{disk_name}/{name}"), warnings);
            nested_found += nested;
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        let ext = extension_of(&path).unwrap_or_default();
        let canonical = fs::canonicalize(&path).unwrap_or(path.clone());
        files.push((name.clone(), canonical.clone()));
        if is_video_extension(&ext) {
            video_files.push((name, canonical));
        }
    }
    if nested_found > 0 && spec.is_none() {
        // Warnings were already emitted by find_nested_videos.
    }
    files.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    let videos = build_videos(chapter_path, &files, video_files, spec, warnings);
    (videos, nested_found)
}

fn find_nested_videos(dir: &Path, relative: &str, warnings: &mut Vec<String>) -> usize {
    let mut count = 0usize;
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_hidden_or_system(&name) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            warnings.push(format!("Skipped symlink: {relative}/{name}"));
            continue;
        }
        if meta.is_dir() {
            count += find_nested_videos(&path, &format!("{relative}/{name}"), warnings);
        } else if meta.is_file() {
            let ext = extension_of(&path).unwrap_or_default();
            if is_video_extension(&ext) {
                count += 1;
                if count <= 5 {
                    warnings.push(format!(
                        "Videos in nested folders are ignored: {relative}/{name}"
                    ));
                }
            }
        }
    }
    count
}

fn build_videos(
    _folder: &Path,
    all_files: &[(String, PathBuf)],
    video_files: Vec<(String, PathBuf)>,
    spec: Option<&ChapterJson>,
    warnings: &mut Vec<String>,
) -> Vec<ScannedVideo> {
    let mut video_specs: Vec<VideoSpec> = Vec::new();
    // (file_name, path, declared_title, declared_file_lower, order, declaration_idx, declared)
    let mut declared_order: Vec<(usize, i64, VideoJson)> = spec
        .map(|s| {
            s.videos
                .iter()
                .cloned()
                .enumerate()
                .map(|(idx, v)| (idx, v.order.unwrap_or(i64::MAX - 1), v))
                .collect()
        })
        .unwrap_or_default();
    declared_order.sort_by_key(|(idx, order, _)| (*order, *idx));

    let mut used_video_names: HashSet<String> = HashSet::new();
    let disk_by_lower: HashMap<String, (String, PathBuf)> = video_files
        .iter()
        .map(|(name, path)| (normalize_key(name), (name.clone(), path.clone())))
        .collect();

    for (idx, _, v) in &declared_order {
        if v.file.is_empty() || !is_safe_direct_name(&v.file) {
            warnings.push(format!(
                "Ignored course.json video with an invalid file name: {}",
                v.file
            ));
            continue;
        }
        let key = normalize_key(&v.file);
        if used_video_names.contains(&key) {
            warnings.push(format!("Ignored duplicate course.json video: {}", v.file));
            continue;
        }
        let Some((disk_name, disk_path)) = disk_by_lower.get(&key) else {
            warnings.push(format!("Declared video file does not exist: {}", v.file));
            continue;
        };
        used_video_names.insert(key);
        let title = v
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| file_stem_of(Path::new(disk_name)));
        video_specs.push((
            disk_name.clone(),
            disk_path.clone(),
            Some(title),
            None,
            *idx as i64,
            *idx,
            true,
        ));
    }

    for (name, path) in &video_files {
        let key = normalize_key(name);
        if used_video_names.contains(&key) {
            continue;
        }
        used_video_names.insert(key);
        video_specs.push((
            name.clone(),
            path.clone(),
            None,
            None,
            i64::MAX - 1,
            video_specs.len(),
            false,
        ));
    }

    // Declared videos first in declaration order; then undeclared in Natural Sort order.
    video_specs.sort_by(|a, b| {
        use std::cmp::Ordering;
        let group = (!a.6).cmp(&(!b.6));
        let within = match (a.6, b.6) {
            (true, true) => a.4.cmp(&b.4).then_with(|| a.5.cmp(&b.5)),
            (false, false) => natural_cmp(&a.0, &b.0),
            _ => Ordering::Equal,
        };
        group
            .then_with(|| within)
            .then_with(|| natural_cmp(&a.0, &b.0))
    });

    let mut videos = Vec::new();
    let exts: HashSet<&str> = crate::resources::VIDEO_EXTENSIONS.iter().copied().collect();
    for (idx, (name, path, declared_title, _, _, _, _)) in video_specs.into_iter().enumerate() {
        let ext = extension_of(&path);
        let title = declared_title.unwrap_or_else(|| file_stem_of(&path));
        let stem_key = normalize_key(&file_stem_of(&path));
        let mut candidates: Vec<ResourceCandidate> = Vec::new();
        // (is_base, ext_priority, file_path, display_name, language, kind, file_name, convertible)
        for (res_name, res_path) in all_files {
            if res_path == &path {
                continue;
            }
            let res_ext = extension_of(res_path).unwrap_or_default();
            if exts.contains(res_ext.as_str()) {
                continue;
            }
            let res_stem = normalize_key(&file_stem_of(res_path));
            let language = if res_stem == stem_key {
                None
            } else if let Some(rest) = res_stem.strip_prefix(&format!("{stem_key}.")) {
                if is_valid_language_tag(rest) {
                    Some(rest.to_ascii_lowercase())
                } else {
                    continue;
                }
            } else {
                continue;
            };
            let is_base = language.is_none();
            let kind = resource_kind_for_extension(&res_ext).to_string();
            let priority = match res_ext.as_str() {
                "vtt" => 0u8,
                "srt" => 1u8,
                "ass" => 2u8,
                _ => 3u8,
            };
            let convertible = kind == "subtitle";
            candidates.push((
                is_base,
                priority,
                res_path.to_string_lossy().into_owned(),
                res_name.clone(),
                language,
                kind,
                res_name.clone(),
                convertible,
            ));
        }
        candidates.sort_by(|a, b| {
            (!a.0)
                .cmp(&(!b.0))
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.4.cmp(&b.4))
                .then_with(|| natural_cmp(&a.3, &b.3))
        });
        let mut resources = Vec::new();
        for (i, (_, _, file_path, display_name, language, kind, _file_name, convertible)) in
            candidates.into_iter().enumerate()
        {
            let is_primary = i == 0 && kind == "subtitle";
            resources.push(ScannedResource {
                kind,
                file_path,
                display_name,
                language,
                is_primary,
                convertible,
            });
        }
        videos.push(ScannedVideo {
            title,
            file_path: path.to_string_lossy().into_owned(),
            file_name: name.clone(),
            extension: ext,
            sort_index: idx as i64,
            resources,
        });
    }
    videos
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"x").unwrap();
    }

    #[test]
    fn scans_chapters_videos_resources_and_uncategorized() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Course");
        touch(&root.join("Chapter 2/02 - B.mp4"));
        touch(&root.join("Chapter 2/02 - B.srt"));
        touch(&root.join("Chapter 2/02 - B.fa.srt"));
        touch(&root.join("Chapter 2/02 - B.en.vtt"));
        touch(&root.join("Chapter 2/02 - B.pdf"));
        touch(&root.join("Chapter 10/01.mp4"));
        touch(&root.join("Chapter 2/01.mp4"));
        touch(&root.join("root-video.mp4"));
        touch(&root.join("root-video.md"));
        touch(&root.join(".hidden.mp4"));
        fs::create_dir_all(root.join("Empty")).unwrap();
        touch(&root.join("Course/00 Nested/sub/deep.mp4"));

        let scanned = scan_folder(&root).unwrap();
        assert_eq!(scanned.chapters.len(), 3);
        assert_eq!(
            scanned.chapters[0].folder_path.as_deref(),
            Some("Chapter 2")
        );
        assert_eq!(
            scanned.chapters[1].folder_path.as_deref(),
            Some("Chapter 10")
        );
        assert_eq!(scanned.chapters[2].folder_path, None);
        assert_eq!(scanned.chapters[2].title, "Uncategorized");
        let ch2 = &scanned.chapters[0];
        assert_eq!(ch2.videos.len(), 2);
        assert_eq!(ch2.videos[0].title, "01");
        let vid = &ch2.videos[1];
        assert_eq!(vid.title, "02 - B");
        assert_eq!(vid.resources.len(), 4);
        let subs: Vec<_> = vid
            .resources
            .iter()
            .filter(|r| r.kind == "subtitle")
            .collect();
        assert_eq!(subs.len(), 3);
        let primaries: Vec<_> = subs.iter().filter(|r| r.is_primary).collect();
        assert_eq!(primaries.len(), 1);
        // Base .srt beats language-tagged .vtt.
        assert_eq!(primaries[0].language, None);
        assert!(primaries[0].display_name == "02 - B.srt");
        assert!(
            vid.resources
                .iter()
                .any(|r| r.kind == "pdf" && !r.is_primary)
        );
        let virt = &scanned.chapters[2];
        assert_eq!(virt.videos.len(), 1);
        assert!(
            virt.videos[0]
                .resources
                .iter()
                .any(|r| r.kind == "markdown")
        );
    }

    #[test]
    fn primary_precedence_and_extension_order() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("C");
        touch(&root.join("ch/v.mp4"));
        touch(&root.join("ch/v.ass"));
        touch(&root.join("ch/v.srt"));
        touch(&root.join("ch/v.vtt"));
        let scanned = scan_folder(&root).unwrap();
        let res = &scanned.chapters[0].videos[0].resources;
        assert_eq!(res.len(), 3);
        assert_eq!(res[0].display_name, "v.vtt");
        assert!(res[0].is_primary);
        assert_eq!(resource_kind_for_extension("vtt"), "subtitle");
    }

    #[test]
    fn dataset_orders_and_validates_entries() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Course");
        touch(&root.join("B/2.mp4"));
        touch(&root.join("A/1.mp4"));
        touch(&root.join("A/2.mp4"));
        let dataset = r#"{
          "version": 1,
          "title": "My Course",
          "description": "Desc",
          "cover": "cover.png",
          "chapters": [
            {"title": "First A", "path": "A", "order": 1, "videos": [
              {"title": "Second", "file": "2.mp4", "order": 1},
              {"title": "Missing", "file": "nope.mp4"}
            ]},
            {"title": "Bad", "path": "../escape"},
            {"title": "Missing", "path": "Z"}
          ]
        }"#;
        fs::write(root.join("course.json"), dataset).unwrap();
        touch(&root.join("cover.png"));
        let scanned = scan_folder(&root).unwrap();
        assert_eq!(scanned.title, "My Course");
        assert_eq!(scanned.description.as_deref(), Some("Desc"));
        assert!(scanned.cover_path.is_some());
        assert_eq!(scanned.chapters.len(), 2);
        assert_eq!(scanned.chapters[0].title, "First A");
        assert_eq!(scanned.chapters[0].videos.len(), 2);
        assert_eq!(scanned.chapters[0].videos[0].title, "Second");
        assert_eq!(scanned.chapters[0].videos[1].title, "1");
        assert_eq!(scanned.chapters[1].title, "B");
        assert!(scanned.warnings.iter().any(|w| w.contains("../escape")));
        assert!(scanned.warnings.iter().any(|w| w.contains("Z")));
    }

    #[test]
    fn invalid_dataset_falls_back_to_auto_scan() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("C");
        touch(&root.join("ch/v.mp4"));
        fs::write(root.join("course.json"), "{not json").unwrap();
        let scanned = scan_folder(&root).unwrap();
        assert_eq!(scanned.title, "C");
        assert_eq!(scanned.chapters.len(), 1);
        assert!(
            scanned
                .warnings
                .iter()
                .any(|w| w.contains("not valid JSON"))
        );
    }

    #[test]
    fn undeclared_videos_sort_naturally() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("C");
        for name in [
            "10 - ten.mp4",
            "2 - two.mp4",
            "1 - one.mp4",
            "003 - three.mp4",
        ] {
            touch(&root.join("Ch").join(name));
        }
        let scanned = scan_folder(&root).unwrap();
        let titles: Vec<String> = scanned.chapters[0]
            .videos
            .iter()
            .map(|v| v.title.clone())
            .collect();
        assert_eq!(
            titles,
            vec!["1 - one", "2 - two", "003 - three", "10 - ten"]
        );
    }

    #[test]
    fn nested_videos_warn_and_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("C");
        touch(&root.join("ch/v.mp4"));
        touch(&root.join("ch/nested/x.mp4"));
        let scanned = scan_folder(&root).unwrap();
        assert_eq!(scanned.video_count(), 1);
        assert!(scanned.warnings.iter().any(|w| w.contains("nested")));
    }
}
