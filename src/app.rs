//! Application state, actions, polling, and lifecycle hooks.

use crate::db::open_memory_database;
use crate::format::{now_utc, today_local_date_key};
use crate::models::*;
use crate::resources::active_cues;
use crate::service::{AppPaths, AppService};
use crate::updater::{UpdatePrompt, UpdaterRuntime, UpdaterState, poll_runtime};
use rune::{
    CloseResponse, Image, ImageCache, Key, KeyEvent, Player, PlayerState, TextEdit, Tx, WakeKey,
    Waker,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

pub const NEXT_VIDEO_COUNTDOWN_SECS: u64 = 10;

#[derive(Debug, Clone)]
pub struct NextVideo {
    pub id: i64,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct UpNext {
    pub video_id: i64,
    pub title: String,
    pub seconds_left: u32,
    pub deadline: Instant,
}

fn next_video_in_season(course: &CourseDetail, detail: &VideoDetail) -> Option<NextVideo> {
    let chapter_id = detail.chapter_id?;
    let chapter = course.chapters.iter().find(|c| c.id == chapter_id)?;
    let index = chapter
        .videos
        .iter()
        .position(|v| v.id == detail.video.id)?;
    chapter.videos.get(index + 1).map(|video| NextVideo {
        id: video.id,
        title: video.title.clone(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    Library,
    Course(i64),
    Player(i64),
    Stats,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerTab {
    Notes,
    Resources,
    Info,
}

#[derive(Debug, Clone)]
pub enum PreviewKind {
    Text {
        text: String,
        truncated: bool,
    },
    Markdown {
        text: String,
        truncated: bool,
    },
    Pdf {
        document: PdfDocumentHandle,
        page: usize,
        scale: f32,
        error: Option<String>,
        image: Option<Image>,
    },
}

#[derive(Debug, Clone)]
pub struct ResourcePreviewState {
    pub resource_id: i64,
    pub title: String,
    pub kind: PreviewKind,
}

#[derive(Debug, Clone)]
pub enum Modal {
    ScanPreview {
        preview: CourseScanPreview,
        root_path: PathBuf,
        is_update: bool,
        course_id: Option<i64>,
    },
    RemoveCourse {
        course_id: i64,
        title: String,
    },
    ClearSubtitleCache,
    ConfirmClose,
    RestartPrompt,
    ResourcePreview(ResourcePreviewState),
    UpdateReady {
        version: String,
    },
    UpdateDownload {
        version: String,
    },
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub is_error: bool,
}

fn load_embedded_image(cache: &ImageCache, bytes: &[u8]) -> Option<Image> {
    let decoded = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = decoded.dimensions();
    Some(cache.rgba(width, height, decoded.into_raw()))
}

const LOGO_PNG: &[u8] = include_bytes!("../assets/logo/colearn-logo.png");
const BANNER_DEFAULT_PNG: &[u8] = include_bytes!("../assets/banners/course-default.png");

pub struct AppState {
    pub service: Option<AppService>,
    pub paths: AppPaths,
    pub startup_error: Option<String>,
    pub settings: AppSettings,
    pub updater: UpdaterState,
    pub updater_runtime: Option<UpdaterRuntime>,
    pub screen: Screen,
    pub library: Vec<CourseSummary>,
    pub continue_watching: Vec<ContinueWatchingItem>,
    pub course: Option<CourseDetail>,
    pub selected_chapter: Option<i64>,
    pub stats_granularity: StatsGranularity,
    pub stats: Option<StatsResponse>,
    pub shortcut_capture: Option<String>,
    pub course_menu_open: bool,
    pub library_menu_open: Option<i64>,
    pub modal: Option<Modal>,
    pub toast: Option<Toast>,
    pub toast_deadline: Option<Instant>,

    pub video_detail: Option<VideoDetail>,
    pub player: Option<Player>,
    pub player_video_id: Option<i64>,
    pub next_video: Option<NextVideo>,
    pub up_next: Option<UpNext>,
    pub ended_for_video: Option<i64>,
    pub resources: Vec<Resource>,
    pub notes: Vec<Note>,
    pub bookmarks: Vec<Bookmark>,
    pub subtitle_track: Option<SubtitleTrack>,
    pub subtitle_text: String,
    pub player_tab: PlayerTab,
    pub player_drawer_open: bool,
    pub focus_mode: bool,
    pub player_chrome_visible: bool,
    pub player_chrome_deadline: Option<Instant>,
    pub display_time: f64,
    pub waker: Option<Waker>,
    pub image_cache: Option<ImageCache>,
    pub covers: HashMap<i64, Image>,
    pub logo: Option<Image>,
    pub banner_default: Option<Image>,

    pub note_edit: TextEdit,
    pub note_title: TextEdit,
    pub note_editing_id: Option<i64>,
    pub note_capture_time: Option<f64>,
    pub note_last_key: String,
    pub note_dirty_since: Option<Instant>,

    pub last_tick: Option<Instant>,
    pub last_time: f64,
    pub last_playing: bool,
    pub pending_delta: f64,
    pub last_save: Option<Instant>,
    pub last_duration_reported: Option<f64>,
    pub last_display_second: i64,
}

fn app_paths() -> AppPaths {
    if let Some(dirs) = rune::dirs::AppDirs::new("co-learn") {
        AppPaths::new(
            dirs.data().to_path_buf(),
            dirs.cache().to_path_buf(),
            dirs.logs().to_path_buf(),
        )
    } else {
        let base = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(".co-learn");
        AppPaths::new(base.join("data"), base.join("cache"), base.join("logs"))
    }
}

fn default_settings(paths: &AppPaths) -> AppSettings {
    AppSettings {
        theme: "system".to_string(),
        shortcuts: serde_json::json!({
            "play_pause": "Space",
            "seek_back": "ArrowLeft",
            "seek_forward": "ArrowRight",
            "volume_up": "ArrowUp",
            "volume_down": "ArrowDown",
            "mute": "M",
            "fullscreen": "F",
            "new_note": "N",
            "exit": "Escape",
            "save_note": "Ctrl+Enter"
        }),
        locale: "en".to_string(),
        close_confirmation: true,
        db_path: paths.db_path().to_string_lossy().into_owned(),
        window_state: WindowState::default(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

pub fn init() -> AppState {
    open_with_paths(app_paths())
}

/// Builds the main app state and attaches the signed background updater service.
pub fn init_with_handle(handle: rune::AppHandle<AppState>) -> AppState {
    let mut state = open_with_paths(app_paths());
    if rune::is_headless() {
        state.updater.view = rune_update::machine::View::Disabled;
        return state;
    }
    match UpdaterRuntime::start(&state.paths, handle) {
        Some(runtime) => {
            state.updater.view = rune_update::machine::View::Starting;
            state.updater_runtime = Some(runtime);
        }
        None => {
            state.updater.view = rune_update::machine::View::Disabled;
        }
    }
    state
}

pub fn open_with_paths(paths: AppPaths) -> AppState {
    let (service, startup_error) = match AppService::open(paths.clone()) {
        Ok(service) => (Some(service), None),
        Err(error) => {
            let fallback = open_memory_database()
                .ok()
                .and_then(|conn| AppService::from_connection(conn, paths.clone()).ok());
            (
                fallback,
                Some(format!(
                    "Could not open the local database ({}). Changes will not persist.",
                    error.message
                )),
            )
        }
    };
    let settings = service
        .as_ref()
        .and_then(|s| s.get_settings().ok())
        .unwrap_or_else(|| default_settings(&paths));
    let library = service
        .as_ref()
        .and_then(|s| s.list_courses().ok())
        .unwrap_or_default();
    let continue_watching = service
        .as_ref()
        .and_then(|s| s.get_continue_watching().ok())
        .unwrap_or_default();
    AppState {
        service,
        paths,
        startup_error,
        settings,
        updater: UpdaterState::new(),
        updater_runtime: None,
        screen: Screen::Library,
        library,
        continue_watching,
        course: None,
        selected_chapter: None,
        stats_granularity: StatsGranularity::Weekly,
        stats: None,
        shortcut_capture: None,
        course_menu_open: false,
        library_menu_open: None,
        modal: None,
        toast: None,
        toast_deadline: None,
        video_detail: None,
        player: None,
        player_video_id: None,
        next_video: None,
        up_next: None,
        ended_for_video: None,
        resources: Vec::new(),
        notes: Vec::new(),
        bookmarks: Vec::new(),
        subtitle_track: None,
        subtitle_text: String::new(),
        player_tab: PlayerTab::Notes,
        player_drawer_open: false,
        focus_mode: false,
        player_chrome_visible: true,
        player_chrome_deadline: None,
        display_time: 0.0,
        waker: None,
        image_cache: None,
        covers: HashMap::new(),
        logo: None,
        banner_default: None,
        note_edit: TextEdit::new(""),
        note_title: TextEdit::new(""),
        note_editing_id: None,
        note_capture_time: None,
        note_last_key: String::new(),
        note_dirty_since: None,
        last_tick: None,
        last_time: 0.0,
        last_playing: false,
        pending_delta: 0.0,
        last_save: None,
        last_duration_reported: None,
        last_display_second: -1,
    }
}

impl AppState {
    fn show_toast(&mut self, message: String, is_error: bool) {
        let duration = if is_error { 4500 } else { 2800 };
        self.toast = Some(Toast { message, is_error });
        self.toast_deadline = Some(Instant::now() + std::time::Duration::from_millis(duration));
    }

    pub fn toast_ok(&mut self, message: impl Into<String>) {
        self.show_toast(message.into(), false);
    }

    pub fn toast_error(&mut self, error: impl ToString) {
        self.show_toast(error.to_string(), true);
    }

    pub fn dismiss_toast(&mut self) {
        self.toast = None;
        self.toast_deadline = None;
    }

    pub fn poll_updater(&mut self, tx: &mut Tx) -> bool {
        poll_runtime(self, tx)
    }

    pub fn check_for_updates(&mut self) {
        if let Some(runtime) = self.updater_runtime.as_mut() {
            if runtime.request_check() {
                self.toast_ok("Checking for updates…");
            }
        } else {
            self.toast_error("Automatic updates are not available for this installation.");
        }
    }

    pub fn open_update_confirmation(&mut self) {
        let modal = match self.updater.view.clone() {
            rune_update::machine::View::Ready(version) => {
                if let Some(runtime) = self.updater_runtime.as_mut() {
                    runtime.mark_prompted(&UpdatePrompt::Ready(version.clone()));
                }
                Some(Modal::UpdateReady { version })
            }
            rune_update::machine::View::DownloadRequired(version) => {
                if let Some(runtime) = self.updater_runtime.as_mut() {
                    runtime.mark_prompted(&UpdatePrompt::Download(version.clone()));
                }
                Some(Modal::UpdateDownload { version })
            }
            _ => None,
        };
        match modal {
            Some(modal) => self.modal = Some(modal),
            None => self.check_for_updates(),
        }
    }

    pub fn confirm_install_update(&mut self) {
        self.modal = None;
        self.save_progress_now();
        self.save_window_state();
        match self.updater_runtime.as_mut() {
            Some(runtime) => {
                if !runtime.request_install() {
                    self.toast_error("An update action is already in progress.");
                }
            }
            None => {
                self.toast_error("Automatic updates are not available for this installation.");
            }
        }
    }

    fn save_window_state(&mut self) {
        let Some(service) = &self.service else { return };
        let state = &self.settings.window_state;
        let value = serde_json::json!({
            "width": state.width,
            "height": state.height,
            "x": state.x,
            "y": state.y,
            "maximized": state.maximized,
            "sidebar_minimized": state.sidebar_minimized
        });
        let _ = service.set_setting("window_state", &value.to_string());
    }

    pub fn toggle_sidebar(&mut self) {
        self.settings.window_state.sidebar_minimized =
            !self.settings.window_state.sidebar_minimized;
        self.save_window_state();
    }

    pub fn refresh_library(&mut self) {
        if let Some(service) = &self.service {
            match (service.list_courses(), service.get_continue_watching()) {
                (Ok(library), Ok(continue_watching)) => {
                    self.library = library;
                    self.continue_watching = continue_watching;
                }
                (Err(e), _) | (_, Err(e)) => self.toast_error(e.message),
            }
        }
        self.refresh_covers();
    }

    pub fn refresh_covers(&mut self) {
        let Some(cache) = &self.image_cache else {
            return;
        };
        let available: Vec<i64> = self
            .library
            .iter()
            .filter(|c| c.cover_available)
            .map(|c| c.id)
            .collect();
        self.covers.retain(|id, _| available.contains(id));
        let missing: Vec<i64> = available
            .into_iter()
            .filter(|id| !self.covers.contains_key(id))
            .collect();
        if missing.is_empty() {
            return;
        }
        let Some(service) = &self.service else { return };
        let mut loaded = Vec::new();
        for id in missing {
            if let Ok(Some(cover)) = service.load_cover_image(id) {
                let image = cache.rgba(cover.width, cover.height, cover.rgba);
                loaded.push((id, image));
            }
        }
        for (id, image) in loaded {
            self.covers.insert(id, image);
        }
    }

    pub fn course_banner(&self, course: &CourseSummary) -> Option<&Image> {
        self.covers.get(&course.id).or(self.banner_default.as_ref())
    }

    pub fn close_menus(&mut self) {
        self.course_menu_open = false;
        self.library_menu_open = None;
    }

    pub fn toggle_course_menu(&mut self) {
        let next = !self.course_menu_open;
        self.close_menus();
        self.course_menu_open = next;
    }

    pub fn toggle_library_menu(&mut self, course_id: i64) {
        let next = self.library_menu_open != Some(course_id);
        self.close_menus();
        if next {
            self.library_menu_open = Some(course_id);
        }
    }

    pub fn navigate(&mut self, screen: Screen) {
        self.close_menus();
        match &screen {
            Screen::Library => self.refresh_library(),
            Screen::Course(id) => {
                let outcome = self.service.as_ref().map(|service| {
                    (
                        service.mark_course_opened(*id).err(),
                        service.get_course(*id),
                    )
                });
                if let Some((mark, detail)) = outcome {
                    if let Some(e) = mark {
                        self.toast_error(e.message);
                    }
                    match detail {
                        Ok(detail) => {
                            if !detail
                                .chapters
                                .iter()
                                .any(|chapter| Some(chapter.id) == self.selected_chapter)
                            {
                                self.selected_chapter =
                                    detail.chapters.first().map(|chapter| chapter.id);
                            }
                            self.course = Some(detail);
                        }
                        Err(e) => self.toast_error(e.message),
                    }
                }
            }
            Screen::Stats => self.load_stats(self.stats_granularity),
            Screen::Settings => {
                if let Some(service) = &self.service
                    && let Ok(settings) = service.get_settings()
                {
                    self.settings = settings;
                }
            }
            Screen::Player(_) => {}
        }
        self.screen = screen;
        self.modal = None;
    }

    pub fn leave_player(&mut self) {
        if self.player.is_some() {
            self.save_progress_now();
        }
        self.player = None;
        self.player_video_id = None;
        self.video_detail = None;
        self.next_video = None;
        self.up_next = None;
        self.ended_for_video = None;
        self.subtitle_track = None;
        self.subtitle_text.clear();
        self.player_drawer_open = false;
        self.focus_mode = false;
        self.player_chrome_visible = true;
        self.player_chrome_deadline = None;
        let course_id = self.course.as_ref().map(|c| c.id);
        if let Some(id) = course_id {
            self.navigate(Screen::Course(id));
        } else {
            self.navigate(Screen::Library);
        }
    }

    // ------------------------------------------------------------------
    // Scanning and courses
    // ------------------------------------------------------------------

    pub fn start_add_course(&mut self, root: PathBuf) {
        let Some(service) = &self.service else { return };
        match service.scan_course_folder(&root) {
            Ok(preview) => {
                if preview.already_registered {
                    if let Some(id) = preview.course_id {
                        self.open_course(id);
                        self.toast_ok("This folder is already in your library.");
                    }
                    return;
                }
                self.modal = Some(Modal::ScanPreview {
                    preview,
                    root_path: root,
                    is_update: false,
                    course_id: None,
                });
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn open_course(&mut self, course_id: i64) {
        self.navigate(Screen::Course(course_id));
    }

    pub fn select_chapter(&mut self, chapter_id: i64) {
        self.selected_chapter = Some(chapter_id);
    }

    pub fn start_update_scan(&mut self, course_id: i64) {
        let Some(service) = &self.service else { return };
        match service.scan_course_update(course_id) {
            Ok(preview) => {
                let root = self
                    .course
                    .as_ref()
                    .map(|c| PathBuf::from(&c.root_path))
                    .or_else(|| {
                        self.library
                            .iter()
                            .find(|c| c.id == course_id)
                            .map(|c| PathBuf::from(&c.root_path))
                    });
                if let Some(root_path) = root {
                    self.modal = Some(Modal::ScanPreview {
                        preview,
                        root_path,
                        is_update: true,
                        course_id: Some(course_id),
                    });
                }
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn confirm_scan_modal(&mut self) {
        let Some(Modal::ScanPreview {
            root_path,
            is_update,
            course_id,
            ..
        }) = self.modal.take()
        else {
            return;
        };
        let Some(service) = &self.service else { return };
        let result = if is_update {
            match course_id {
                Some(id) => service.confirm_course_update(id).map(|c| c.id),
                None => Err(AppError::new("invalid_state", "Missing course identifier.")),
            }
        } else {
            service.confirm_course_scan(&root_path).map(|c| c.id)
        };
        match result {
            Ok(id) => {
                let message = if is_update {
                    "Course structure updated."
                } else {
                    "Course added."
                };
                self.covers.remove(&id);
                self.refresh_library();
                self.navigate(Screen::Course(id));
                self.toast_ok(message);
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn remove_course(&mut self, course_id: i64) {
        let Some(service) = &self.service else { return };
        let result = service.remove_course(course_id);
        match result {
            Ok(()) => {
                if self.screen == Screen::Course(course_id) {
                    self.course = None;
                    self.screen = Screen::Library;
                }
                self.refresh_library();
                self.toast_ok("Course removed from the library. Files were not changed.");
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn update_metadata(&mut self, course_id: i64, title: String, description: String) {
        let Some(service) = &self.service else { return };
        let patch = CourseMetadataPatch {
            title: Some(title),
            description: Some(if description.trim().is_empty() {
                None
            } else {
                Some(description)
            }),
        };
        match service.update_course_metadata(course_id, patch) {
            Ok(_) => {
                if let Ok(detail) = service.get_course(course_id) {
                    self.course = Some(detail);
                }
                self.refresh_library();
                self.toast_ok("Course details saved.");
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    // ------------------------------------------------------------------
    // Player
    // ------------------------------------------------------------------

    pub fn open_video(&mut self, video_id: i64) {
        if self.player.is_some() {
            self.save_progress_now();
        }
        self.up_next = None;
        self.next_video = None;
        self.ended_for_video = None;
        let Some(service) = &self.service else { return };
        let detail = match service.get_video(video_id) {
            Ok(detail) => detail,
            Err(e) => {
                self.toast_error(e.message);
                return;
            }
        };
        let duration = detail.video.duration_sec.filter(|d| *d > 0.0);
        let position = detail.video.last_position_sec.max(0.0);
        let start_at = if detail.video.completed && duration.is_some_and(|d| position >= d - 5.0) {
            0.0
        } else {
            position
        };
        let next_video = service
            .get_course(detail.course_id)
            .ok()
            .and_then(|course| next_video_in_season(&course, &detail));
        let player = Player::file(detail.file_path.clone());
        // Rune video players start muted; playback should begin with sound.
        player.set_muted(false);
        if let Some(waker) = self.waker.clone() {
            player.set_waker(waker);
        }
        if start_at > 0.0 {
            player.seek(start_at);
        }
        // Start playing as soon as the player page opens.
        player.play();
        self.resources = detail.resources.clone();
        self.notes = service
            .list_notes(Some(NoteFilter {
                video_id: Some(video_id),
                ..Default::default()
            }))
            .unwrap_or_default();
        self.bookmarks = service.list_bookmarks(video_id).unwrap_or_default();
        self.note_edit = TextEdit::new("");
        self.note_title = TextEdit::new("");
        self.note_editing_id = None;
        self.note_capture_time = None;
        self.note_last_key = String::new();
        self.note_dirty_since = None;
        self.subtitle_track = None;
        self.subtitle_text.clear();
        self.player_tab = PlayerTab::Notes;
        self.player_drawer_open = false;
        self.focus_mode = false;
        self.player_chrome_visible = true;
        self.player_chrome_deadline = Some(Instant::now() + std::time::Duration::from_secs(3));
        self.display_time = start_at;
        self.last_time = start_at;
        self.last_tick = Some(Instant::now());
        self.last_playing = false;
        self.pending_delta = 0.0;
        self.last_save = Some(Instant::now());
        self.last_duration_reported = duration;
        self.last_display_second = start_at.floor() as i64;
        self.player_video_id = Some(video_id);
        self.video_detail = Some(detail.clone());
        self.next_video = next_video;
        self.up_next = None;
        self.player = Some(player);
        self.screen = Screen::Player(video_id);
        self.modal = None;
        if let Some(primary) = detail.subtitles.iter().find(|r| r.is_primary).cloned() {
            self.select_subtitle(Some(primary.id));
        }
    }

    pub fn player_snapshot(&self) -> Option<(bool, f64, Option<f64>, f32)> {
        let player = self.player.as_ref()?;
        Some((
            player.is_playing(),
            player.time(),
            player.duration().filter(|d| *d > 0.0),
            player.rate(),
        ))
    }

    pub fn toggle_play(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        if player.is_playing() {
            player.pause();
            self.player_chrome_visible = true;
            self.player_chrome_deadline = None;
            self.save_progress_now();
        } else {
            self.up_next = None;
            self.ended_for_video = None;
            self.player_chrome_visible = true;
            self.player_chrome_deadline = Some(Instant::now() + std::time::Duration::from_secs(3));
            player.play();
            self.last_tick = Some(Instant::now());
            self.last_playing = false;
        }
    }

    pub fn player_pointer_activity(&mut self) {
        self.player_chrome_visible = true;
        let playing = self
            .player
            .as_ref()
            .is_some_and(|player| player.is_playing());
        self.player_chrome_deadline = if playing && !self.player_drawer_open && !self.focus_mode {
            Some(Instant::now() + std::time::Duration::from_secs(3))
        } else {
            None
        };
    }

    pub fn player_hover_changed(&mut self, inside: bool) {
        if inside {
            self.player_pointer_activity();
            return;
        }
        self.player_chrome_deadline = None;
        let playing = self
            .player
            .as_ref()
            .is_some_and(|player| player.is_playing());
        self.player_chrome_visible = !(playing && !self.player_drawer_open && !self.focus_mode);
    }

    pub fn play_next_video_now(&mut self) {
        let next_id = self
            .up_next
            .as_ref()
            .map(|up| up.video_id)
            .or_else(|| self.next_video.as_ref().map(|next| next.id));
        if let Some(video_id) = next_id {
            self.up_next = None;
            self.open_video(video_id);
        }
    }

    fn ensure_video_completed(&mut self, video_id: i64) {
        let already = self
            .video_detail
            .as_ref()
            .is_some_and(|d| d.video.id == video_id && d.video.completed);
        if already {
            return;
        }
        let Some(service) = &self.service else { return };
        if let Ok(progress) = service.set_video_completed(video_id, true) {
            if let Some(detail) = self
                .video_detail
                .as_mut()
                .filter(|d| d.video.id == video_id)
            {
                detail.video.completed = progress.completed;
                detail.video.completed_at = progress.completed_at.clone();
            }
            if let Some(course) = self.course.as_mut() {
                for chapter in &mut course.chapters {
                    if let Some(video) = chapter.videos.iter_mut().find(|v| v.id == video_id) {
                        video.completed = progress.completed;
                        video.completed_at = progress.completed_at.clone();
                    }
                }
            }
        }
    }

    pub fn save_progress_now(&mut self) {
        let Some((playing, time, duration, _rate)) = self.player_snapshot() else {
            return;
        };
        let _ = playing;
        let delta = self.pending_delta;
        self.pending_delta = 0.0;
        let Some(video_id) = self.player_video_id else {
            return;
        };
        let Some(service) = &self.service else { return };
        match service.update_video_progress(video_id, time, duration, delta) {
            Ok(progress) => {
                if let Some(detail) = self.video_detail.as_mut() {
                    detail.video.last_position_sec = progress.last_position_sec;
                    detail.video.watched_sec = progress.watched_sec;
                    detail.video.completed = progress.completed;
                    detail.video.completed_at = progress.completed_at;
                }
                self.last_save = Some(Instant::now());
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn seek_to(&mut self, seconds: f64) {
        let duration = self.player_snapshot().and_then(|s| s.2).unwrap_or(f64::MAX);
        let target = seconds.clamp(0.0, duration);
        if let Some(player) = &self.player {
            player.seek(target);
        }
        self.display_time = target;
        self.last_time = target;
        self.pending_delta = 0.0;
        self.up_next = None;
        self.ended_for_video = None;
        self.player_pointer_activity();
        self.save_progress_now();
    }

    pub fn seek_by(&mut self, delta: f64) {
        let current = self.player_snapshot().map(|s| s.1).unwrap_or(0.0);
        self.seek_to(current + delta);
    }

    pub fn seek_fraction(&mut self, fraction: f64, commit: bool) {
        let Some(duration) = self.player_snapshot().and_then(|s| s.2) else {
            return;
        };
        let target = fraction.clamp(0.0, 1.0) * duration;
        if commit {
            self.seek_to(target);
        } else {
            if let Some(player) = &self.player {
                player.seek_fast(target);
            }
            self.display_time = target;
            self.last_time = target;
        }
    }

    pub fn cycle_speed(&mut self) {
        const SPEEDS: [f32; 6] = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let current = player.rate();
        let next = SPEEDS
            .iter()
            .copied()
            .find(|s| *s > current + 0.001)
            .unwrap_or(SPEEDS[0]);
        player.set_rate(next);
    }

    pub fn adjust_volume(&mut self, delta: f32) {
        if let Some(player) = self.player.as_ref() {
            let next = (player.volume() + delta).clamp(0.0, 1.0);
            player.set_volume(next);
            if next > 0.0 && player.muted() {
                player.set_muted(false);
            }
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        if let Some(player) = self.player.as_ref() {
            let next = volume.clamp(0.0, 1.0);
            player.set_volume(next);
            if next > 0.0 && player.muted() {
                player.set_muted(false);
            }
        }
    }

    pub fn toggle_mute(&mut self) {
        if let Some(player) = self.player.as_ref() {
            player.set_muted(!player.muted());
        }
    }

    pub fn toggle_player_drawer(&mut self, tab: PlayerTab) {
        if self.player_drawer_open && self.player_tab == tab {
            self.player_drawer_open = false;
        } else {
            self.player_tab = tab;
            self.player_drawer_open = true;
        }
        self.player_chrome_visible = true;
        self.player_chrome_deadline = if !self.player_drawer_open
            && self
                .player
                .as_ref()
                .is_some_and(|player| player.is_playing())
        {
            Some(Instant::now() + std::time::Duration::from_secs(3))
        } else {
            None
        };
    }

    pub fn open_new_note_drawer(&mut self) {
        self.player_drawer_open = true;
        self.new_note();
        self.player_chrome_visible = true;
        self.player_chrome_deadline = None;
    }

    pub fn toggle_complete(&mut self, video_id: i64) {
        let Some(service) = &self.service else { return };
        let current = self
            .video_detail
            .as_ref()
            .filter(|d| d.video.id == video_id)
            .map(|d| d.video.completed)
            .or_else(|| {
                self.course.as_ref().and_then(|c| {
                    c.chapters
                        .iter()
                        .flat_map(|ch| &ch.videos)
                        .find(|v| v.id == video_id)
                        .map(|v| v.completed)
                })
            })
            .unwrap_or(false);
        match service.set_video_completed(video_id, !current) {
            Ok(progress) => {
                if let Some(detail) = self
                    .video_detail
                    .as_mut()
                    .filter(|d| d.video.id == video_id)
                {
                    detail.video.completed = progress.completed;
                    detail.video.completed_at = progress.completed_at.clone();
                }
                if let Some(course) = self.course.as_mut() {
                    for chapter in &mut course.chapters {
                        if let Some(video) = chapter.videos.iter_mut().find(|v| v.id == video_id) {
                            video.completed = progress.completed;
                            video.completed_at = progress.completed_at.clone();
                        }
                    }
                }
                if let Screen::Course(course_id) = self.screen
                    && let Some(service) = &self.service
                    && let Ok(detail) = service.get_course(course_id)
                {
                    self.course = Some(detail);
                }
                self.refresh_library();
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn select_subtitle(&mut self, resource_id: Option<i64>) {
        match resource_id {
            None => {
                self.subtitle_track = None;
                self.subtitle_text.clear();
            }
            Some(id) => {
                let Some(service) = &self.service else { return };
                match service.load_subtitle_track(id) {
                    Ok(track) => {
                        self.subtitle_track = Some(track);
                        self.subtitle_text.clear();
                    }
                    Err(e) => {
                        self.subtitle_track = None;
                        self.subtitle_text.clear();
                        self.toast_error(e.message);
                    }
                }
            }
        }
    }

    pub fn new_note(&mut self) {
        if let Some(player) = self.player.as_ref()
            && player.is_playing()
        {
            player.pause();
            self.save_progress_now();
        }
        let time = self.player_snapshot().map(|s| s.1).unwrap_or(0.0);
        self.note_capture_time = Some((time * 1000.0).round() / 1000.0);
        self.note_editing_id = None;
        self.note_edit = TextEdit::new("");
        self.note_title = TextEdit::new("");
        self.note_last_key = String::new();
        self.note_dirty_since = None;
        self.player_tab = PlayerTab::Notes;
        self.player_drawer_open = true;
    }

    pub fn edit_note(&mut self, note_id: i64) {
        let Some(note) = self.notes.iter().find(|n| n.id == note_id).cloned() else {
            return;
        };
        if let Some(player) = self.player.as_ref()
            && player.is_playing()
        {
            player.pause();
            self.save_progress_now();
        }
        self.note_editing_id = Some(note.id);
        self.note_capture_time = note.timestamp_sec;
        self.note_edit = TextEdit::from_html(&note.content_html);
        self.note_title = TextEdit::new(note.title.unwrap_or_default());
        self.note_last_key = format!("{}\u{0}{}", self.note_title.text, self.note_edit.text);
        self.note_dirty_since = None;
        self.player_tab = PlayerTab::Notes;
        self.player_drawer_open = true;
    }

    pub fn clear_note_editor(&mut self) {
        self.note_editing_id = None;
        self.note_capture_time = None;
        self.note_edit = TextEdit::new("");
        self.note_title = TextEdit::new("");
        self.note_last_key = String::new();
        self.note_dirty_since = None;
    }

    fn current_note_key(&self) -> String {
        format!("{}\u{0}{}", self.note_title.text, self.note_edit.text)
    }

    /// Persist the current note editor contents; returns true when a note was written.
    fn persist_note(&mut self, clear_after: bool) -> bool {
        let Some(video_id) = self.player_video_id else {
            return false;
        };
        let text = self.note_edit.text.trim().to_string();
        if text.is_empty() {
            return false;
        }
        let html = self.note_edit.to_html();
        let title_text = self.note_title.text.trim().to_string();
        let title = if title_text.is_empty() {
            None
        } else {
            Some(title_text)
        };
        let timestamp = self
            .note_capture_time
            .or_else(|| self.player_snapshot().map(|s| s.1));
        let Some(service) = &self.service else {
            return false;
        };
        let result = if let Some(note_id) = self.note_editing_id {
            service.update_note(
                note_id,
                NotePatch {
                    title: Some(title),
                    content_html: Some(html),
                    content_text: Some(text),
                    timestamp_sec: None,
                },
            )
        } else {
            service.create_note(video_id, timestamp, &html, &text, title.as_deref())
        };
        match result {
            Ok(saved) => {
                self.notes = service
                    .list_notes(Some(NoteFilter {
                        video_id: Some(video_id),
                        ..Default::default()
                    }))
                    .unwrap_or_default();
                if clear_after {
                    self.clear_note_editor();
                } else {
                    self.note_editing_id = Some(saved.id);
                    self.note_last_key = self.current_note_key();
                    self.note_dirty_since = None;
                }
                true
            }
            Err(e) => {
                self.toast_error(e.message);
                false
            }
        }
    }

    pub fn save_note(&mut self) {
        if self.note_edit.text.trim().is_empty() {
            self.toast_error("Write something before saving the note.");
            return;
        }
        if self.persist_note(true) {
            self.toast_ok("Note saved.");
        }
    }

    fn autosave_note(&mut self) -> bool {
        if self.note_edit.text.trim().is_empty() {
            self.note_dirty_since = None;
            return false;
        }
        if self.persist_note(false) {
            self.toast_ok("Note saved.");
            true
        } else {
            false
        }
    }

    pub fn delete_note(&mut self, note_id: i64) {
        let Some(service) = &self.service else { return };
        match service.delete_note(note_id) {
            Ok(()) => {
                let video_id = self.player_video_id;
                if let Some(id) = video_id {
                    self.notes = service
                        .list_notes(Some(NoteFilter {
                            video_id: Some(id),
                            ..Default::default()
                        }))
                        .unwrap_or_default();
                }
                if self.note_editing_id == Some(note_id) {
                    self.clear_note_editor();
                }
                self.toast_ok("Note deleted.");
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn add_bookmark_current(&mut self) {
        let Some(video_id) = self.player_video_id else {
            return;
        };
        let time = self.player_snapshot().map(|s| s.1).unwrap_or(0.0);
        let Some(service) = &self.service else { return };
        match service.create_bookmark(video_id, time, None) {
            Ok(_) => {
                self.bookmarks = service.list_bookmarks(video_id).unwrap_or_default();
                self.toast_ok("Bookmark added.");
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn delete_bookmark(&mut self, bookmark_id: i64) {
        let Some(service) = &self.service else { return };
        match service.delete_bookmark(bookmark_id) {
            Ok(()) => {
                if let Some(video_id) = self.player_video_id {
                    self.bookmarks = service.list_bookmarks(video_id).unwrap_or_default();
                }
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn open_resource_in_app(&mut self, resource_id: i64) {
        let Some(resource) = self.resources.iter().find(|r| r.id == resource_id).cloned() else {
            return;
        };
        let Some(service) = &self.service else { return };
        match resource.kind.as_str() {
            "subtitle" => {
                self.select_subtitle(Some(resource_id));
                self.player_tab = PlayerTab::Resources;
            }
            "markdown" | "txt" => match service.load_text_resource(resource_id) {
                Ok(doc) => {
                    let kind = if doc.kind == "markdown" {
                        PreviewKind::Markdown {
                            text: doc.text,
                            truncated: doc.truncated,
                        }
                    } else {
                        PreviewKind::Text {
                            text: doc.text,
                            truncated: doc.truncated,
                        }
                    };
                    self.modal = Some(Modal::ResourcePreview(ResourcePreviewState {
                        resource_id,
                        title: resource.display_name.clone(),
                        kind,
                    }));
                }
                Err(e) => self.toast_error(e.message),
            },
            "pdf" => match service.open_pdf_document(resource_id) {
                Ok(document) => {
                    self.modal = Some(Modal::ResourcePreview(ResourcePreviewState {
                        resource_id,
                        title: resource.display_name.clone(),
                        kind: PreviewKind::Pdf {
                            document,
                            page: 0,
                            scale: 1.0,
                            error: None,
                            image: None,
                        },
                    }));
                    self.render_pdf_modal_page();
                }
                Err(e) => self.toast_error(e.message),
            },
            _ => self.toast_error("Use Open with system for this file."),
        }
    }

    pub fn render_pdf_modal_page(&mut self) {
        let Some(Modal::ResourcePreview(ResourcePreviewState {
            resource_id,
            kind:
                PreviewKind::Pdf {
                    document,
                    page,
                    scale,
                    ..
                },
            ..
        })) = self.modal.as_ref()
        else {
            return;
        };
        let page = *page;
        let scale = *scale;
        let resource_id = *resource_id;
        let page_count = document.page_count;
        let Some(service) = &self.service else { return };
        let mut error = None;
        let mut rendered: Option<Image> = None;
        if page >= page_count {
            error = Some("That PDF page does not exist.".to_string());
        } else {
            match service.render_pdf_page(resource_id, page, scale) {
                Ok(page_image) => match &self.image_cache {
                    Some(cache) => {
                        rendered =
                            Some(cache.rgba(page_image.width, page_image.height, page_image.rgba));
                    }
                    None => {
                        error = Some("The image renderer is not ready yet.".to_string());
                    }
                },
                Err(e) => error = Some(e.message),
            }
        }
        if let Some(Modal::ResourcePreview(ResourcePreviewState {
            kind: PreviewKind::Pdf {
                error: e, image, ..
            },
            ..
        })) = self.modal.as_mut()
        {
            *e = error;
            *image = rendered;
        }
    }

    pub fn pdf_zoom(&mut self, delta: f32) {
        let new_scale = match self.modal.as_ref() {
            Some(Modal::ResourcePreview(ResourcePreviewState {
                kind: PreviewKind::Pdf { scale, .. },
                ..
            })) => Some((*scale + delta).clamp(0.5, 3.0)),
            _ => None,
        };
        if let Some(scale) = new_scale {
            if let Some(Modal::ResourcePreview(ResourcePreviewState {
                kind: PreviewKind::Pdf { scale: s, .. },
                ..
            })) = self.modal.as_mut()
            {
                *s = scale;
            }
            self.render_pdf_modal_page();
        }
    }

    pub fn pdf_page_delta(&mut self, delta: i32) {
        let new_page = match self.modal.as_ref() {
            Some(Modal::ResourcePreview(ResourcePreviewState {
                kind: PreviewKind::Pdf { document, page, .. },
                ..
            })) => {
                let next =
                    (*page as i32 + delta).clamp(0, document.page_count.saturating_sub(1) as i32);
                Some(next as usize)
            }
            _ => None,
        };
        if let Some(next) = new_page {
            if let Some(Modal::ResourcePreview(ResourcePreviewState {
                kind: PreviewKind::Pdf { page, .. },
                ..
            })) = self.modal.as_mut()
            {
                *page = next;
            }
            self.render_pdf_modal_page();
        }
    }

    pub fn open_resource_external(&mut self, resource_id: i64, tx: &mut Tx) {
        let Some(service) = &self.service else { return };
        match service.openable_resource_path(resource_id) {
            Ok(path) => {
                if let Err(e) = tx.open_path(path) {
                    self.toast_error(e.to_string());
                }
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn open_course_folder(&mut self, course_id: i64, tx: &mut Tx) {
        let Some(service) = &self.service else { return };
        match service.openable_course_root(course_id) {
            Ok(path) => {
                if let Err(e) = tx.open_path(path) {
                    self.toast_error(e.to_string());
                }
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    // ------------------------------------------------------------------
    // Stats
    // ------------------------------------------------------------------

    pub fn load_stats(&mut self, granularity: StatsGranularity) {
        self.stats_granularity = granularity;
        let Some(service) = &self.service else { return };
        match service.get_stats(StatsRange {
            granularity,
            anchor_date: Some(today_local_date_key()),
        }) {
            Ok(stats) => self.stats = Some(stats),
            Err(e) => self.toast_error(e.message),
        }
    }

    // ------------------------------------------------------------------
    // Settings
    // ------------------------------------------------------------------

    pub fn set_theme(&mut self, theme: &str) {
        let Some(service) = &self.service else { return };
        match service.set_setting("theme", &serde_json::json!(theme).to_string()) {
            Ok(settings) => {
                self.settings = settings;
                self.toast_ok(format!("Theme set to {theme}."));
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn start_shortcut_capture(&mut self, action: &str) {
        self.shortcut_capture = Some(action.to_string());
        self.toast = None;
    }

    pub fn cancel_shortcut_capture(&mut self) {
        self.shortcut_capture = None;
    }

    fn apply_shortcut_capture(&mut self, event: &KeyEvent) -> bool {
        let Some(action) = self.shortcut_capture.clone() else {
            return false;
        };
        if matches!(event.key, Key::Escape) {
            self.shortcut_capture = None;
            return true;
        }
        let Some(key_name) = key_name(&event.key) else {
            return true;
        };
        let mut combo = String::new();
        if event.mods.cmd || event.mods.ctrl {
            combo.push_str("Ctrl+");
        }
        if event.mods.alt {
            combo.push_str("Alt+");
        }
        if event.mods.shift {
            combo.push_str("Shift+");
        }
        combo.push_str(&key_name);
        let mut shortcuts = self
            .settings
            .shortcuts
            .as_object()
            .cloned()
            .unwrap_or_default();
        shortcuts.insert(action.clone(), serde_json::Value::String(combo));
        let payload = serde_json::Value::Object(shortcuts).to_string();
        let Some(service) = &self.service else {
            return true;
        };
        match service.set_setting("shortcuts", &payload) {
            Ok(settings) => {
                self.settings = settings;
                self.shortcut_capture = None;
                self.toast_ok("Shortcut updated.");
            }
            Err(e) => {
                self.toast_error(e.message);
                self.shortcut_capture = None;
            }
        }
        true
    }

    pub fn reset_shortcuts(&mut self) {
        let Some(service) = &self.service else { return };
        match service.set_setting("shortcuts", "{}") {
            Ok(settings) => {
                self.settings = settings;
                self.toast_ok("Shortcuts reset to defaults.");
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn backup_to(&mut self, path: PathBuf) {
        let Some(service) = &self.service else { return };
        match service.backup_database(&path) {
            Ok(()) => self.toast_ok("Database backup created."),
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn restore_from(&mut self, path: PathBuf) {
        let Some(service) = &self.service else { return };
        match service.restore_database(&path) {
            Ok(()) => {
                self.modal = Some(Modal::RestartPrompt);
            }
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn export_notes_to(&mut self, format: ExportFormat, path: PathBuf) {
        let Some(course_id) = self.course.as_ref().map(|c| c.id) else {
            self.toast_error("Open a course before exporting notes.");
            return;
        };
        let Some(service) = &self.service else { return };
        match service.export_notes(course_id, format, &path) {
            Ok(result) => self.toast_ok(format!("Exported {} note(s).", result.note_count)),
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn clear_subtitle_cache(&mut self) {
        let Some(service) = &self.service else { return };
        match service.clear_subtitle_cache() {
            Ok(()) => self.toast_ok("Subtitle cache cleared."),
            Err(e) => self.toast_error(e.message),
        }
    }

    pub fn confirm_close(&mut self, tx: &mut Tx) {
        self.save_progress_now();
        self.save_window_state();
        self.modal = None;
        tx.close_window();
    }
}

// --------------------------------------------------------------------------
// Rune lifecycle hooks
// --------------------------------------------------------------------------

pub fn setup(s: &mut AppState, waker: Waker) {
    s.image_cache = Some(ImageCache::new(waker.clone()));
    if let Some(runtime) = s.updater_runtime.as_mut() {
        runtime.add_waker(waker.clone());
    } else {
        s.updater.view = rune_update::machine::View::Disabled;
    }
    s.waker = Some(waker);
    let (logo, banner_default) = match &s.image_cache {
        Some(cache) => (
            load_embedded_image(cache, LOGO_PNG),
            load_embedded_image(cache, BANNER_DEFAULT_PNG),
        ),
        None => (None, None),
    };
    s.logo = logo;
    s.banner_default = banner_default;
    s.refresh_covers();
}

pub fn on_close_request(s: &mut AppState, _tx: &mut Tx) -> CloseResponse {
    s.modal = Some(Modal::ConfirmClose);
    CloseResponse::Defer
}

pub fn on_close(s: &mut AppState, _tx: &mut Tx) {
    s.save_progress_now();
}

pub fn on_quit_request_with_reason(
    _s: &mut AppState,
    _reason: rune::QuitReason,
    _tx: &mut Tx,
) -> rune::QuitResponse {
    rune::QuitResponse::Quit
}

pub fn on_quit(s: &mut AppState, _tx: &mut Tx) {
    s.save_progress_now();
    s.save_window_state();
    if let Some(runtime) = s.updater_runtime.as_mut() {
        runtime.on_quit();
    }
}

fn key_name(key: &Key) -> Option<String> {
    Some(match key {
        Key::Text(t) => {
            let trimmed = t.trim();
            if trimmed.is_empty() {
                return None;
            }
            match trimmed {
                " " => "Space".to_string(),
                other => {
                    let upper = other.to_ascii_uppercase();
                    if upper.chars().all(|c| c.is_ascii_graphic()) && upper.chars().count() <= 8 {
                        upper
                    } else {
                        return None;
                    }
                }
            }
        }
        Key::Enter => "Enter".to_string(),
        Key::Escape => "Escape".to_string(),
        Key::Tab => "Tab".to_string(),
        Key::Backspace => "Backspace".to_string(),
        Key::Delete => "Delete".to_string(),
        Key::Left => "ArrowLeft".to_string(),
        Key::Right => "ArrowRight".to_string(),
        Key::Up => "ArrowUp".to_string(),
        Key::Down => "ArrowDown".to_string(),
        Key::Home => "Home".to_string(),
        Key::End => "End".to_string(),
        Key::PageUp => "PageUp".to_string(),
        Key::PageDown => "PageDown".to_string(),
        Key::Function(n) => format!("F{n}"),
        _ => return None,
    })
}

pub fn on_key_capture(s: &mut AppState, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.shortcut_capture.is_some()
        || s.modal.is_some()
        || !matches!(s.screen, Screen::Player(_))
        || tx.text_focused()
    {
        return false;
    }
    if matches!(&event.key, Key::Text(t) if t.as_str() == " ")
        && !s.note_edit.focused
        && !s.note_title.focused
    {
        s.toggle_play();
        return true;
    }
    false
}

pub fn on_key(s: &mut AppState, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.shortcut_capture.is_some() {
        return s.apply_shortcut_capture(event);
    }
    if s.modal.is_some() {
        if matches!(event.key, Key::Escape) {
            s.modal = None;
            return true;
        }
        return false;
    }
    match &event.key {
        Key::Escape => {
            if matches!(s.screen, Screen::Player(_)) && s.player_drawer_open {
                s.player_drawer_open = false;
                true
            } else if s.focus_mode {
                s.focus_mode = false;
                true
            } else if matches!(s.screen, Screen::Player(_)) {
                s.leave_player();
                true
            } else if !matches!(s.screen, Screen::Library) {
                s.navigate(Screen::Library);
                true
            } else {
                false
            }
        }
        _ if matches!(s.screen, Screen::Player(_)) => match &event.key {
            Key::Text(t) if t.as_str() == " " => {
                s.toggle_play();
                true
            }
            Key::Text(t) if t.eq_ignore_ascii_case("m") => {
                s.toggle_mute();
                true
            }
            Key::Text(t) if t.eq_ignore_ascii_case("f") => {
                tx.toggle_full_screen();
                true
            }
            Key::Text(t) if t.eq_ignore_ascii_case("n") => {
                s.new_note();
                true
            }
            Key::Text(t) if t.as_str() == "+" || t.as_str() == "=" => {
                s.adjust_volume(0.1);
                true
            }
            Key::Text(t) if t.as_str() == "-" => {
                s.adjust_volume(-0.1);
                true
            }
            Key::Left => {
                s.seek_by(-5.0);
                true
            }
            Key::Right => {
                s.seek_by(5.0);
                true
            }
            Key::Up => {
                s.adjust_volume(0.1);
                true
            }
            Key::Down => {
                s.adjust_volume(-0.1);
                true
            }
            Key::Escape => {
                s.focus_mode = false;
                true
            }
            _ => false,
        },
        _ => false,
    }
}

pub fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    if s.poll_updater(tx) {
        changed = true;
    }
    // Auto-dismiss transient toasts on a timer wake.
    if let Some(deadline) = s.toast_deadline {
        if s.toast.is_none() {
            s.toast_deadline = None;
        } else {
            let now = Instant::now();
            if now >= deadline {
                s.toast = None;
                s.toast_deadline = None;
                changed = true;
            } else {
                tx.wake_after_key(WakeKey::new(1), deadline.saturating_duration_since(now));
            }
        }
    }
    // Debounced note autosave (800 ms after the last edit).
    if matches!(s.screen, Screen::Player(_))
        && (s.note_editing_id.is_some() || s.note_capture_time.is_some())
    {
        let key = s.current_note_key();
        if key != s.note_last_key {
            s.note_last_key = key;
            s.note_dirty_since = Some(Instant::now());
        }
        if let Some(since) = s.note_dirty_since {
            if since.elapsed().as_millis() >= 800 && !s.note_edit.text.trim().is_empty() {
                if s.autosave_note() {
                    changed = true;
                }
            } else {
                tx.request_poll();
            }
        }
    }
    let Some((playing, time, duration, rate)) = s.player_snapshot() else {
        return changed;
    };
    let now = Instant::now();
    if let Some(deadline) = s.player_chrome_deadline {
        if now >= deadline {
            s.player_chrome_deadline = None;
            if playing && s.player_chrome_visible && !s.player_drawer_open && !s.focus_mode {
                s.player_chrome_visible = false;
                changed = true;
            }
        } else {
            tx.wake_after_key(WakeKey::new(3), deadline.saturating_duration_since(now));
        }
    }
    if let Some(prev) = s.last_tick {
        let dt = now.duration_since(prev).as_secs_f64().clamp(0.0, 2.0);
        if playing && s.last_playing {
            let expected = s.last_time + dt * rate as f64;
            if (time - expected).abs() <= 2.0 {
                s.pending_delta += dt * rate as f64;
            }
        }
    }
    s.last_tick = Some(now);
    s.last_time = time;
    s.last_playing = playing;

    if let Some(dur) = duration
        && s.last_duration_reported.is_none()
        && let (Some(video_id), Some(service)) = (s.player_video_id, s.service.as_ref())
    {
        match service.report_video_duration(video_id, dur) {
            Ok(result) => {
                s.last_duration_reported = Some(result.duration_sec);
                if let Some(detail) = s.video_detail.as_mut() {
                    detail.video.duration_sec = Some(dur);
                    if result.completed {
                        detail.video.completed = true;
                    }
                }
            }
            Err(e) => s.toast_error(e.message),
        }
    }

    let save_due = s.pending_delta > 0.0
        && (!playing
            || s.last_save
                .map(|t| t.elapsed().as_secs_f64() >= 5.0)
                .unwrap_or(true));
    if save_due {
        let delta = s.pending_delta;
        s.pending_delta = 0.0;
        if let (Some(video_id), Some(service)) = (s.player_video_id, s.service.as_ref()) {
            match service.update_video_progress(video_id, time, duration, delta) {
                Ok(progress) => {
                    if let Some(detail) = s.video_detail.as_mut() {
                        detail.video.last_position_sec = progress.last_position_sec;
                        detail.video.watched_sec = progress.watched_sec;
                        detail.video.completed = progress.completed;
                        detail.video.completed_at = progress.completed_at;
                    }
                }
                Err(e) => s.toast_error(e.message),
            }
        }
        s.last_save = Some(now);
    }

    if let Some(track) = &s.subtitle_track {
        let active = active_cues(&track.cues, time);
        let text = active
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if text != s.subtitle_text {
            s.subtitle_text = text;
            changed = true;
        }
    } else if !s.subtitle_text.is_empty() {
        s.subtitle_text.clear();
        changed = true;
    }

    let second = time.floor() as i64;
    if second != s.last_display_second {
        s.last_display_second = second;
        changed = true;
    }
    s.display_time = time;
    if let Some(video_id) = s.player_video_id {
        let now = Instant::now();
        let ended = s
            .player
            .as_ref()
            .is_some_and(|player| matches!(player.state(), PlayerState::Ended));
        if ended {
            if s.ended_for_video != Some(video_id) {
                s.ended_for_video = Some(video_id);
                s.player_chrome_visible = true;
                s.player_chrome_deadline = None;
                s.save_progress_now();
                s.ensure_video_completed(video_id);
                s.refresh_library();
                s.up_next = s.next_video.as_ref().map(|next| UpNext {
                    video_id: next.id,
                    title: next.title.clone(),
                    seconds_left: NEXT_VIDEO_COUNTDOWN_SECS as u32,
                    deadline: now + std::time::Duration::from_secs(NEXT_VIDEO_COUNTDOWN_SECS),
                });
                changed = true;
            }
            if let Some(up) = s.up_next.as_ref() {
                if now >= up.deadline {
                    s.play_next_video_now();
                    return true;
                }
                let remaining = up.deadline.saturating_duration_since(now);
                let seconds = (remaining.as_secs_f64().ceil() as u32).max(1);
                let changed_seconds = seconds != up.seconds_left;
                if changed_seconds && let Some(up) = s.up_next.as_mut() {
                    up.seconds_left = seconds;
                }
                tx.wake_after_key(
                    WakeKey::new(2),
                    remaining.min(std::time::Duration::from_millis(120)),
                );
                if changed_seconds {
                    changed = true;
                }
            }
        } else if s.ended_for_video == Some(video_id) {
            s.ended_for_video = None;
            s.up_next = None;
            changed = true;
        }
    }
    if playing && s.player.is_some() {
        tx.request_poll();
    }
    changed
}

pub fn current_time_now() -> String {
    now_utc()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_image_assets_decode() {
        for (name, bytes, expected) in [
            ("logo", LOGO_PNG, (1024, 1024)),
            ("default banner", BANNER_DEFAULT_PNG, (1600, 600)),
        ] {
            let decoded = image::load_from_memory(bytes)
                .unwrap_or_else(|e| panic!("{name} decodes: {e}"))
                .to_rgba8();
            assert_eq!(decoded.dimensions(), expected, "{name} size");
        }
    }
}
