//! Domain models and error types shared by the service layer and Rune views.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppError {
    pub code: String,
    pub message: String,
}

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("internal", message)
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

impl From<rusqlite::Error> for AppError {
    fn from(value: rusqlite::Error) -> Self {
        AppError::new("database", format!("Database error: {value}"))
    }
}

impl From<std::io::Error> for AppError {
    fn from(value: std::io::Error) -> Self {
        AppError::new("io", format!("File system error: {value}"))
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Course {
    pub id: i64,
    pub title: String,
    pub root_path: String,
    pub description: Option<String>,
    pub cover_path: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub last_opened_at: Option<String>,
    pub metadata_json: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chapter {
    pub id: i64,
    pub course_id: i64,
    pub title: String,
    pub folder_path: Option<String>,
    pub sort_index: i64,
    pub duration_sec: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Video {
    pub id: i64,
    pub course_id: i64,
    pub chapter_id: Option<i64>,
    pub title: String,
    pub file_path: String,
    pub file_name: String,
    pub extension: Option<String>,
    pub sort_index: i64,
    pub duration_sec: Option<f64>,
    pub last_position_sec: f64,
    pub watched_sec: f64,
    pub completed: bool,
    pub completed_at: Option<String>,
    pub first_watched_at: Option<String>,
    pub last_watched_at: Option<String>,
    pub resource_kinds: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Resource {
    pub id: i64,
    pub course_id: i64,
    pub video_id: Option<i64>,
    pub kind: String,
    pub language: Option<String>,
    pub is_primary: bool,
    pub display_name: String,
    pub in_app_viewable: bool,
    pub convertible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: i64,
    pub course_id: i64,
    pub chapter_id: Option<i64>,
    pub video_id: i64,
    pub timestamp_sec: Option<f64>,
    pub title: Option<String>,
    pub content_html: String,
    pub content_text: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NotePatch {
    pub title: Option<Option<String>>,
    pub content_html: Option<String>,
    pub content_text: Option<String>,
    pub timestamp_sec: Option<Option<f64>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NoteFilter {
    pub course_id: Option<i64>,
    pub chapter_id: Option<i64>,
    pub video_id: Option<i64>,
    pub query: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: i64,
    pub video_id: i64,
    pub timestamp_sec: f64,
    pub label: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoProgress {
    pub video_id: i64,
    pub last_position_sec: f64,
    pub watched_sec: f64,
    pub completed: bool,
    pub completed_at: Option<String>,
    pub progress_pct: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoDurationResult {
    pub video_id: i64,
    pub duration_sec: f64,
    pub chapter_duration_sec: i64,
    pub course_duration_sec: Option<f64>,
    pub completed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoPreview {
    pub title: String,
    pub file_path: String,
    pub file_name: String,
    pub extension: Option<String>,
    pub sort_index: i64,
    pub resources: Vec<ResourcePreview>,
    pub nested_ignored: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourcePreview {
    pub kind: String,
    pub file_path: String,
    pub display_name: String,
    pub language: Option<String>,
    pub is_primary: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterPreview {
    pub title: String,
    pub folder_path: Option<String>,
    pub sort_index: i64,
    pub duration_sec: i64,
    pub videos: Vec<VideoPreview>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScanDiffCounts {
    pub added_videos: usize,
    pub removed_videos: usize,
    pub added_chapters: usize,
    pub removed_chapters: usize,
    pub added_resources: usize,
    pub removed_resources: usize,
    pub added: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourseScanPreview {
    pub root_path: String,
    pub title: String,
    pub description: Option<String>,
    pub cover_path: Option<String>,
    pub chapter_count: usize,
    pub video_count: usize,
    pub resource_count: usize,
    pub total_duration_sec: f64,
    pub unknown_duration_count: usize,
    pub chapters: Vec<ChapterPreview>,
    pub warnings: Vec<String>,
    pub already_registered: bool,
    pub course_id: Option<i64>,
    pub diff: Option<ScanDiffCounts>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterDetail {
    pub id: i64,
    pub title: String,
    pub folder_path: Option<String>,
    pub sort_index: i64,
    pub duration_sec: i64,
    pub videos: Vec<Video>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourseDetail {
    pub id: i64,
    pub title: String,
    pub root_path: String,
    pub description: Option<String>,
    pub cover_available: bool,
    pub created_at: String,
    pub updated_at: String,
    pub last_opened_at: Option<String>,
    pub total_watched_sec: f64,
    pub total_duration_sec: Option<f64>,
    pub unknown_duration_count: usize,
    pub video_count: usize,
    pub completed_count: usize,
    pub progress_pct: i64,
    pub time_progress_pct: Option<i64>,
    pub chapters: Vec<ChapterDetail>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastWatchedVideo {
    pub video_id: i64,
    pub title: String,
    pub position_sec: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourseSummary {
    pub id: i64,
    pub title: String,
    pub root_path: String,
    pub cover_available: bool,
    pub total_watched_sec: f64,
    pub total_duration_sec: Option<f64>,
    pub remaining_sec: Option<f64>,
    pub progress_pct: i64,
    pub time_progress_pct: Option<i64>,
    pub unknown_duration_count: usize,
    pub video_count: usize,
    pub completed_count: usize,
    pub last_opened_at: Option<String>,
    pub last_watched_video: Option<LastWatchedVideo>,
    pub last_watched_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CourseMetadataPatch {
    pub title: Option<String>,
    pub description: Option<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoDetail {
    pub video: Video,
    pub course_id: i64,
    pub course_title: String,
    pub chapter_id: Option<i64>,
    pub chapter_title: Option<String>,
    pub file_path: String,
    pub subtitles: Vec<Resource>,
    pub resources: Vec<Resource>,
    pub note_count: usize,
    pub bookmark_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubtitleCue {
    pub start_sec: f64,
    pub end_sec: f64,
    pub text: String,
    pub rtl: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubtitleTrack {
    pub resource_id: i64,
    pub language: Option<String>,
    pub label: String,
    pub cues: Vec<SubtitleCue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CachedSubtitle {
    pub resource_id: i64,
    pub cache_path: String,
    pub cached: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextDocument {
    pub resource_id: i64,
    pub kind: String,
    pub display_name: String,
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfDocumentHandle {
    pub resource_id: i64,
    pub display_name: String,
    pub page_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfPageImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatsGranularity {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsRange {
    pub granularity: StatsGranularity,
    pub anchor_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsPoint {
    pub date_key: String,
    pub seconds: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourseWatchStat {
    pub course_id: i64,
    pub title: String,
    pub seconds: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourseProgressStat {
    pub course_id: i64,
    pub title: String,
    pub progress_pct: i64,
    pub watched_sec: f64,
    pub total_sec: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsResponse {
    pub total_watch_sec: f64,
    pub this_week_sec: f64,
    pub this_month_sec: f64,
    pub current_streak_days: u32,
    pub comparison_pct: Option<f64>,
    pub series: Vec<StatsPoint>,
    pub by_course: Vec<CourseWatchStat>,
    pub course_progress: Vec<CourseProgressStat>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContinueWatchingItem {
    pub video_id: i64,
    pub title: String,
    pub course_id: i64,
    pub course_title: String,
    pub chapter_title: Option<String>,
    pub last_position_sec: f64,
    pub duration_sec: Option<f64>,
    pub progress_pct: i64,
    pub last_watched_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub maximized: bool,
    #[serde(default)]
    pub sidebar_minimized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 1280.0,
            height: 800.0,
            x: None,
            y: None,
            maximized: false,
            sidebar_minimized: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: String,
    pub shortcuts: serde_json::Value,
    pub locale: String,
    pub close_confirmation: bool,
    pub db_path: String,
    pub window_state: WindowState,
    pub app_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Md,
    Json,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportResult {
    pub destination_path: String,
    pub note_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextBudget {
    pub max_bytes: usize,
    pub truncated: bool,
}
