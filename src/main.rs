#![forbid(unsafe_code)]

use co_learn::app::Screen;
use co_learn::app::{AppState, on_close, on_close_request, on_key, on_key_capture, poll, setup};
use co_learn::ui::view;
use rune::{App, AppSpec, Titlebar};

fn scene_library(s: &mut AppState) {
    s.navigate(Screen::Library);
}

fn scene_course(s: &mut AppState) {
    if let Some(course) = s.library.first() {
        let id = course.id;
        s.navigate(Screen::Course(id));
    }
}

fn scene_player(s: &mut AppState) {
    if let Some(course) = s.library.first() {
        let id = course.id;
        s.navigate(Screen::Course(id));
        let video_id = s.course.as_ref().and_then(|c| {
            c.chapters
                .iter()
                .flat_map(|ch| &ch.videos)
                .next()
                .map(|v| v.id)
        });
        if let Some(video_id) = video_id {
            s.open_video(video_id);
        }
    }
}

fn scene_course_menu(s: &mut AppState) {
    scene_course(s);
    s.toggle_course_menu();
}

fn scene_stats(s: &mut AppState) {
    s.navigate(Screen::Stats);
}

fn scene_settings(s: &mut AppState) {
    s.navigate(Screen::Settings);
}

fn main() {
    #[cfg(windows)]
    rune_update::win_install::run_if_asked_with_product(
        || {
            Some(rune_update::win_install::ProductSpec::new(
                "Co Learn",
                "co-learn",
                "co-learn.exe",
                env!("CARGO_PKG_VERSION"),
            ))
        },
        || rune::dirs::AppDirs::new("co-learn").map(|d| d.data().to_path_buf()),
    );
    let _ = rune::set_app_icon(include_bytes!("../assets/logo/colearn-logo.png"));
    let spec = AppSpec::<AppState> {
        scenes: &[
            ("library", scene_library),
            ("course", scene_course),
            ("course-menu", scene_course_menu),
            ("player", scene_player),
            ("stats", scene_stats),
            ("settings", scene_settings),
        ],
        fonts: &[
            include_bytes!("../assets/fonts/Inter.ttf"),
            include_bytes!("../assets/fonts/Vazirmatn.ttf"),
        ],
        families: ("Inter, Vazirmatn", "ui-monospace"),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("Co Learn", (1280.0, 800.0), co_learn::app::init, view)
    };
    App::new(spec)
        .on_key_capture(on_key_capture)
        .titlebar(Titlebar::new(36.0).controls(false))
        .on_close_request(on_close_request)
        .on_close(on_close)
        .run();
}
