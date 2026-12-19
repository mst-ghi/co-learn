#![forbid(unsafe_code)]

use co_learn::app::Screen;
use co_learn::app::{
    AppState, init_with_handle, on_close, on_close_request, on_key, on_key_capture, on_quit,
    on_quit_request_with_reason, poll, setup,
};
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

/// Banner printed by the Linux updater's staged-binary `--version` probe.
///
/// `rune-update` sets `RUNE_STAGE_WARM=1`, clears `DISPLAY`/`WAYLAND_DISPLAY`, runs the staged
/// binary with `--version`, and requires an exact match against `co-learn <version> (stable)`.
/// This must be handled before Rune initialises its event loop, which needs a display server.
#[cfg(target_os = "linux")]
const VERSION_BANNER: &str = concat!("co-learn ", env!("CARGO_PKG_VERSION"), " (stable)");

fn main() {
    #[cfg(target_os = "linux")]
    rune::handoff::stage_warm_linux_on_version_if_asked(VERSION_BANNER);

    #[cfg(windows)]
    {
        let product = || {
            rune_update::win_install::ProductSpec::new(
                "Co Learn",
                "co-learn",
                "co-learn.exe",
                env!("CARGO_PKG_VERSION"),
            )
        };
        rune_update::win_install::run_if_asked_with_product(
            || Some(product()),
            || rune::dirs::AppDirs::new("co-learn").map(|d| d.data().to_path_buf()),
        );
        rune_update::windows::run_if_asked_with(|| {
            rune_update::windows::supervisor::SupervisorConfig {
                product: Some(product()),
                ..Default::default()
            }
        });
    }
    #[cfg(target_os = "linux")]
    {
        let config = co_learn::updater::base_config();
        let linux_config = rune_update::linux::LinuxUpdateConfig::from_updater(&config);
        rune_update::linux::run_if_asked_with_config(
            || rune::dirs::AppDirs::new("co-learn").map(|d| d.data().to_path_buf()),
            &linux_config,
        );
    }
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
    let app = App::new(spec)
        .on_key_capture(on_key_capture)
        .titlebar(Titlebar::new(36.0).controls(false))
        .on_close_request(on_close_request)
        .on_close(on_close)
        .on_quit_request_with_reason(on_quit_request_with_reason)
        .on_quit(on_quit);
    let app_handle = app.handle();
    app.init(move || init_with_handle(app_handle)).run();
}
