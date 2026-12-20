use co_learn::app::{AppState, Modal, PlayerTab, PreviewKind, Screen, open_with_paths, setup};
use co_learn::service::AppPaths;
use rune::{Env, Key, KeyEvent, Runtime, TextEdit};
use rune_update::machine::View;
use std::fs;
use std::path::Path;
use std::sync::Arc;

fn touch(path: &Path, content: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn new_state(dir: &Path) -> AppState {
    let paths = AppPaths::new(dir.join("data"), dir.join("cache"), dir.join("logs"));
    let mut state = open_with_paths(paths);
    setup(&mut state, Arc::new(|| {}));
    state
}

fn minimal_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>".to_string(),
        "<< /Length 28 >>\nstream\n1 0 0 RG 10 10 m 190 90 l S\nendstream".to_string(),
    ];
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", i + 1, obj));
    }
    let xref_offset = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    pdf.push_str("0000000000 65535 f \n");
    for offset in &offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        objects.len() + 1,
        xref_offset
    ));
    pdf.into_bytes()
}

#[test]
fn headless_ui_course_and_library_flow() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Course");
    touch(&root.join("Chapter 1/01 - Intro.mp4"), b"not a real video");
    touch(
        &root.join("Chapter 1/01 - Intro.srt"),
        b"1\n00:00:01,000 --> 00:00:03,000\nHello\n",
    );
    touch(
        &root.join("banner.png"),
        include_bytes!("../assets/banners/course-default.png"),
    );
    touch(
        &root.join("course.json"),
        br#"{"version":1,"title":"Course","cover":"banner.png"}"#,
    );

    let mut state = new_state(dir.path());
    state.start_add_course(root);
    assert!(
        matches!(state.modal, Some(Modal::ScanPreview { .. })),
        "scan preview modal opens"
    );
    state.confirm_scan_modal();
    let course_id = match state.screen {
        Screen::Course(id) => id,
        other => panic!("confirming scan should open the course, got {other:?}"),
    };
    assert_eq!(state.library.len(), 1);
    assert!(
        state.library[0].cover_available,
        "dataset cover is detected on scan"
    );
    assert!(
        state.course_banner(&state.library[0]).is_some(),
        "course cover is loaded from the dataset"
    );
    let video_id = state.course.as_ref().unwrap().chapters[0].videos[0].id;

    let mut rt = Runtime::new(
        state,
        co_learn::ui::view,
        (1280.0, 800.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.frame(0.0);
    assert!(rt.find("course-actions").is_some(), "course header renders");
    assert!(
        rt.find(&format!("video-complete-{video_id}")).is_some(),
        "video row renders the icon-only completion toggle"
    );
    assert!(
        rt.find(&format!("video-tick-{video_id}")).is_some(),
        "video row renders its check-circle state icon"
    );
    for key in [
        "sidebar",
        "nav-library",
        "nav-stats",
        "nav-settings",
        "add-course",
        "theme-cycle",
        "sidebar-toggle",
        "course-seasons",
        "course-videos",
        "selected-season",
    ] {
        assert!(rt.find(key).is_some(), "course page renders {key}");
    }
    let (toggle_x, toggle_y) = rt.find("sidebar-toggle").unwrap();
    rt.pointer_down(toggle_x, toggle_y);
    rt.pointer_up(toggle_x, toggle_y);
    rt.frame(1.0 / 60.0);
    rt.update(|s, _| {
        assert!(
            s.settings.window_state.sidebar_minimized,
            "clicking the sidebar toggle minimizes it"
        );
    });
    assert!(
        rt.find("sidebar").is_some(),
        "the minimized sidebar still renders its actions"
    );
    let (toggle_x, toggle_y) = rt.find("sidebar-toggle").unwrap();
    rt.pointer_down(toggle_x, toggle_y);
    rt.pointer_up(toggle_x, toggle_y);
    rt.frame(1.0 / 60.0);
    rt.update(|s, _| {
        assert!(
            !s.settings.window_state.sidebar_minimized,
            "clicking the sidebar toggle restores it"
        );
    });
    let (ax, ay) = rt.find("course-actions").unwrap();
    rt.pointer_down(ax, ay);
    rt.pointer_up(ax, ay);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        rt.find("menu-update-course").is_some(),
        "actions menu opens"
    );
    assert!(rt.find("menu-open-folder").is_some());
    assert!(rt.find("menu-remove-course").is_some());
    // Navigate back to the library.
    rt.update(|s, _| s.navigate(Screen::Library));
    rt.frame(1.0 / 60.0);
    assert!(
        rt.find("add-course").is_some(),
        "library renders Add Course"
    );
    assert!(
        rt.find("dashboard-hero").is_some(),
        "library renders the dashboard hero"
    );
    assert!(
        rt.find("dash-metric-courses").is_some(),
        "dashboard renders the courses overview metric"
    );
    assert!(
        rt.find("theme-cycle").is_some(),
        "dashboard renders the theme selector"
    );
    assert!(
        rt.find("app-logo").is_some(),
        "titlebar renders the app logo"
    );
    assert!(
        rt.find(&format!("course-banner-{course_id}")).is_some(),
        "course card renders a top banner"
    );
    assert!(
        rt.find(&format!("course-open-{course_id}")).is_some(),
        "course card action renders"
    );
    assert!(
        rt.find(&format!("course-menu-{course_id}")).is_some(),
        "course card menu trigger renders"
    );
}

#[test]
fn headless_ui_player_notes_and_subtitles() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Course");
    touch(&root.join("Ch/01.mp4"), include_bytes!("fixtures/rgbw.mp4"));
    touch(
        &root.join("Ch/01.srt"),
        b"1\n00:00:01,000 --> 00:00:05,000\nHello\n",
    );
    touch(&root.join("Ch/02.mp4"), include_bytes!("fixtures/rgbw.mp4"));

    let mut state = new_state(dir.path());
    state.start_add_course(root);
    state.confirm_scan_modal();
    let course = state.course.clone().unwrap();
    let video = course.chapters[0].videos[0].clone();
    let next_video = course.chapters[0].videos[1].clone();
    state.open_video(video.id);
    assert_eq!(state.screen, Screen::Player(video.id));
    assert_eq!(
        state.next_video.as_ref().map(|next| next.id),
        Some(next_video.id),
        "next video in the same season is detected"
    );
    assert!(state.player.is_some());
    assert!(
        !state.player.as_ref().unwrap().muted(),
        "video starts with sound unmuted"
    );
    assert_eq!(state.player_tab, PlayerTab::Notes);
    let track = state
        .subtitle_track
        .as_ref()
        .expect("primary subtitle loads");
    assert_eq!(track.cues.len(), 1);
    assert_eq!(track.cues[0].text, "Hello");

    let mut rt = Runtime::new(
        state,
        co_learn::ui::view,
        (1280.0, 800.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.frame(0.0);
    assert!(rt.find("play-pause").is_some());
    assert!(rt.find("video-surface").is_some());
    assert!(rt.find("add-note").is_some());
    assert!(rt.find("seek-back").is_some());
    assert!(
        rt.find("player-side").is_none(),
        "player uses a full-screen layout without a fixed side panel"
    );
    assert!(rt.find("player-top").is_some());
    assert!(rt.find("player-controls").is_some());

    // Focus another toolbar button; Space must still pause/play instead of activating it.
    rt.update(|s, tx| {
        s.player_chrome_visible = true;
        s.player_chrome_deadline = None;
        tx.focus("player-notes", true);
    });
    let playing_before = rt.state.player.as_ref().unwrap().is_playing();
    rt.key(KeyEvent::from(Key::Text(" ".into())));
    rt.frame(1.0 / 60.0);
    if playing_before {
        assert!(
            rt.state
                .player
                .as_ref()
                .is_some_and(|player| !player.is_playing()),
            "Space pauses playback"
        );
    } else {
        assert!(
            rt.state.player_chrome_deadline.is_some(),
            "Space invokes the play branch of toggle_play"
        );
    }
    assert!(
        rt.find("player-side").is_none(),
        "Space does not activate the focused Notes button"
    );

    // Chrome auto-hides while playing, and mouse movement reveals it again.
    rt.update(|s, _| {
        if let Some(player) = s.player.as_ref()
            && !player.is_playing()
        {
            player.play();
        }
        s.player_chrome_visible = false;
        s.player_chrome_deadline = None;
    });
    rt.frame(1.0 / 60.0);
    assert!(
        rt.find("player-top").is_none() && rt.find("player-controls").is_none(),
        "toolbar hides while playing when pointer is idle"
    );
    rt.pointer_move(640.0, 400.0);
    rt.frame(1.0 / 60.0);
    assert!(
        rt.find("player-top").is_some() && rt.find("player-controls").is_some(),
        "mouse movement reveals the hidden toolbar"
    );

    rt.update(|s, _| s.new_note());
    rt.frame(1.0 / 60.0);
    assert!(
        rt.find("player-side").is_some(),
        "Add Note opens the drawer"
    );
    assert!(
        rt.find("note-editor").is_some(),
        "note editor opens after Add Note"
    );
    assert!(rt.find("note-bold").is_some());
    rt.update(|s, _| {
        s.note_edit = TextEdit::new("Hello note");
        s.save_note();
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.notes.len(), 1);
    assert!(
        rt.find("note-editor").is_none(),
        "manual save closes the editor"
    );
    let note_id = rt.state.notes[0].id;
    assert!(
        rt.find(&format!("note-{note_id}")).is_some(),
        "saved note is listed"
    );

    rt.update(|s, _| {
        let next = s.next_video.clone().expect("next video available");
        s.up_next = Some(co_learn::app::UpNext {
            video_id: next.id,
            title: next.title,
            seconds_left: 7,
            deadline: std::time::Instant::now() + std::time::Duration::from_secs(7),
        });
    });
    rt.frame(1.0 / 60.0);
    assert!(
        rt.find("up-next-card").is_some(),
        "up-next countdown card is shown"
    );
    assert!(
        rt.find("up-next-play").is_some(),
        "Play now button is shown"
    );
    let (px, py) = rt.find("up-next-play").unwrap();
    rt.pointer_down(px, py);
    rt.pointer_up(px, py);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(
        rt.state.screen,
        Screen::Player(next_video.id),
        "Play now skips the timer and opens the next video"
    );
    assert!(
        rt.state.next_video.is_none(),
        "last video in the season has no next video"
    );
}

#[test]
fn headless_ui_pdf_modal_and_settings_stats() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Course");
    touch(&root.join("Ch/01.mp4"), b"not a real video");
    touch(&root.join("Ch/01.pdf"), &minimal_pdf());

    let mut state = new_state(dir.path());
    state.start_add_course(root);
    state.confirm_scan_modal();
    let course = state.course.clone().unwrap();
    let video = course.chapters[0].videos[0].clone();
    state.open_video(video.id);
    let pdf = state
        .resources
        .iter()
        .find(|r| r.kind == "pdf")
        .unwrap()
        .clone();
    state.open_resource_in_app(pdf.id);
    match state.modal.as_ref() {
        Some(Modal::ResourcePreview(preview)) => match &preview.kind {
            PreviewKind::Pdf { image, error, .. } => {
                assert!(error.is_none(), "PDF page rendered: {error:?}");
                assert!(image.is_some(), "PDF page image is available");
            }
            other => panic!("expected PDF preview, got {other:?}"),
        },
        other => panic!("expected resource modal, got {other:?}"),
    }

    let mut rt = Runtime::new(
        state,
        co_learn::ui::view,
        (1280.0, 800.0),
        Env {
            system_dark: false,
            scale: 1.0,
        },
    );
    rt.frame(0.0);
    assert!(rt.find("pdf-page").is_some());
    assert!(rt.find("pdf-next").is_some());
    rt.update(|s, _| {
        s.modal = None;
        s.navigate(Screen::Settings);
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("theme-dark").is_some());
    assert!(rt.find("backup-db").is_some());
    assert!(rt.find("shortcut-rebind-play_pause").is_some());
    rt.update(|s, _| s.navigate(Screen::Stats));
    rt.frame(1.0 / 60.0);
    assert!(rt.find("stats-weekly").is_some());
    assert!(rt.find("stats-daily").is_some());
}

#[test]
fn headless_ui_updates_settings_and_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = new_state(dir.path());
    state.updater.current_version = "0.2.0".to_string();
    state.updater.view = View::Downloading("0.2.1".to_string());
    state.updater.progress = Some(co_learn::updater::UpdateProgress {
        step: "downloading".to_string(),
        downloaded: 512 * 1024,
        total: 1024 * 1024,
    });
    state.screen = Screen::Settings;

    let mut rt = Runtime::new(
        state,
        co_learn::ui::view,
        (1280.0, 800.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.frame(0.0);
    assert!(rt.find("settings-updates").is_some());
    assert!(rt.find("update-status").is_some());
    assert!(rt.find("update-progress").is_some());
    assert!(rt.find("update-check").is_none());

    rt.update(|s, _| {
        s.updater.view = View::Ready("0.2.1".to_string());
        s.updater.progress = None;
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("update-install").is_some());
    rt.update(|s, _| s.open_update_confirmation());
    rt.frame(1.0 / 60.0);
    assert!(matches!(rt.state.modal, Some(Modal::UpdateReady { .. })));
    assert!(rt.find("update-install-confirm").is_some());

    let (lx, ly) = rt.find("update-later").expect("later button renders");
    rt.pointer_down(lx, ly);
    rt.pointer_up(lx, ly);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.state.modal.is_none());

    rt.update(|s, _| {
        s.updater.view = View::Disabled;
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("update-check").is_none());
}

#[test]
fn headless_ui_header_update_indicator_states() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = new_state(dir.path());
    state.updater.current_version = "0.2.0".to_string();
    state.updater.view = View::Checking;

    let mut rt = Runtime::new(
        state,
        co_learn::ui::view,
        (1280.0, 800.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.frame(0.0);
    assert!(rt.find("update-indicator").is_some());
    assert!(rt.find("update-indicator-spinner").is_some());
    assert!(rt.find("update-indicator-progress").is_none());
    // The indicator sits immediately left of the minimize control in the titlebar.
    let (ix, _) = rt.find("update-indicator").expect("indicator renders");
    let (mx, _) = rt.find("win-minimize").expect("minimize renders");
    assert!(ix < mx, "indicator must be left of minimize ({ix} < {mx})");

    rt.update(|s, _| {
        s.updater.view = View::Downloading("0.2.1".to_string());
        s.updater.progress = Some(co_learn::updater::UpdateProgress {
            step: "downloading".to_string(),
            downloaded: 512 * 1024,
            total: 1024 * 1024,
        });
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("update-indicator-progress").is_some());
    assert!(rt.find("update-indicator-spinner").is_none());

    rt.update(|s, _| {
        s.updater.view = View::Ready("0.2.1".to_string());
        s.updater.progress = None;
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("update-indicator").is_some());
    let (ix, iy) = rt.find("update-indicator").expect("CTA renders");
    rt.pointer_down(ix, iy);
    rt.pointer_up(ix, iy);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(matches!(rt.state.modal, Some(Modal::UpdateReady { .. })));
}

#[test]
fn headless_ui_confirmation_dialog_actions_are_right_aligned() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = new_state(dir.path());
    state.modal = Some(Modal::RemoveCourse {
        course_id: 1,
        title: "Course".to_string(),
    });
    let mut rt = Runtime::new(
        state,
        co_learn::ui::view,
        (1280.0, 800.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.frame(0.0);
    rt.settle_all();
    rt.frame(1.0 / 60.0);

    let els = rt.elements();
    let element = |key: &str| {
        els.iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("confirmation dialog renders {key}"))
    };
    let sheet = element("modal-sheet");
    let actions = element("modal-actions");
    let cancel = element("remove-cancel");
    let confirm = element("remove-confirm");
    assert!(rt.find("modal-scrim").is_some());
    assert!(actions.rect[2] > 400.0, "action footer spans the sheet");
    assert!(
        cancel.rect[0] + cancel.rect[2] <= confirm.rect[0] + 0.5,
        "the destructive action is the last button"
    );
    // The sheet has 18 px of padding on each side.
    let right_inset = sheet.rect[0] + sheet.rect[2] - (confirm.rect[0] + confirm.rect[2]);
    assert!(
        (right_inset - 18.0).abs() <= 2.0,
        "actions sit at the sheet's padded right edge: inset={right_inset}"
    );

    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(1.0 / 60.0);
    assert!(
        rt.state.modal.is_none(),
        "Escape dismisses the confirmation"
    );
    assert!(rt.find("modal-sheet").is_none());
}
