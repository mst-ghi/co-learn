//! Rune views for every screen and modal.

use crate::app::{AppState, Modal, PlayerTab, PreviewKind, ResourcePreviewState, Screen, Toast};
use crate::format::{
    format_clock, format_date_english, format_duration, format_integer_with_commas,
};
use crate::models::*;
use crate::updater::UPDATE_RELEASES_URL;
use rune::Color;
use rune::tok::{self, type_};
use rune::{
    Align, Block, Cx, Direction, El, FileDialogOptions, Icon, Key, KeyEvent, LoopSpec, Mark,
    PointerEvent, ScrollSpec, Side, Spring, Stagger, SurfaceFit, TextStyle, Transition, Tx, col,
    el, icon, oklch, row, text,
};
use rune_kit::{BarChart, Kit, LineChart, Markdown, TextArea, TextInput};
use rune_update::machine::View;
use std::path::PathBuf;

#[derive(Clone, Copy)]
struct Colors {
    bg: Color,
    card: Color,
    border: Color,
    text: Color,
    muted: Color,
    accent: Color,
    accent_text: Color,
    hover: Color,
    press: Color,
    danger: Color,
    success: Color,
    overlay: Color,
    track: Color,
}

fn colors(dark: bool) -> Colors {
    let t = tok::theme(dark);
    let accent = if dark {
        oklch(0.72, 0.12, 250.0)
    } else {
        oklch(0.55, 0.16, 250.0)
    };
    let accent_text = if dark {
        oklch(0.15, 0.01, 250.0)
    } else {
        oklch(0.985, 0.0, 0.0)
    };
    Colors {
        bg: t.bg,
        card: t.card,
        border: t.card_border,
        text: t.text,
        muted: t.text_secondary,
        accent,
        accent_text,
        hover: t.hover,
        press: t.press,
        danger: if dark {
            oklch(0.66, 0.18, 25.0)
        } else {
            oklch(0.56, 0.2, 25.0)
        },
        success: if dark {
            oklch(0.72, 0.14, 145.0)
        } else {
            oklch(0.54, 0.15, 145.0)
        },
        overlay: Color::BLACK.alpha(0.55),
        track: t.control_track,
    }
}

fn heading(value: impl Into<String>, size: f32, color: Color) -> El {
    let value: String = value.into();
    text(value).font(TextStyle::new(size, 700.0)).color(color)
}

fn label_text(value: impl Into<String>, color: Color) -> El {
    let value: String = value.into();
    text(value).font(type_::BODY).color(color).wrap()
}

fn muted_text(value: impl Into<String>, color: Color) -> El {
    let value: String = value.into();
    text(value).font(type_::LABEL).color(color).wrap()
}

fn button(
    c: Colors,
    key: impl Into<String>,
    label: impl Into<String>,
    primary: bool,
    handler: impl Fn(&mut AppState) + 'static,
) -> El {
    let key = key.into();
    let label = label.into();
    let bg = if primary { c.accent } else { c.card };
    let fg = if primary { c.accent_text } else { c.text };
    el().key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .px(8.0)
        .py(4.0)
        .radius(6.0)
        .fill(bg)
        .border(1.0, if primary { bg } else { c.border })
        .hover(if primary {
            c.accent.alpha(0.88)
        } else {
            c.hover
        })
        .press(if primary {
            c.accent.alpha(0.78)
        } else {
            c.press
        })
        .press_scale(0.96)
        .child(text(label).font(TextStyle::new(12.0, 500.0)).color(fg))
        .on_press(move |s: &mut AppState| handler(s))
}

fn button_tx(
    c: Colors,
    key: impl Into<String>,
    label: impl Into<String>,
    primary: bool,
    handler: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let label = label.into();
    let bg = if primary { c.accent } else { c.card };
    let fg = if primary { c.accent_text } else { c.text };
    el().key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .px(8.0)
        .py(4.0)
        .radius(6.0)
        .fill(bg)
        .border(1.0, if primary { bg } else { c.border })
        .hover(if primary {
            c.accent.alpha(0.88)
        } else {
            c.hover
        })
        .press(if primary {
            c.accent.alpha(0.78)
        } else {
            c.press
        })
        .press_scale(0.96)
        .child(text(label).font(TextStyle::new(12.0, 500.0)).color(fg))
        .on_press(move |s: &mut AppState, tx: &mut Tx| handler(s, tx))
}

fn tiny_button(
    c: Colors,
    key: impl Into<String>,
    label: impl Into<String>,
    handler: impl Fn(&mut AppState) + 'static,
) -> El {
    button(c, key, label, false, handler).px(6.0).py(2.0)
}

// Dialog actions get a slightly larger hit area than inline buttons.
fn dialog_button(
    c: Colors,
    key: impl Into<String>,
    label: impl Into<String>,
    primary: bool,
    handler: impl Fn(&mut AppState) + 'static,
) -> El {
    button(c, key, label, primary, handler)
        .px(12.0)
        .py(7.0)
        .radius(8.0)
}

fn dialog_button_tx(
    c: Colors,
    key: impl Into<String>,
    label: impl Into<String>,
    primary: bool,
    handler: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    button_tx(c, key, label, primary, handler)
        .px(12.0)
        .py(7.0)
        .radius(8.0)
}

fn dialog_danger_button(
    c: Colors,
    key: impl Into<String>,
    label: impl Into<String>,
    handler: impl Fn(&mut AppState) + 'static,
) -> El {
    dialog_button(c, key, label, true, handler)
        .fill(c.danger)
        .border(1.0, c.danger)
        .hover(c.danger.alpha(0.88))
        .press(c.danger.alpha(0.78))
}

fn progress_bar(c: Colors, width: f32, pct: i64, color: Color) -> El {
    let clamped = pct.clamp(0, 100);
    let fill_width = (width * clamped as f32 / 100.0).max(if clamped > 0 { 3.0 } else { 0.0 });
    el().w(width)
        .h(6.0)
        .radius(3.0)
        .fill(c.track)
        .child(el().w(fill_width).h(6.0).radius(3.0).fill(color))
}

// A thin circular track with a colored sweep. The inner disc punches the center out so the
// gradient reads as a ring instead of a pie. `from` starts at 12 o'clock and sweeps clockwise.
fn update_ring(c: Colors, key: &'static str, fill: f32, track: Color, spinning: bool) -> El {
    const SIZE: f32 = 18.0;
    const HOLE: f32 = 12.0;
    let from = -std::f32::consts::FRAC_PI_2;
    let arc = fill.clamp(0.0, 1.0);
    let mut ring = col()
        .key(key)
        .size(SIZE, SIZE)
        .radius(SIZE / 2.0)
        .center()
        .conic_gradient(
            [0.5, 0.5],
            from,
            [(arc, c.accent), (arc, track), (1.0, track)],
        );
    if spinning {
        ring = ring.looping(LoopSpec::rotation(0.9));
    }
    ring.child(
        el().key(format!("{key}-hole"))
            .size(HOLE, HOLE)
            .radius(HOLE / 2.0)
            .fill(c.bg),
    )
}

// Compact state indicator in the titlebar, just left of the window controls. Keeps the signed
// updater's state visible without opening Settings: checking, downloading, then install/restart.
fn update_indicator(c: Colors, s: &AppState) -> El {
    match &s.updater.view {
        View::Starting | View::Checking => row()
            .key("update-indicator")
            .role("status")
            .label("Checking for updates")
            .center_y()
            .gap(6.0)
            .child(update_ring(
                c,
                "update-indicator-spinner",
                0.22,
                c.track,
                true,
            ))
            .child(text("Checking…").font(type_::LABEL).color(c.muted)),
        View::Downloading(_) => {
            let pct = s
                .updater
                .progress
                .as_ref()
                .map(|p| p.percent())
                .unwrap_or(0);
            row()
                .key("update-indicator")
                .role("status")
                .label(format!("Downloading update, {pct} percent"))
                .center_y()
                .gap(6.0)
                .child(update_ring(
                    c,
                    "update-indicator-progress",
                    (pct.clamp(1, 100) as f32) / 100.0,
                    c.track,
                    false,
                ))
                .child(text(format!("{pct}%")).font(type_::LABEL).color(c.muted))
        }
        View::Installing(_) => row()
            .key("update-indicator")
            .role("status")
            .label("Installing update")
            .center_y()
            .gap(6.0)
            .child(update_ring(
                c,
                "update-indicator-spinner",
                0.22,
                c.track,
                true,
            ))
            .child(text("Installing…").font(type_::LABEL).color(c.muted)),
        View::Ready(_) | View::DownloadRequired(_) | View::Installed(_) => {
            button(c, "update-indicator", "Install & Restart", true, |s| {
                s.open_update_confirmation()
            })
            .label("Install and restart to apply the update")
            .px(7.0)
            .py(2.0)
        }
        View::Error(_) => button(c, "update-indicator", "Update failed", false, |s| {
            s.navigate(Screen::Settings)
        })
        .label("Update failed, open update settings")
        .px(7.0)
        .py(2.0),
        View::UpToDate | View::Idle | View::Disabled => el(),
    }
}

fn responsive_grid(width: f32, min_card: f32, gap: f32, items: Vec<El>) -> El {
    if items.is_empty() {
        return col();
    }
    let usable = (width - 28.0).max(min_card);
    let cols = (((usable + gap) / (min_card + gap)).floor() as usize).clamp(1, 4);
    let mut grid = col().w_full().gap(gap);
    let mut iter = items.into_iter();
    loop {
        let row_items: Vec<El> = iter.by_ref().take(cols).collect();
        if row_items.is_empty() {
            break;
        }
        let missing = cols - row_items.len();
        let mut r = row().w_full().gap(gap).items_stretch();
        for item in row_items {
            r = r.child(item.grow(1.0));
        }
        for _ in 0..missing {
            r = r.child(el().grow(1.0));
        }
        grid = grid.child(r);
    }
    grid
}

fn menu_item(
    c: Colors,
    key: impl Into<String>,
    label: impl Into<String>,
    danger: bool,
    handler: impl Fn(&mut AppState) + 'static,
) -> El {
    let key: String = key.into();
    let label = label.into();
    el().key(key)
        .role("menuitem")
        .label(label.clone())
        .focusable(true)
        .w_full()
        .px(8.0)
        .py(5.0)
        .radius(5.0)
        .hover(c.hover)
        .press(c.press)
        .press_scale(0.97)
        .child(
            text(label)
                .font(TextStyle::new(12.0, 500.0))
                .color(if danger { c.danger } else { c.text }),
        )
        .on_press(move |s: &mut AppState| {
            s.close_menus();
            handler(s);
        })
}

fn menu_item_tx(
    c: Colors,
    key: impl Into<String>,
    label: impl Into<String>,
    danger: bool,
    handler: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let key: String = key.into();
    let label = label.into();
    el().key(key)
        .role("menuitem")
        .label(label.clone())
        .focusable(true)
        .w_full()
        .px(8.0)
        .py(5.0)
        .radius(5.0)
        .hover(c.hover)
        .press(c.press)
        .press_scale(0.97)
        .child(
            text(label)
                .font(TextStyle::new(12.0, 500.0))
                .color(if danger { c.danger } else { c.text }),
        )
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            s.close_menus();
            handler(s, tx);
        })
}

fn menu_separator(c: Colors) -> El {
    el().w_full()
        .py(3.0)
        .child(el().w_full().h(1.0).fill(c.border))
}

fn resolve_dark(s: &AppState, cx: &Cx<AppState>) -> bool {
    match s.settings.theme.as_str() {
        "dark" => true,
        "light" => false,
        _ => cx.system_dark(),
    }
}

// --------------------------------------------------------------------------
// Frame and titlebar
// --------------------------------------------------------------------------

fn window_button(
    c: Colors,
    key: &'static str,
    label: &'static str,
    glyph: &'static str,
    handler: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let _ = c;
    let _ = label;
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .px(7.0)
        .py(2.0)
        .radius(4.0)
        .fill(c.track)
        .hover(c.hover)
        .press(c.press)
        .press_scale(0.94)
        .child(text(glyph).font(TextStyle::new(12.0, 600.0)).color(c.text))
        .on_press(move |s: &mut AppState, tx: &mut Tx| handler(s, tx))
}

fn titlebar(cx: &mut Cx<AppState>, c: Colors, s: &AppState, dark: bool) -> El {
    const HEIGHT: f32 = 36.0;
    cx.caption_color(if dark { Color::WHITE } else { Color::BLACK });
    cx.titlebar_height(HEIGHT);
    let insets = cx.chrome_insets();
    let full_screen = cx.is_full_screen();
    let title = match &s.screen {
        Screen::Library => "Co Learn".to_string(),
        Screen::Course(_) => "Co Learn — Course".to_string(),
        Screen::Player(_) => "Co Learn — Player".to_string(),
        Screen::Stats => "Co Learn — Statistics".to_string(),
        Screen::Settings => "Co Learn — Settings".to_string(),
    };
    let mut bar = row()
        .key("titlebar")
        .w_full()
        .h(HEIGHT)
        .fill(c.bg)
        .center_y()
        .window_drag()
        .pl(insets.leading + 12.0)
        .pr(insets.trailing + 12.0)
        .gap(8.0);
    if let Some(logo) = &s.logo {
        bar = bar.child(
            el().key("app-logo")
                .size(19.0, 19.0)
                .pixels_fit(logo.pixels(), SurfaceFit::Fit),
        );
    }
    bar.child(text(title).font(TextStyle::new(12.5, 600.0)).color(c.text))
        .child(el().grow(1.0))
        .child(update_indicator(c, s))
        .child(window_button(
            c,
            "win-minimize",
            "Minimize",
            "—",
            |_, tx| tx.minimize(),
        ))
        .child(window_button(
            c,
            "win-maximize",
            "Maximize or restore",
            "□",
            |_, tx| tx.toggle_maximized(),
        ))
        .child(window_button(
            c,
            "win-fullscreen",
            if full_screen {
                "Exit full screen"
            } else {
                "Full screen"
            },
            "⛶",
            move |_, tx| tx.set_full_screen(!full_screen),
        ))
        .child(window_button(c, "win-close", "Close", "✕", |s, _| {
            s.modal = Some(Modal::ConfirmClose);
        }))
}

fn course_actions_menu(s: &AppState, c: Colors) -> El {
    let Some(course) = &s.course else {
        return el();
    };
    let course_id = course.id;
    col()
        .key("course-actions-menu")
        .w(220.0)
        .padding(5.0)
        .gap(2.0)
        .radius(8.0)
        .fill(c.card)
        .border(1.0, c.border)
        .role("menu")
        .label("Course actions")
        .modal(true, |s: &mut AppState| s.close_menus())
        .motion(Spring::new(0.22, 0.0))
        .transition(Transition::offset(0.0, -6.0).combined(Transition::opacity()))
        .anchored("course-actions", Side::Bottom, Align::End, 5.0)
        .child(menu_item(
            c,
            "menu-update-course",
            "Update Structure",
            false,
            move |s| s.start_update_scan(course_id),
        ))
        .child(menu_item_tx(
            c,
            "menu-open-folder",
            "Open Folder",
            false,
            move |s, tx| s.open_course_folder(course_id, tx),
        ))
        .child(menu_separator(c))
        .child(menu_item_tx(
            c,
            "menu-export-md",
            "Export Notes as Markdown",
            false,
            move |_, tx| {
                let options = FileDialogOptions {
                    title: "Export notes as Markdown".to_string(),
                    file_name: Some("notes.md".to_string()),
                    ..Default::default()
                };
                tx.save_file(options, |s: &mut AppState, result, _| match result {
                    Ok(Some(path)) => s.export_notes_to(ExportFormat::Md, path),
                    Ok(None) => {}
                    Err(e) => s.toast_error(e.to_string()),
                });
            },
        ))
        .child(menu_item_tx(
            c,
            "menu-export-json",
            "Export Notes as JSON",
            false,
            move |_, tx| {
                let options = FileDialogOptions {
                    title: "Export notes as JSON".to_string(),
                    file_name: Some("notes.json".to_string()),
                    ..Default::default()
                };
                tx.save_file(options, |s: &mut AppState, result, _| match result {
                    Ok(Some(path)) => s.export_notes_to(ExportFormat::Json, path),
                    Ok(None) => {}
                    Err(e) => s.toast_error(e.to_string()),
                });
            },
        ))
        .child(menu_separator(c))
        .child(menu_item(
            c,
            "menu-remove-course",
            "Remove Course",
            true,
            move |s| {
                let title = s
                    .course
                    .as_ref()
                    .map(|c| c.title.clone())
                    .unwrap_or_default();
                s.modal = Some(Modal::RemoveCourse { course_id, title });
            },
        ))
}

fn library_course_menu(c: Colors, course_id: i64) -> El {
    col()
        .key("library-course-menu")
        .w(200.0)
        .padding(5.0)
        .gap(2.0)
        .radius(8.0)
        .fill(c.card)
        .border(1.0, c.border)
        .role("menu")
        .label("Course actions")
        .modal(true, |s: &mut AppState| s.close_menus())
        .motion(Spring::new(0.22, 0.0))
        .transition(Transition::offset(0.0, -6.0).combined(Transition::opacity()))
        .anchored(
            format!("course-menu-{course_id}"),
            Side::Bottom,
            Align::End,
            4.0,
        )
        .child(menu_item(
            c,
            "menu-update-course",
            "Update Structure",
            false,
            move |s| s.start_update_scan(course_id),
        ))
        .child(menu_item_tx(
            c,
            "menu-open-folder",
            "Open Folder",
            false,
            move |s, tx| s.open_course_folder(course_id, tx),
        ))
        .child(menu_separator(c))
        .child(menu_item(
            c,
            "menu-remove-course",
            "Remove Course",
            true,
            move |s| {
                let title = s
                    .library
                    .iter()
                    .find(|course| course.id == course_id)
                    .map(|course| course.title.clone())
                    .unwrap_or_else(|| "this course".to_string());
                s.modal = Some(Modal::RemoveCourse { course_id, title });
            },
        ))
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let dark = resolve_dark(s, cx);
    let c = colors(dark);
    let window_width = cx.window_size().0;
    let sidebar_visible = !matches!(s.screen, Screen::Player(_));
    let content_width = window_width
        - if sidebar_visible {
            sidebar_outer_width(s)
        } else {
            0.0
        };
    let screen = match &s.screen {
        Screen::Library => library_view(s, c, content_width),
        Screen::Course(_) => course_view(s, c, content_width),
        Screen::Player(_) => player_view(s, c, dark, window_width),
        Screen::Stats => stats_view(s, c, dark),
        Screen::Settings => settings_view(s, c),
    };
    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(c.bg)
        .child(titlebar(cx, c, s, dark));
    if let Some(error) = &s.startup_error {
        root = root.child(
            row()
                .key("startup-error")
                .w_full()
                .px(16.0)
                .py(8.0)
                .fill(c.danger.alpha(0.18))
                .child(text(error.clone()).font(type_::LABEL).color(c.text).wrap()),
        );
    }
    if let Some(toast) = &s.toast {
        root = root.child(toast_bar(c, toast));
    }
    let mut body = row().key("app-body").w_full().grow(1.0).min_h(0.0);
    if sidebar_visible {
        // Inset the sidebar card from the top, left and bottom edges so it reads as a
        // floating panel rather than a strip glued to the window.
        let outer_width = sidebar_outer_width(s);
        body = body.child(
            el().key("sidebar-wrap")
                .w(outer_width)
                .min_w(outer_width)
                .h_full()
                .pt(SIDEBAR_MARGIN)
                .pb(SIDEBAR_MARGIN)
                .pl(SIDEBAR_MARGIN)
                .child(sidebar(c, s)),
        );
    }
    body = body.child(
        el().key("content")
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .child(screen),
    );
    root = root.child(body);
    if s.course_menu_open && matches!(s.screen, Screen::Course(_)) {
        root = root.child(course_actions_menu(s, c));
    }
    if let Some(menu_course) = s.library_menu_open
        && matches!(s.screen, Screen::Library)
        && s.library.iter().any(|course| course.id == menu_course)
    {
        root = root.child(library_course_menu(c, menu_course));
    }
    if let Some(modal) = &s.modal {
        root = root.child(modal_view(s, c, dark, modal));
    }
    root
}

fn toast_bar(c: Colors, toast: &Toast) -> El {
    row()
        .key("toast")
        .w_full()
        .motion(Spring::new(0.26, 0.0))
        .transition(Transition::offset(0.0, -12.0).combined(Transition::opacity()))
        .px(12.0)
        .py(5.0)
        .gap(8.0)
        .center_y()
        .fill(if toast.is_error {
            c.danger.alpha(0.2)
        } else {
            c.accent.alpha(0.16)
        })
        .child(
            text(toast.message.clone())
                .font(type_::LABEL)
                .color(c.text)
                .wrap(),
        )
        .child(el().grow(1.0))
        .child(tiny_button(c, "toast-dismiss", "Dismiss", |s| {
            s.dismiss_toast()
        }))
}

// --------------------------------------------------------------------------
// Sidebar
// --------------------------------------------------------------------------

/// Breathing room between the sidebar card and the window edges.
const SIDEBAR_MARGIN: f32 = 12.0;

fn sidebar_width(s: &AppState) -> f32 {
    if s.settings.window_state.sidebar_minimized {
        64.0
    } else {
        208.0
    }
}

fn sidebar_outer_width(s: &AppState) -> f32 {
    sidebar_width(s) + SIDEBAR_MARGIN
}

fn sidebar_item(
    c: Colors,
    key: impl Into<String>,
    glyph: &'static Icon,
    label: impl Into<String>,
    active: bool,
    minimized: bool,
    handler: impl Fn(&mut AppState) + 'static,
) -> El {
    let key = key.into();
    let label = label.into();
    let fg = if active { c.accent_text } else { c.text };
    let mut item = el()
        .key(key)
        .role("button")
        .label(label.clone())
        .help(label.clone())
        .focusable(true)
        .w_full()
        .gap(if minimized { 0.0 } else { 10.0 })
        .px(10.0)
        .py(9.0)
        .radius(8.0)
        .fill(if active { c.accent } else { c.card })
        .border(1.0, if active { c.accent } else { c.border })
        .hover(if active {
            c.accent.alpha(0.88)
        } else {
            c.hover
        })
        .press(if active {
            c.accent.alpha(0.78)
        } else {
            c.press
        })
        .press_scale(0.98)
        .center_y();
    if minimized {
        item = item.center();
    }
    item.child(icon(glyph, 16.0).color(fg).a11y_hidden())
        .child(if minimized {
            el()
        } else {
            text(label)
                .font(TextStyle::new(12.5, 500.0))
                .color(fg)
                .grow(1.0)
                .min_w(0.0)
        })
        .on_press(move |s: &mut AppState| handler(s))
}

fn sidebar_item_tx(
    c: Colors,
    key: impl Into<String>,
    glyph: &'static Icon,
    label: impl Into<String>,
    minimized: bool,
    handler: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let label = label.into();
    let mut item = el()
        .key(key)
        .role("button")
        .label(label.clone())
        .help(label.clone())
        .focusable(true)
        .w_full()
        .gap(if minimized { 0.0 } else { 10.0 })
        .px(10.0)
        .py(9.0)
        .radius(8.0)
        .fill(c.card)
        .border(1.0, c.border)
        .hover(c.hover)
        .press(c.press)
        .press_scale(0.98)
        .center_y();
    if minimized {
        item = item.center();
    }
    item.child(icon(glyph, 16.0).color(c.text).a11y_hidden())
        .child(if minimized {
            el()
        } else {
            text(label)
                .font(TextStyle::new(12.5, 500.0))
                .color(c.text)
                .grow(1.0)
                .min_w(0.0)
        })
        .on_press(move |s: &mut AppState, tx: &mut Tx| handler(s, tx))
}

fn sidebar(c: Colors, s: &AppState) -> El {
    let minimized = s.settings.window_state.sidebar_minimized;
    let width = sidebar_width(s);
    col()
        .key("sidebar")
        .w(width)
        .min_w(width)
        .h_full()
        .padding(10.0)
        .gap(8.0)
        .radius(14.0)
        .fill(c.card)
        .border(1.0, c.border)
        // Primary navigation sits at the top of the sidebar.
        .child(
            col()
                .gap(4.0)
                .child(sidebar_item(
                    c,
                    "nav-library",
                    &ICON_LIBRARY,
                    "Library",
                    matches!(s.screen, Screen::Library),
                    minimized,
                    |s| s.navigate(Screen::Library),
                ))
                .child(sidebar_item(
                    c,
                    "nav-stats",
                    &ICON_STATS,
                    "Statistics",
                    matches!(s.screen, Screen::Stats),
                    minimized,
                    |s| s.navigate(Screen::Stats),
                ))
                .child(sidebar_item(
                    c,
                    "nav-settings",
                    &ICON_SETTINGS,
                    "Settings",
                    matches!(s.screen, Screen::Settings),
                    minimized,
                    |s| s.navigate(Screen::Settings),
                )),
        )
        .child(el().grow(1.0))
        // Add Course and the theme selector live at the bottom of the sidebar.
        .child(
            col()
                .gap(4.0)
                .child(sidebar_item_tx(
                    c,
                    "add-course",
                    &ICON_ADD,
                    "Add Course",
                    minimized,
                    |_, tx| {
                        let options = FileDialogOptions {
                            title: "Choose a course folder".to_string(),
                            ..Default::default()
                        };
                        tx.open_folder(options, |s: &mut AppState, result, _| match result {
                            Ok(Some(path)) => s.start_add_course(path),
                            Ok(None) => {}
                            Err(e) => s.toast_error(e.to_string()),
                        });
                    },
                ))
                .child(sidebar_item(
                    c,
                    "theme-cycle",
                    &ICON_THEME,
                    theme_label(s),
                    false,
                    minimized,
                    |s| {
                        let next = match s.settings.theme.as_str() {
                            "system" => "dark",
                            "dark" => "light",
                            _ => "system",
                        };
                        s.set_theme(next);
                    },
                )),
        )
        .child(sidebar_item(
            c,
            "sidebar-toggle",
            if minimized {
                &ICON_CHEVRON_RIGHT
            } else {
                &ICON_CHEVRON_LEFT
            },
            if minimized {
                "Expand sidebar"
            } else {
                "Minimize sidebar"
            },
            false,
            minimized,
            |s| s.toggle_sidebar(),
        ))
}

// --------------------------------------------------------------------------
// Library
// --------------------------------------------------------------------------

fn dashboard_metric(c: Colors, key: &str, label: &str, value: String, accent: Color) -> El {
    col()
        .key(key)
        .gap(4.0)
        .padding(12.0)
        .radius(10.0)
        .fill(c.card)
        .border(1.0, c.border)
        .motion(Spring::new(0.24, 0.0))
        .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
        .child(el().w(24.0).h(3.0).radius(2.0).fill(accent))
        .child(
            text(value)
                .font(TextStyle::new(21.0, 700.0))
                .color(c.text)
                .wrap(),
        )
        .child(muted_text(label, c.muted))
}

fn library_view(s: &AppState, c: Colors, window_width: f32) -> El {
    let mut content = col()
        .key("library")
        .w_full()
        .motion(Spring::new(0.28, 0.0))
        .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
        .grow(1.0)
        .min_h(0.0)
        .padding(16.0)
        .gap(18.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });

    let course_count = s.library.len();
    let video_count: usize = s.library.iter().map(|course| course.video_count).sum();
    let completed_count: usize = s.library.iter().map(|course| course.completed_count).sum();
    let watched_sec: f64 = s
        .library
        .iter()
        .map(|course| course.total_watched_sec)
        .sum();
    let overall_progress = if course_count == 0 {
        0
    } else {
        s.library
            .iter()
            .map(|course| course.progress_pct)
            .sum::<i64>()
            / course_count as i64
    };

    // Welcome hero; the five main actions live in the left sidebar.
    content = content.child(
        col()
            .key("dashboard-hero")
            .w_full()
            .padding(16.0)
            .gap(6.0)
            .radius(12.0)
            .fill(c.card)
            .border(1.0, c.border)
            .child(
                row()
                    .w_full()
                    .gap(12.0)
                    .center_y()
                    .child(
                        col()
                            .gap(3.0)
                            .grow(1.0)
                            .min_w(0.0)
                            .child(text("WELCOME BACK").font(type_::LABEL).color(c.accent))
                            .child(heading("Your learning dashboard", 22.0, c.text))
                            .child(muted_text(
                                "Pick up a course below or add a new one to get started.",
                                c.muted,
                            )),
                    )
                    .child(
                        col()
                            .w(180.0)
                            .gap(5.0)
                            .child(muted_text("Overall progress", c.muted))
                            .child(
                                row()
                                    .gap(8.0)
                                    .center_y()
                                    .child(progress_bar(c, 130.0, overall_progress, c.accent))
                                    .child(muted_text(format!("{overall_progress}%"), c.muted)),
                            ),
                    ),
            ),
    );
    content = content.child(
        col()
            .key("dashboard-overview")
            .w_full()
            .gap(8.0)
            .child(heading("Overview", 13.0, c.text))
            .child(responsive_grid(
                window_width,
                180.0,
                8.0,
                vec![
                    dashboard_metric(
                        c,
                        "dash-metric-courses",
                        "Courses",
                        format_integer_with_commas(course_count as i64),
                        c.accent,
                    ),
                    dashboard_metric(
                        c,
                        "dash-metric-videos",
                        "Videos",
                        format_integer_with_commas(video_count as i64),
                        c.accent,
                    ),
                    dashboard_metric(
                        c,
                        "dash-metric-completed",
                        "Completed",
                        format_integer_with_commas(completed_count as i64),
                        c.success,
                    ),
                    dashboard_metric(
                        c,
                        "dash-metric-watched",
                        "Time watched",
                        format_duration(watched_sec),
                        c.accent,
                    ),
                ],
            )),
    );

    if s.library.is_empty() {
        content = content.child(
            col()
                .key("library-empty")
                .w_full()
                .padding(20.0)
                .gap(6.0)
                .radius(10.0)
                .fill(c.card)
                .border(1.0, c.border)
                .center()
                .child(heading("No courses yet", 16.0, c.text))
                .child(label_text(
                    "Choose a folder that contains chapters and videos. Co Learn scans it automatically and keeps your progress, notes, and statistics on this computer.",
                    c.muted,
                )),
        );
        return content;
    }

    content = content.child(heading("Your courses", 14.0, c.text));
    let card_stagger = Stagger::new(0.045);
    let mut course_cards = Vec::new();
    for (index, course) in s.library.iter().enumerate() {
        let id = course.id;
        let title = course.title.clone();
        let meta = if course.video_count == 0 {
            "No videos".to_string()
        } else {
            format!(
                "{} video{} · {} completed · {} watched",
                format_integer_with_commas(course.video_count as i64),
                if course.video_count == 1 { "" } else { "s" },
                course.completed_count,
                format_duration(course.total_watched_sec)
            )
        };
        let time_line = match (course.total_duration_sec, course.remaining_sec) {
            (Some(total), Some(remaining)) => format!(
                "{} total · {} remaining",
                format_duration(total),
                format_duration(remaining)
            ),
            _ => format!(
                "{} tracked · {} unknown durations",
                format_duration(course.total_watched_sec),
                course.unknown_duration_count
            ),
        };
        let last = course
            .last_watched_video
            .as_ref()
            .map(|v| {
                format!(
                    "Last watched: {} at {}",
                    v.title,
                    format_clock(v.position_sec)
                )
            })
            .unwrap_or_else(|| "Not started".to_string());
        let mut card = col()
            .key(format!("course-card-{}", id))
            .motion(Spring::new(0.26, 0.0))
            .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()))
            .enter_delay(card_stagger.delay(index, s.library.len()))
            .radius(8.0)
            .fill(c.card)
            .border(1.0, c.border)
            .clip_rounded(8.0);
        if let Some(image) = s.course_banner(course) {
            card = card.child(
                el().key(format!("course-banner-{}", id))
                    .w_full()
                    .h(136.0)
                    .pixels_fit(image.pixels(), SurfaceFit::Fill),
            );
        }
        course_cards.push(
            card.child(
                col()
                    .w_full()
                    .padding(10.0)
                    .gap(3.0)
                    .child(
                        row()
                            .w_full()
                            .gap(6.0)
                            .center_y()
                            .child(
                                text(title)
                                    .font(TextStyle::new(14.5, 650.0))
                                    .color(c.text)
                                    .dir(Direction::Ltr)
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .wrap(),
                            )
                            .child(button(
                                c,
                                format!("course-open-{}", id),
                                "Open",
                                true,
                                move |s| s.open_course(id),
                            ))
                            .child(
                                el().key(format!("course-menu-{}", id))
                                    .role("button")
                                    .label("Course actions")
                                    .focusable(true)
                                    .px(6.0)
                                    .py(3.0)
                                    .radius(6.0)
                                    .fill(c.card)
                                    .border(1.0, c.border)
                                    .hover(c.hover)
                                    .press(c.press)
                                    .press_scale(0.95)
                                    .child(
                                        text("⋯").font(TextStyle::new(13.0, 600.0)).color(c.text),
                                    )
                                    .on_press(move |s: &mut AppState| s.toggle_library_menu(id)),
                            ),
                    )
                    .child(muted_text(meta, c.muted))
                    .child(muted_text(format!("{time_line} · {last}"), c.muted))
                    .child(
                        row()
                            .gap(6.0)
                            .center_y()
                            .child(progress_bar(c, 100.0, course.progress_pct, c.accent))
                            .child(muted_text(format!("{}%", course.progress_pct), c.muted)),
                    ),
            ),
        );
    }
    content = content.child(responsive_grid(window_width, 360.0, 8.0, course_cards));
    content
}

fn theme_label(s: &AppState) -> String {
    match s.settings.theme.as_str() {
        "dark" => "Theme: Dark".to_string(),
        "light" => "Theme: Light".to_string(),
        _ => "Theme: System".to_string(),
    }
}

// --------------------------------------------------------------------------
// Course page
// --------------------------------------------------------------------------

fn course_view(s: &AppState, c: Colors, window_width: f32) -> El {
    let Some(course) = &s.course else {
        return empty_state(c, "Course not loaded");
    };
    let course_id = course.id;
    let mut content = col()
        .key("course")
        .w_full()
        .motion(Spring::new(0.28, 0.0))
        .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
        .grow(1.0)
        .min_h(0.0)
        .padding(14.0)
        .gap(18.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    // The back button, title, description and stats share a single header card.
    let mut header_card = col()
        .key("course-header-card")
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .radius(12.0)
        .fill(c.card)
        .border(1.0, c.border)
        .child(
            row()
                .key("course-header")
                .w_full()
                .gap(8.0)
                .center_y()
                .child(button(c, "course-back", "← Library", false, |s| {
                    s.navigate(Screen::Library)
                }))
                .child(
                    col().grow(1.0).min_w(0.0).child(
                        text(course.title.clone())
                            .font(TextStyle::new(18.0, 650.0))
                            .color(c.text)
                            .dir(Direction::Ltr)
                            .wrap(),
                    ),
                )
                .child(button(
                    c,
                    "course-actions",
                    "Actions ▾",
                    false,
                    move |s| s.toggle_course_menu(),
                )),
        );
    if let Some(description) = course
        .description
        .as_deref()
        .filter(|d| !d.trim().is_empty())
    {
        header_card = header_card.child(muted_text(description.to_string(), c.muted));
    }

    let total_line = match (course.total_duration_sec, course.time_progress_pct) {
        (Some(total), Some(pct)) => {
            format!("{} total · {}% watched", format_duration(total), pct)
        }
        _ => format!(
            "{} known · {} unknown",
            format_duration(course.total_duration_sec.unwrap_or(0.0)),
            course.unknown_duration_count
        ),
    };
    let cards = row()
        .key("course-stats")
        .w_full()
        .gap(6.0)
        .child(course_stat(
            c,
            "Watched",
            format_duration(course.total_watched_sec),
        ))
        .child(course_stat(
            c,
            "Progress",
            format!("{}%", course.progress_pct),
        ))
        .child(course_stat(
            c,
            "Videos",
            format!("{} / {}", course.completed_count, course.video_count),
        ))
        .child(course_stat(c, "Course time", total_line));
    content = content.child(header_card.child(cards));

    let chapter_stagger = Stagger::new(0.035);
    let mut season_cards = Vec::new();
    for (chapter_index, chapter) in course.chapters.iter().enumerate() {
        let chapter_id = chapter.id;
        let selected = s.selected_chapter == Some(chapter_id);
        let (badge, clean_title) = chapter_label_parts(&chapter.title, chapter_index);
        let duration = format_duration(chapter.duration_sec as f64);
        let count = chapter.videos.len();
        let completed_count = chapter.videos.iter().filter(|v| v.completed).count();
        let chapter_pct = if count > 0 {
            ((completed_count as f64 / count as f64) * 100.0).round() as i64
        } else {
            0
        };
        season_cards.push(
            col()
                .key(format!("chapter-toggle-{}", chapter_id))
                .gap(6.0)
                .padding(10.0)
                .radius(10.0)
                .fill(if selected {
                    c.accent.alpha(0.12)
                } else {
                    c.card
                })
                .border(
                    if selected { 1.5 } else { 1.0 },
                    if selected { c.accent } else { c.border },
                )
                .motion(Spring::new(0.24, 0.0))
                .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()))
                .enter_delay(chapter_stagger.delay(chapter_index, course.chapters.len()))
                .hover(if selected {
                    c.accent.alpha(0.16)
                } else {
                    c.hover
                })
                .press(c.press)
                .press_scale(0.985)
                .role("button")
                .label(format!("Select season {}", clean_title))
                .focusable(true)
                .on_press(move |s: &mut AppState| s.select_chapter(chapter_id))
                .child(
                    row()
                        .w_full()
                        .gap(7.0)
                        .center_y()
                        .child(
                            el().min_w(30.0)
                                .h(24.0)
                                .px(6.0)
                                .radius(6.0)
                                .fill(if selected {
                                    c.accent
                                } else {
                                    c.accent.alpha(0.16)
                                })
                                .center()
                                .child(
                                    text(badge)
                                        .font(TextStyle::new(11.5, 700.0))
                                        .color(if selected { c.accent_text } else { c.accent }),
                                ),
                        )
                        .child(
                            text(clean_title)
                                .font(TextStyle::new(13.5, 600.0))
                                .color(c.text)
                                .dir(Direction::Ltr)
                                .grow(1.0)
                                .min_w(0.0)
                                .wrap(),
                        )
                        .child(
                            text(if selected { "●" } else { "›" })
                                .font(TextStyle::new(12.0, 600.0))
                                .color(if selected { c.accent } else { c.muted }),
                        ),
                )
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .child(progress_bar(
                            c,
                            80.0,
                            chapter_pct,
                            if chapter_pct >= 100 {
                                c.success
                            } else {
                                c.accent
                            },
                        ))
                        .child(muted_text(
                            format!("{completed_count}/{count} · {duration}"),
                            c.muted,
                        )),
                ),
        );
    }
    let mut seasons_col = col()
        .key("course-seasons")
        .w(244.0)
        .min_w(244.0)
        .gap(7.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(heading("Seasons", 13.0, c.text))
                .child(muted_text(
                    format!(
                        "{} season{}",
                        course.chapters.len(),
                        if course.chapters.len() == 1 { "" } else { "s" }
                    ),
                    c.muted,
                )),
        );
    if season_cards.is_empty() {
        seasons_col = seasons_col.child(muted_text("No seasons found", c.muted));
    }
    for card in season_cards {
        seasons_col = seasons_col.child(card);
    }
    let mut videos_col = col().key("course-videos").grow(1.0).min_w(0.0).gap(8.0);

    if let Some(selected_id) = s.selected_chapter
        && let Some((selected_index, chapter)) = course
            .chapters
            .iter()
            .enumerate()
            .find(|(_, chapter)| chapter.id == selected_id)
    {
        let (badge, clean_title) = chapter_label_parts(&chapter.title, selected_index);
        let duration = format_duration(chapter.duration_sec as f64);
        let count = chapter.videos.len();
        let completed_count = chapter.videos.iter().filter(|v| v.completed).count();
        let mut video_cards = Vec::new();
        let video_stagger = Stagger::new(0.02);
        for (video_index, video) in chapter.videos.iter().enumerate() {
            let id = video.id;
            let title = video.title.clone();
            let duration = video
                .duration_sec
                .filter(|d| *d > 0.0)
                .map(format_duration)
                .unwrap_or_else(|| "—".to_string());
            let pct = match video.duration_sec.filter(|d| *d > 0.0) {
                Some(d) => ((video.watched_sec / d) * 100.0).clamp(0.0, 100.0).round() as i64,
                None => 0,
            };
            let completed = video.completed;
            let watched = completed || video.watched_sec > 0.5 || video.last_position_sec > 0.5;
            let tick_color = if completed {
                c.success
            } else if watched {
                c.accent
            } else {
                c.muted.alpha(0.55)
            };
            let tick_bg = if completed {
                c.success.alpha(0.18)
            } else if watched {
                c.accent.alpha(0.15)
            } else {
                c.track
            };
            let tick_border = if completed {
                c.success.alpha(0.55)
            } else if watched {
                c.accent.alpha(0.45)
            } else {
                c.border
            };
            let tick_hover = if completed {
                c.success.alpha(0.28)
            } else if watched {
                c.accent.alpha(0.25)
            } else {
                c.hover
            };
            let tick_label = if completed {
                "Completed — click to mark as not completed"
            } else if watched {
                "In progress — click to mark as completed"
            } else {
                "Not started — click to mark as completed"
            };
            let resource_kinds = video.resource_kinds.clone();
            let mut bottom = row()
                .w_full()
                .gap(5.0)
                .center_y()
                .child(progress_bar(
                    c,
                    58.0,
                    pct,
                    if completed { c.success } else { c.accent },
                ))
                .child(muted_text(format!("{pct}%"), c.muted))
                .child(el().grow(1.0));
            for kind in resource_kinds {
                bottom = bottom.child(
                    el().px(4.0).py(1.0).radius(3.0).fill(c.track).child(
                        text(kind_short(&kind))
                            .font(TextStyle::new(9.5, 600.0))
                            .color(c.muted),
                    ),
                );
            }
            video_cards.push(
                col()
                    .key(format!("video-row-{}", id))
                    .gap(5.0)
                    .padding(8.0)
                    .radius(8.0)
                    .fill(c.bg.alpha(0.38))
                    .border(1.0, c.border)
                    .motion(Spring::new(0.22, 0.0))
                    .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
                    .enter_delay(video_stagger.delay(video_index, chapter.videos.len()))
                    .child(
                        row()
                            .w_full()
                            .gap(6.0)
                            .center_y()
                            .child(
                                el().key(format!("video-complete-{}", id))
                                    .role("button")
                                    .label(tick_label)
                                    .help(tick_label)
                                    .focusable(true)
                                    .size(22.0, 22.0)
                                    .center()
                                    .radius(11.0)
                                    .fill(tick_bg)
                                    .border(1.0, tick_border)
                                    .hover(tick_hover)
                                    .press(c.press)
                                    .press_scale(0.94)
                                    .child(
                                        icon(&ICON_CHECK_CIRCLE, 13.0)
                                            .key(format!("video-tick-{}", id))
                                            .color(tick_color)
                                            .a11y_hidden(),
                                    )
                                    .on_press(move |s: &mut AppState| s.toggle_complete(id)),
                            )
                            .child(
                                el().key(format!("video-open-{}", id))
                                    .role("button")
                                    .label(format!("Open {}", title))
                                    .focusable(true)
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .px(3.0)
                                    .py(2.0)
                                    .radius(4.0)
                                    .hover(c.hover)
                                    .press(c.press)
                                    .child(
                                        text(title)
                                            .font(TextStyle::new(12.5, 500.0))
                                            .color(c.text)
                                            .dir(Direction::Ltr)
                                            .wrap(),
                                    )
                                    .on_press(move |s: &mut AppState| s.open_video(id)),
                            )
                            .child(muted_text(duration, c.muted)),
                    )
                    .child(bottom),
            );
        }
        videos_col = videos_col.child(
            col()
                .key("selected-season")
                .w_full()
                .gap(8.0)
                .padding(10.0)
                .radius(10.0)
                .fill(c.card)
                .border(1.0, c.border)
                .motion(Spring::new(0.26, 0.0))
                .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
                .child(
                    row()
                        .w_full()
                        .gap(7.0)
                        .center_y()
                        .child(
                            el().min_w(30.0)
                                .h(24.0)
                                .px(6.0)
                                .radius(6.0)
                                .fill(c.accent.alpha(0.16))
                                .center()
                                .child(
                                    text(badge)
                                        .font(TextStyle::new(11.5, 700.0))
                                        .color(c.accent),
                                ),
                        )
                        .child(
                            text(clean_title)
                                .font(TextStyle::new(14.0, 650.0))
                                .color(c.text)
                                .dir(Direction::Ltr)
                                .grow(1.0)
                                .min_w(0.0)
                                .wrap(),
                        )
                        .child(muted_text(
                            format!("{completed_count}/{count} videos · {duration}"),
                            c.muted,
                        )),
                )
                .child(responsive_grid(
                    (window_width - 256.0).max(280.0),
                    290.0,
                    7.0,
                    video_cards,
                )),
        );
    } else {
        videos_col = videos_col.child(empty_state(c, "Select a season to see its videos"));
    }
    content = content.child(
        row()
            .key("course-body")
            .w_full()
            .gap(12.0)
            .child(seasons_col)
            .child(videos_col),
    );
    let _ = course_id;
    content
}

fn stat_card(c: Colors, title: &'static str, value: String) -> El {
    col()
        .key(format!("stat-{}", title.to_lowercase().replace(' ', "-")))
        .motion(Spring::new(0.24, 0.0))
        .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
        .w(170.0)
        .padding(10.0)
        .gap(2.0)
        .radius(8.0)
        .fill(c.card)
        .border(1.0, c.border)
        .child(text(title).font(type_::LABEL).color(c.muted))
        .child(
            text(value)
                .font(TextStyle::new(15.0, 650.0))
                .color(c.text)
                .wrap(),
        )
}

// Full-width stat element used inside the single course header card. It has a
// subtle inset surface instead of its own border so the header reads as one card.
fn course_stat(c: Colors, title: &'static str, value: String) -> El {
    col()
        .key(format!("stat-{}", title.to_lowercase().replace(' ', "-")))
        .motion(Spring::new(0.24, 0.0))
        .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
        .grow(1.0)
        .min_w(0.0)
        .padding(10.0)
        .gap(2.0)
        .radius(8.0)
        .fill(c.bg.alpha(0.45))
        .child(text(title).font(type_::LABEL).color(c.muted))
        .child(
            text(value)
                .font(TextStyle::new(15.0, 650.0))
                .color(c.text)
                .wrap(),
        )
}

fn empty_state(c: Colors, message: &str) -> El {
    col()
        .key("empty")
        .w_full()
        .h_full()
        .center()
        .fill(c.bg)
        .child(heading(message.to_string(), 16.0, c.muted))
}

// --------------------------------------------------------------------------
// Player
// --------------------------------------------------------------------------

static ICON_LIBRARY: Icon = Icon {
    name: "co-library",
    view: 24.0,
    body: r#"<path d="M4 4h6v16H6a2 2 0 0 1-2-2V4Zm8 0h8v14a2 2 0 0 1-2 2h-6V4Z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/>"#,
};
static ICON_STATS: Icon = Icon {
    name: "co-stats",
    view: 24.0,
    body: r#"<path d="M4 20V11m6 9V5m6 15v-7m-14 7h20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
static ICON_SETTINGS: Icon = Icon {
    name: "co-settings",
    view: 24.0,
    body: r#"<circle cx="12" cy="12" r="3" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M12 2v3m0 14v3M4.2 4.2l2.1 2.1m11.4 11.4 2.1 2.1M2 12h3m14 0h3M4.2 19.8l2.1-2.1M17.7 6.3l2.1-2.1" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"#,
};
static ICON_ADD: Icon = Icon {
    name: "co-add",
    view: 24.0,
    body: r#"<path d="M12 5v14M5 12h14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
static ICON_THEME: Icon = Icon {
    name: "co-theme",
    view: 24.0,
    body: r#"<circle cx="12" cy="12" r="4" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M12 2v2m0 16v2M4.9 4.9l1.4 1.4m11.4 11.4 1.4 1.4M2 12h2m16 0h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"#,
};
static ICON_CHEVRON_LEFT: Icon = Icon {
    name: "co-chevron-left",
    view: 24.0,
    body: r#"<path d="M15 18l-6-6 6-6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
static ICON_CHEVRON_RIGHT: Icon = Icon {
    name: "co-chevron-right",
    view: 24.0,
    body: r#"<path d="M9 18l6-6-6-6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
static ICON_ARROW_LEFT: Icon = Icon {
    name: "co-arrow-left",
    view: 24.0,
    body: r#"<path d="M19 12H5M11 18l-6-6 6-6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
static ICON_PLAY: Icon = Icon {
    name: "co-play",
    view: 24.0,
    body: r#"<path d="M8 5.5v13a1 1 0 0 0 1.5.86l10-6.5a1 1 0 0 0 0-1.72l-10-6.5A1 1 0 0 0 8 5.5Z" fill="currentColor"/>"#,
};
static ICON_PAUSE: Icon = Icon {
    name: "co-pause",
    view: 24.0,
    body: r#"<rect x="6" y="5" width="4" height="14" rx="1.2" fill="currentColor"/><rect x="14" y="5" width="4" height="14" rx="1.2" fill="currentColor"/>"#,
};
static ICON_REWIND: Icon = Icon {
    name: "co-rewind",
    view: 24.0,
    body: r#"<path d="M11 18V6l-8 6 8 6Z" fill="currentColor"/><path d="M20 18V6l-8 6 8 6Z" fill="currentColor"/>"#,
};
static ICON_FORWARD: Icon = Icon {
    name: "co-forward",
    view: 24.0,
    body: r#"<path d="M13 18V6l8 6-8 6Z" fill="currentColor"/><path d="M4 18V6l8 6-8 6Z" fill="currentColor"/>"#,
};
static ICON_CHECK_CIRCLE: Icon = Icon {
    name: "co-check-circle",
    view: 24.0,
    body: r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2"/><path d="m8.3 12.4 2.5 2.5 4.9-5.6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
static ICON_NOTES: Icon = Icon {
    name: "co-notes",
    view: 24.0,
    body: r#"<path d="M6 3h12a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z" fill="none" stroke="currentColor" stroke-width="2"/><path d="M8 8h8M8 12h8M8 16h5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
static ICON_NOTE_ADD: Icon = Icon {
    name: "co-note-add",
    view: 24.0,
    body: r#"<path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/><path d="M18 2v6M15 5h6M8 13h8M8 17h5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
static ICON_FILE: Icon = Icon {
    name: "co-file",
    view: 24.0,
    body: r#"<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/><path d="M14 2v6h6M8 13h8M8 17h8" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
static ICON_INFO: Icon = Icon {
    name: "co-info",
    view: 24.0,
    body: r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2"/><path d="M12 11v5M12 7.5h.01" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
static ICON_FOCUS: Icon = Icon {
    name: "co-focus",
    view: 24.0,
    body: r#"<path d="M8 3H5a2 2 0 0 0-2 2v3M16 3h3a2 2 0 0 1 2 2v3M8 21H5a2 2 0 0 1-2-2v-3M16 21h3a2 2 0 0 0 2-2v-3" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
static ICON_FULLSCREEN: Icon = Icon {
    name: "co-fullscreen",
    view: 24.0,
    body: r#"<path d="M8 3H3v5M16 3h5v5M8 21H3v-5M16 21h5v-5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
static ICON_VOLUME: Icon = Icon {
    name: "co-volume",
    view: 24.0,
    body: r#"<path d="M11 5 6 9H3v6h3l5 4V5Z" fill="currentColor"/><path d="M15.5 8.5a5 5 0 0 1 0 7M18.5 6a9 9 0 0 1 0 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
static ICON_VOLUME_OFF: Icon = Icon {
    name: "co-volume-off",
    view: 24.0,
    body: r#"<path d="M11 5 6 9H3v6h3l5 4V5Z" fill="currentColor"/><path d="m16 9 5 6M21 9l-5 6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
static ICON_SPEED: Icon = Icon {
    name: "co-speed",
    view: 24.0,
    body: r#"<path d="M4.5 18a9 9 0 1 1 15 0" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/><path d="m12 14 4-4" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/><circle cx="12" cy="14" r="1.6" fill="currentColor"/>"#,
};
static ICON_CLOSE: Icon = Icon {
    name: "co-close",
    view: 24.0,
    body: r#"<path d="M6 6l12 12M18 6 6 18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

fn video_icon_button(
    c: Colors,
    key: impl Into<String>,
    icon_def: &'static Icon,
    label: impl Into<String>,
    active: bool,
    primary: bool,
    handler: impl Fn(&mut AppState) + 'static,
) -> El {
    let key = key.into();
    let label = label.into();
    let size = if primary { 42.0 } else { 34.0 };
    let icon_size = if primary { 19.0 } else { 17.0 };
    let bg = if primary || active {
        c.accent
    } else {
        Color::BLACK.alpha(0.42)
    };
    let fg = if primary || active {
        c.accent_text
    } else {
        Color::WHITE
    };
    let hover = if primary || active {
        c.accent.alpha(0.88)
    } else {
        Color::BLACK.alpha(0.64)
    };
    let press = if primary || active {
        c.accent.alpha(0.76)
    } else {
        Color::BLACK.alpha(0.78)
    };
    el().key(key)
        .role("button")
        .label(label.clone())
        .help(label)
        .focusable(true)
        .size(size, size)
        .center()
        .radius(size / 2.0)
        .fill(bg)
        .hover(hover)
        .press(press)
        .press_scale(0.94)
        .child(icon(icon_def, icon_size).color(fg).a11y_hidden())
        .on_press(move |s: &mut AppState| handler(s))
}

fn video_icon_button_tx(
    c: Colors,
    key: impl Into<String>,
    icon_def: &'static Icon,
    label: impl Into<String>,
    active: bool,
    primary: bool,
    handler: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let label = label.into();
    let size = if primary { 42.0 } else { 34.0 };
    let icon_size = if primary { 19.0 } else { 17.0 };
    let bg = if primary || active {
        c.accent
    } else {
        Color::BLACK.alpha(0.42)
    };
    let fg = if primary || active {
        c.accent_text
    } else {
        Color::WHITE
    };
    el().key(key)
        .role("button")
        .label(label.clone())
        .help(label)
        .focusable(true)
        .size(size, size)
        .center()
        .radius(size / 2.0)
        .fill(bg)
        .hover(if primary || active {
            c.accent.alpha(0.88)
        } else {
            Color::BLACK.alpha(0.64)
        })
        .press(if primary || active {
            c.accent.alpha(0.76)
        } else {
            Color::BLACK.alpha(0.78)
        })
        .press_scale(0.94)
        .child(icon(icon_def, icon_size).color(fg).a11y_hidden())
        .on_press(move |s: &mut AppState, tx: &mut Tx| handler(s, tx))
}

fn panel_icon_button(
    c: Colors,
    key: impl Into<String>,
    icon_def: &'static Icon,
    label: impl Into<String>,
    active: bool,
    handler: impl Fn(&mut AppState) + 'static,
) -> El {
    let key = key.into();
    let label = label.into();
    let fg = if active { c.accent_text } else { c.text };
    el().key(key)
        .role("button")
        .label(label.clone())
        .help(label)
        .focusable(true)
        .size(30.0, 30.0)
        .center()
        .radius(8.0)
        .fill(if active { c.accent } else { c.bg })
        .hover(if active {
            c.accent.alpha(0.88)
        } else {
            c.hover
        })
        .press(if active {
            c.accent.alpha(0.76)
        } else {
            c.press
        })
        .press_scale(0.94)
        .child(icon(icon_def, 15.0).color(fg).a11y_hidden())
        .on_press(move |s: &mut AppState| handler(s))
}

fn player_speed_button(rate: f32) -> El {
    let label = format!("Playback speed {}x", rate);
    el().key("speed")
        .role("button")
        .label(label.clone())
        .help(format!("{label} — click to change"))
        .focusable(true)
        .h(34.0)
        .px(10.0)
        .gap(5.0)
        .center_y()
        .radius(17.0)
        .fill(Color::BLACK.alpha(0.42))
        .hover(Color::BLACK.alpha(0.64))
        .press(Color::BLACK.alpha(0.78))
        .press_scale(0.95)
        .child(icon(&ICON_SPEED, 16.0).color(Color::WHITE).a11y_hidden())
        .child(
            text(format!("{rate}x"))
                .font(TextStyle::new(11.5, 600.0))
                .color(Color::WHITE),
        )
        .on_press(|s: &mut AppState| s.cycle_speed())
}

fn seek_slider(c: Colors, time: f64, total: f64, pct: i64, width: f32) -> El {
    let width = width.max(120.0);
    let progress = (pct.clamp(0, 100) as f32) / 100.0;
    let fill_width = (progress * width).max(if pct > 0 { 4.0 } else { 0.0 });
    let knob_x = (progress * (width - 12.0)).clamp(0.0, (width - 12.0).max(0.0));
    el().key("seek")
        .role("slider")
        .label("Playback position")
        .range_value(time, 0.0, total.max(0.001))
        .a11y_value(format!("{} / {}", format_clock(time), format_clock(total)))
        .w(width)
        .h(18.0)
        .radius(9.0)
        .fill(Color::WHITE.alpha(0.22))
        .on_set_value(|s: &mut AppState, value, _| s.seek_to(value))
        .on_drag(move |s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
            let travel = (width - 12.0).max(1.0);
            let fraction = ((d.x - 6.0) / travel).clamp(0.0, 1.0) as f64;
            match d.phase {
                rune::Phase::Down | rune::Phase::Move => {
                    s.seek_fraction(fraction, false);
                    tx.instant();
                }
                rune::Phase::Up => {
                    if !d.cancelled() {
                        s.seek_fraction(fraction, true);
                    }
                }
            }
        })
        .child(
            el().h(18.0)
                .radius(9.0)
                .fill(c.accent)
                .w(fill_width.max(2.0)),
        )
        .child(
            el().size(12.0, 12.0)
                .radius(6.0)
                .fill(Color::WHITE)
                .absolute(knob_x, 3.0)
                .a11y_hidden(),
        )
}

fn volume_slider(c: Colors, volume: f32, width: f32) -> El {
    let width = width.max(60.0);
    let clamped = volume.clamp(0.0, 1.0);
    let fill_width = (clamped * width).max(if clamped > 0.0 { 3.0 } else { 0.0 });
    el().key("volume-slider")
        .role("slider")
        .label("Volume")
        .range_value(clamped as f64, 0.0, 1.0)
        .a11y_value(format!("{}%", (clamped * 100.0).round() as i32))
        .w(width)
        .h(16.0)
        .radius(8.0)
        .fill(Color::WHITE.alpha(0.22))
        .on_set_value(|s: &mut AppState, value, _| s.set_volume(value as f32))
        .on_drag(move |s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
            let travel = (width - 8.0).max(1.0);
            let fraction = ((d.x - 4.0) / travel).clamp(0.0, 1.0);
            match d.phase {
                rune::Phase::Down | rune::Phase::Move => {
                    s.set_volume(fraction);
                    tx.instant();
                }
                rune::Phase::Up => {
                    if !d.cancelled() {
                        s.set_volume(fraction);
                    }
                }
            }
        })
        .child(
            el().h(16.0)
                .radius(8.0)
                .fill(c.accent)
                .w(fill_width.max(2.0)),
        )
}

fn up_next_card(s: &AppState, c: Colors, window_width: f32) -> Option<El> {
    use crate::app::NEXT_VIDEO_COUNTDOWN_SECS;
    let up = s.up_next.as_ref()?;
    let width = 360.0_f32.min((window_width - 40.0).max(240.0));
    let total = NEXT_VIDEO_COUNTDOWN_SECS as f32;
    let elapsed = (total - up.seconds_left as f32).clamp(0.0, total);
    let pct = if total > 0.0 {
        ((elapsed / total) * 100.0).round() as i64
    } else {
        0
    };
    let seconds = up.seconds_left.max(1);
    let countdown = if seconds == 1 {
        "Playing in 1 second".to_string()
    } else {
        format!("Playing in {seconds} seconds")
    };
    Some(
        col()
            .key("up-next-card")
            .w(width)
            .gap(7.0)
            .padding(12.0)
            .radius(12.0)
            .fill(Color::BLACK.alpha(0.74))
            .border(1.0, Color::WHITE.alpha(0.16))
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(
                        text("Up next")
                            .font(TextStyle::new(11.5, 650.0))
                            .color(Color::WHITE.alpha(0.72))
                            .grow(1.0),
                    )
                    .child(
                        el().key("up-next-play")
                            .role("button")
                            .label("Play next video now")
                            .focusable(true)
                            .px(9.0)
                            .py(5.0)
                            .radius(7.0)
                            .fill(c.accent)
                            .hover(c.accent.alpha(0.88))
                            .press(c.accent.alpha(0.74))
                            .press_scale(0.96)
                            .child(
                                text("Play now")
                                    .font(TextStyle::new(12.0, 600.0))
                                    .color(c.accent_text),
                            )
                            .on_press(|s: &mut AppState| s.play_next_video_now()),
                    ),
            )
            .child(
                text(up.title.clone())
                    .font(TextStyle::new(14.0, 650.0))
                    .color(Color::WHITE)
                    .dir(Direction::Ltr)
                    .wrap(),
            )
            .child(
                text(countdown)
                    .font(TextStyle::new(11.5, 500.0))
                    .color(Color::WHITE.alpha(0.72)),
            )
            .child(progress_bar(c, width - 24.0, pct, c.accent)),
    )
}

fn player_view(s: &AppState, c: Colors, dark: bool, window_width: f32) -> El {
    let Some(detail) = &s.video_detail else {
        return empty_state(c, "No video selected");
    };
    let video_id = detail.video.id;
    let completed = detail.video.completed;
    let title = detail.video.title.clone();
    let kit = Kit::neutral(dark);
    let (playing, time, duration, rate) = s
        .player
        .as_ref()
        .map(|p| {
            (
                p.is_playing(),
                p.time(),
                p.duration().filter(|d| *d > 0.0),
                p.rate(),
            )
        })
        .unwrap_or((false, 0.0, detail.video.duration_sec, 1.0));
    let muted = s.player.as_ref().map(|p| p.muted()).unwrap_or(false);
    let volume = s.player.as_ref().map(|p| p.volume()).unwrap_or(1.0);
    let total = duration.unwrap_or(detail.video.duration_sec.unwrap_or(0.0));
    let pct = if total > 0.0 {
        ((time / total) * 100.0).clamp(0.0, 100.0) as i64
    } else {
        0
    };

    let mut root = col().key("player").w_full().h_full().fill(Color::BLACK);

    let mut stage = el().key("video-wrap").w_full().h_full().fill(Color::BLACK);
    if let Some(player) = &s.player {
        stage = stage.child(
            el().key("video-surface")
                .w_full()
                .h_full()
                .video(player, SurfaceFit::Fit),
        );
    } else {
        stage = stage.child(
            col()
                .w_full()
                .h_full()
                .center()
                .child(text("No video loaded").color(Color::WHITE)),
        );
    }
    root = root.child(stage);

    let subtitle = if !s.subtitle_text.is_empty() {
        Some(
            col()
                .key("subtitle-overlay")
                .px(12.0)
                .py(6.0)
                .radius(8.0)
                .fill(Color::BLACK.alpha(0.68))
                .max_w_frac(0.72)
                .child(
                    text(s.subtitle_text.clone())
                        .font(TextStyle::new(19.0, 560.0))
                        .color(Color::WHITE)
                        .wrap(),
                ),
        )
    } else {
        None
    };

    if s.focus_mode {
        let card = up_next_card(s, c, window_width);
        if card.is_some() || subtitle.is_some() {
            let mut focus = col()
                .key("player-focus-subtitles")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .justify_end()
                .items_center()
                .gap(10.0)
                .padding(28.0);
            if let Some(card) = card {
                focus = focus.child(card);
            }
            if let Some(sub) = subtitle {
                focus = focus.child(sub);
            }
            root = root.child(focus);
        }
    } else {
        let top_bar = row()
            .key("player-top")
            .w_full()
            .gap(8.0)
            .center_y()
            .child(video_icon_button(
                c,
                "player-back",
                &ICON_ARROW_LEFT,
                "Back",
                false,
                false,
                |s| s.leave_player(),
            ))
            .child(
                row()
                    .key("player-title-chip")
                    .px(10.0)
                    .py(5.0)
                    .radius(10.0)
                    .fill(Color::BLACK.alpha(0.42))
                    .max_w_frac(0.42)
                    .shrink()
                    .child(
                        text(title)
                            .font(TextStyle::new(14.5, 650.0))
                            .color(Color::WHITE)
                            .dir(Direction::Ltr)
                            .wrap(),
                    ),
            )
            .child(el().grow(1.0))
            .child(
                row()
                    .gap(5.0)
                    .center_y()
                    .child(video_icon_button(
                        c,
                        "player-complete",
                        &ICON_CHECK_CIRCLE,
                        if completed {
                            "Completed — click to mark as not completed"
                        } else {
                            "Mark as completed"
                        },
                        completed,
                        false,
                        move |s| s.toggle_complete(video_id),
                    ))
                    .child(video_icon_button(
                        c,
                        "player-notes",
                        &ICON_NOTES,
                        "Notes",
                        s.player_drawer_open && s.player_tab == PlayerTab::Notes,
                        false,
                        |s| s.toggle_player_drawer(PlayerTab::Notes),
                    ))
                    .child(video_icon_button(
                        c,
                        "add-note",
                        &ICON_NOTE_ADD,
                        "Add note",
                        false,
                        false,
                        |s| s.open_new_note_drawer(),
                    ))
                    .child(video_icon_button(
                        c,
                        "player-resources",
                        &ICON_FILE,
                        "Resources",
                        s.player_drawer_open && s.player_tab == PlayerTab::Resources,
                        false,
                        |s| s.toggle_player_drawer(PlayerTab::Resources),
                    ))
                    .child(video_icon_button(
                        c,
                        "player-info",
                        &ICON_INFO,
                        "Info",
                        s.player_drawer_open && s.player_tab == PlayerTab::Info,
                        false,
                        |s| s.toggle_player_drawer(PlayerTab::Info),
                    ))
                    .child(video_icon_button(
                        c,
                        "focus-mode",
                        &ICON_FOCUS,
                        if s.focus_mode {
                            "Exit focus mode"
                        } else {
                            "Focus mode"
                        },
                        s.focus_mode,
                        false,
                        |s| {
                            s.focus_mode = !s.focus_mode;
                            if s.focus_mode {
                                s.player_drawer_open = false;
                            }
                        },
                    )),
            );

        let slider_width = (window_width - 178.0).max(140.0);
        let controls_bar = col()
            .key("player-controls")
            .w_full()
            .gap(7.0)
            .padding(10.0)
            .radius(14.0)
            .fill(Color::BLACK.alpha(0.55))
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .center_y()
                    .child(
                        text(format_clock(time))
                            .font(TextStyle::new(12.5, 550.0))
                            .color(Color::WHITE),
                    )
                    .child(seek_slider(c, time, total, pct, slider_width))
                    .child(
                        text(if total > 0.0 {
                            format_clock(total)
                        } else {
                            "--:--".into()
                        })
                        .font(TextStyle::new(12.5, 550.0))
                        .color(Color::WHITE.alpha(0.65)),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(video_icon_button(
                        c,
                        "play-pause",
                        if playing { &ICON_PAUSE } else { &ICON_PLAY },
                        if playing { "Pause" } else { "Play" },
                        false,
                        true,
                        |s| s.toggle_play(),
                    ))
                    .child(video_icon_button(
                        c,
                        "seek-back",
                        &ICON_REWIND,
                        "Back 5 seconds",
                        false,
                        false,
                        |s| s.seek_by(-5.0),
                    ))
                    .child(video_icon_button(
                        c,
                        "seek-forward",
                        &ICON_FORWARD,
                        "Forward 5 seconds",
                        false,
                        false,
                        |s| s.seek_by(5.0),
                    ))
                    .child(el().grow(1.0))
                    .child(video_icon_button(
                        c,
                        "mute",
                        if muted {
                            &ICON_VOLUME_OFF
                        } else {
                            &ICON_VOLUME
                        },
                        if muted { "Unmute" } else { "Mute" },
                        muted,
                        false,
                        |s| s.toggle_mute(),
                    ))
                    .child(volume_slider(c, volume, 96.0))
                    .child(player_speed_button(rate))
                    .child(video_icon_button_tx(
                        c,
                        "fullscreen",
                        &ICON_FULLSCREEN,
                        "Fullscreen",
                        false,
                        false,
                        |_, tx| tx.toggle_full_screen(),
                    )),
            );

        let show_chrome = s.player_chrome_visible || s.player_drawer_open;
        if show_chrome {
            let mut bottom_section = col().w_full().gap(10.0).items_center();
            if let Some(sub) = subtitle {
                bottom_section = bottom_section.child(sub);
            }
            bottom_section = bottom_section.child(controls_bar);

            let mut overlay = col()
                .key("player-overlay")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .justify_between()
                .px(14.0)
                .py(12.0)
                .child(top_bar);
            if let Some(card) = up_next_card(s, c, window_width) {
                overlay = overlay.child(row().w_full().justify_end().child(card));
            }
            overlay = overlay.child(bottom_section);
            root = root.child(overlay);
        } else if let Some(sub) = subtitle {
            root = root.child(
                col()
                    .key("player-idle-subtitles")
                    .absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .justify_end()
                    .items_center()
                    .padding(24.0)
                    .child(sub),
            );
        }
    }

    if s.player_drawer_open && !s.focus_mode {
        let drawer_width = 380.0_f32.min((window_width - 80.0).max(300.0));
        let side_body = match s.player_tab {
            PlayerTab::Notes => notes_tab(s, c, &kit, time, playing),
            PlayerTab::Resources => resources_tab(s, c),
            PlayerTab::Info => info_tab(s, c, detail, time, total),
        };
        let drawer = col()
            .key("player-side")
            .w(drawer_width)
            .h_full()
            .min_h(0.0)
            .gap(8.0)
            .padding(12.0)
            .fill(c.card)
            .border(1.0, c.border)
            .motion(Spring::new(0.26, 0.0))
            .transition(Transition::offset(36.0, 0.0).combined(Transition::opacity()))
            .child(
                row()
                    .w_full()
                    .gap(5.0)
                    .center_y()
                    .child(
                        heading(
                            match s.player_tab {
                                PlayerTab::Notes => "Notes & bookmarks",
                                PlayerTab::Resources => "Resources",
                                PlayerTab::Info => "Video info",
                            },
                            14.0,
                            c.text,
                        )
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                    )
                    .child(panel_icon_button(
                        c,
                        "drawer-tab-notes",
                        &ICON_NOTES,
                        "Notes",
                        s.player_tab == PlayerTab::Notes,
                        |s| s.player_tab = PlayerTab::Notes,
                    ))
                    .child(panel_icon_button(
                        c,
                        "drawer-tab-resources",
                        &ICON_FILE,
                        "Resources",
                        s.player_tab == PlayerTab::Resources,
                        |s| s.player_tab = PlayerTab::Resources,
                    ))
                    .child(panel_icon_button(
                        c,
                        "drawer-tab-info",
                        &ICON_INFO,
                        "Info",
                        s.player_tab == PlayerTab::Info,
                        |s| s.player_tab = PlayerTab::Info,
                    ))
                    .child(panel_icon_button(
                        c,
                        "player-drawer-close",
                        &ICON_CLOSE,
                        "Close panel",
                        false,
                        |s| s.player_drawer_open = false,
                    )),
            )
            .child(
                el().key("player-side-body")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .child(side_body),
            );
        root = root.child(
            row()
                .key("player-drawer-layer")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .child(
                    el().key("player-drawer-scrim")
                        .grow(1.0)
                        .h_full()
                        .fill(Color::BLACK.alpha(0.32))
                        .on_press(|s: &mut AppState| s.player_drawer_open = false),
                )
                .child(drawer),
        );
    }

    root = root
        .on_pointer_move_local(|s: &mut AppState, _p: PointerEvent, _tx: &mut Tx| {
            s.player_pointer_activity();
        })
        .on_hover_change(|s: &mut AppState, inside, _tx: &mut Tx| {
            s.player_hover_changed(inside);
        })
        .on_key_preview(|s: &mut AppState, ev: &KeyEvent, _tx: &mut Tx| {
            if s.note_edit.focused || s.note_title.focused {
                return false;
            }
            match &ev.key {
                Key::Text(t) if t.as_str() == " " => {
                    s.toggle_play();
                    true
                }
                _ => false,
            }
        });
    root
}

fn notes_tab(s: &AppState, c: Colors, kit: &Kit, time: f64, _playing: bool) -> El {
    let mut pane = col()
        .key("notes-tab")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(6.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    let add_label = format!("Add Note at {}", format_clock(time));
    pane = pane.child(row().gap(6.0).center_y().child(button(
        c,
        "add-note",
        add_label,
        true,
        |s| s.new_note(),
    )));

    let editing =
        s.note_editing_id.is_some() || s.note_capture_time.is_some() || s.note_edit.focused;
    if editing {
        let editor = col()
            .key("note-editor")
            .w_full()
            .gap(4.0)
            .padding(8.0)
            .radius(7.0)
            .fill(c.bg)
            .border(1.0, c.border);
        let stamp = s
            .note_capture_time
            .map(format_clock)
            .unwrap_or_else(|| format_clock(time));
        let toolbar = row()
            .gap(4.0)
            .center_y()
            .child(muted_text(format!("at {stamp}"), c.muted))
            .child(el().grow(1.0))
            .child(tiny_button(c, "note-bold", "B", |s| {
                s.note_edit.toggle_mark(Mark::Bold)
            }))
            .child(tiny_button(c, "note-italic", "I", |s| {
                s.note_edit.toggle_mark(Mark::Italic)
            }))
            .child(tiny_button(c, "note-underline", "U", |s| {
                s.note_edit.toggle_mark(Mark::Underline)
            }))
            .child(tiny_button(c, "note-strike", "S", |s| {
                s.note_edit.toggle_mark(Mark::Strike)
            }))
            .child(tiny_button(c, "note-code", "<>", |s| {
                s.note_edit.toggle_mark(Mark::Code)
            }))
            .child(tiny_button(c, "note-bullet", "•", |s| {
                s.note_edit.toggle_block(Block::Bullet(0))
            }))
            .child(tiny_button(c, "note-numbered", "1.", |s| {
                s.note_edit.toggle_block(Block::Numbered(0))
            }))
            .child(tiny_button(c, "note-quote", "Quote", |s| {
                s.note_edit.toggle_block(Block::Quote)
            }));
        let title_input = TextInput::new(&s.note_title)
            .placeholder("Note title (optional)")
            .on_edit(|s: &mut AppState| &mut s.note_title)
            .build(kit);
        let area = TextArea::new(&s.note_edit)
            .width(None)
            .rows(6)
            .return_inserts_newline(true)
            .on_edit(|s: &mut AppState| &mut s.note_edit)
            .build(kit);
        let editor = editor.child(toolbar).child(title_input).child(area).child(
            row()
                .gap(6.0)
                .child(button(c, "save-note", "Save Note", true, |s| s.save_note()))
                .child(button(c, "cancel-note", "Cancel", false, |s| {
                    s.clear_note_editor()
                })),
        );
        pane = pane.child(editor);
    }

    if s.notes.is_empty() {
        pane = pane.child(muted_text(
            "No notes yet. Pause and add a timestamped note while watching.",
            c.muted,
        ));
    } else {
        pane = pane.child(heading("Notes", 13.0, c.text));
        for note in &s.notes {
            let id = note.id;
            let stamp = note
                .timestamp_sec
                .map(format_clock)
                .unwrap_or_else(|| "--:--".to_string());
            let title = note
                .title
                .clone()
                .unwrap_or_else(|| "Untitled note".to_string());
            let body = note.content_text.clone();
            pane = pane.child(
                col()
                    .key(format!("note-{}", id))
                    .w_full()
                    .padding(9.0)
                    .gap(4.0)
                    .radius(8.0)
                    .fill(c.bg)
                    .border(1.0, c.border)
                    .child(
                        row()
                            .gap(6.0)
                            .center_y()
                            .child(tiny_button(
                                c,
                                format!("note-seek-{}", id),
                                format!("[{stamp}]"),
                                move |s| {
                                    if let Some(t) = s
                                        .notes
                                        .iter()
                                        .find(|n| n.id == id)
                                        .and_then(|n| n.timestamp_sec)
                                    {
                                        s.seek_to(t);
                                    }
                                },
                            ))
                            .child(text(title).font(TextStyle::new(12.5, 600.0)).color(c.text))
                            .child(el().grow(1.0))
                            .child(tiny_button(
                                c,
                                format!("note-edit-{}", id),
                                "Edit",
                                move |s| s.edit_note(id),
                            ))
                            .child(tiny_button(
                                c,
                                format!("note-delete-{}", id),
                                "Delete",
                                move |s| s.delete_note(id),
                            )),
                    )
                    .child(muted_text(body, c.muted)),
            );
        }
    }
    pane = pane.child(row().gap(6.0).center_y().child(button(
        c,
        "add-bookmark",
        "Add Bookmark",
        false,
        |s| s.add_bookmark_current(),
    )));
    if !s.bookmarks.is_empty() {
        pane = pane.child(heading("Bookmarks", 13.0, c.text));
        for bookmark in &s.bookmarks {
            let id = bookmark.id;
            let stamp = format_clock(bookmark.timestamp_sec);
            let label = bookmark
                .label
                .clone()
                .unwrap_or_else(|| "Bookmark".to_string());
            pane = pane.child(
                row()
                    .key(format!("bookmark-{}", id))
                    .gap(6.0)
                    .center_y()
                    .child(tiny_button(
                        c,
                        format!("bookmark-seek-{}", id),
                        format!("[{stamp}]"),
                        move |s| {
                            if let Some(t) = s
                                .bookmarks
                                .iter()
                                .find(|b| b.id == id)
                                .map(|b| b.timestamp_sec)
                            {
                                s.seek_to(t);
                            }
                        },
                    ))
                    .child(muted_text(label, c.muted))
                    .child(el().grow(1.0))
                    .child(tiny_button(
                        c,
                        format!("bookmark-delete-{}", id),
                        "Delete",
                        move |s| s.delete_bookmark(id),
                    )),
            );
        }
    }
    pane
}

fn resources_tab(s: &AppState, c: Colors) -> El {
    let mut pane = col()
        .key("resources-tab")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(5.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    let subs: Vec<&Resource> = s
        .resources
        .iter()
        .filter(|r| r.kind == "subtitle")
        .collect();
    if !subs.is_empty() {
        pane = pane.child(heading("Subtitles", 13.0, c.text));
        let selected = s.subtitle_track.as_ref().map(|t| t.resource_id);
        pane = pane.child(button(
            c,
            "subtitle-off",
            if selected.is_none() {
                "Off (selected)"
            } else {
                "Off"
            },
            selected.is_none(),
            |s| s.select_subtitle(None),
        ));
        for sub in &subs {
            let id = sub.id;
            let label = format!(
                "{}{}",
                crate::resources::language_label(sub.language.as_deref()),
                if sub.is_primary { " · primary" } else { "" }
            );
            let active = selected == Some(id);
            pane = pane.child(button(
                c,
                format!("subtitle-{}", id),
                if active {
                    format!("{label} (selected)")
                } else {
                    label
                },
                active,
                move |s| s.select_subtitle(Some(id)),
            ));
        }
    }
    let others: Vec<&Resource> = s
        .resources
        .iter()
        .filter(|r| r.kind != "subtitle")
        .collect();
    pane = pane.child(heading("Files", 13.0, c.text));
    if others.is_empty() && subs.is_empty() {
        pane = pane.child(muted_text(
            "No side resources were found next to this video.",
            c.muted,
        ));
    }
    for res in others {
        let id = res.id;
        let label = format!("{} ({})", res.display_name, res.kind.to_uppercase());
        pane = pane.child(
            row()
                .key(format!("resource-{}", res.id))
                .w_full()
                .gap(6.0)
                .center_y()
                .child(muted_text(label, c.text).grow(1.0))
                .child(if res.in_app_viewable {
                    button(
                        c,
                        format!("resource-preview-{}", res.id),
                        if res.kind == "pdf" { "View" } else { "Preview" },
                        false,
                        move |s| s.open_resource_in_app(id),
                    )
                } else {
                    button_tx(
                        c,
                        format!("resource-open-{}", res.id),
                        "Open with system",
                        false,
                        move |s, tx| s.open_resource_external(id, tx),
                    )
                })
                .child(button_tx(
                    c,
                    format!("resource-system-{}", res.id),
                    "System",
                    false,
                    move |s, tx| s.open_resource_external(id, tx),
                )),
        );
    }
    pane
}

fn info_tab(_s: &AppState, c: Colors, detail: &VideoDetail, time: f64, total: f64) -> El {
    let mut pane = col()
        .key("info-tab")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    let duration = if total > 0.0 {
        format_duration(total)
    } else {
        "Unknown".to_string()
    };
    let progress = if total > 0.0 {
        (time / total * 100.0).clamp(0.0, 100.0).round() as i64
    } else {
        0
    };
    pane = pane
        .child(muted_text("File", c.muted))
        .child(label_text(detail.file_path.clone(), c.text))
        .child(muted_text("Course", c.muted))
        .child(label_text(detail.course_title.clone(), c.text))
        .child(muted_text("Chapter", c.muted))
        .child(label_text(
            detail
                .chapter_title
                .clone()
                .unwrap_or_else(|| "Uncategorized".into()),
            c.text,
        ))
        .child(muted_text("Duration", c.muted))
        .child(label_text(duration, c.text))
        .child(muted_text("Progress", c.muted))
        .child(label_text(format!("{progress}%"), c.text))
        .child(muted_text("Completed", c.muted))
        .child(label_text(
            if detail.video.completed { "Yes" } else { "No" },
            c.text,
        ));
    pane
}

// --------------------------------------------------------------------------
// Statistics
// --------------------------------------------------------------------------

fn stats_view(s: &AppState, c: Colors, dark: bool) -> El {
    let kit = Kit::neutral(dark);
    let mut content = col()
        .key("stats")
        .w_full()
        .motion(Spring::new(0.28, 0.0))
        .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
        .grow(1.0)
        .min_h(0.0)
        .padding(14.0)
        .gap(18.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    content = content.child(
        row()
            .gap(12.0)
            .center_y()
            .child(heading("Statistics", 18.0, c.text))
            .child(el().grow(1.0)),
    );
    let tabs = row()
        .gap(4.0)
        .child(stats_tab(
            c,
            "stats-daily",
            "Daily",
            s.stats_granularity == StatsGranularity::Daily,
            StatsGranularity::Daily,
        ))
        .child(stats_tab(
            c,
            "stats-weekly",
            "Weekly",
            s.stats_granularity == StatsGranularity::Weekly,
            StatsGranularity::Weekly,
        ))
        .child(stats_tab(
            c,
            "stats-monthly",
            "Monthly",
            s.stats_granularity == StatsGranularity::Monthly,
            StatsGranularity::Monthly,
        ))
        .child(stats_tab(
            c,
            "stats-yearly",
            "Yearly",
            s.stats_granularity == StatsGranularity::Yearly,
            StatsGranularity::Yearly,
        ));
    content = content.child(tabs);

    let Some(stats) = &s.stats else {
        return content
            .child(label_text("No statistics loaded yet.", c.muted))
            .child(button(c, "stats-refresh", "Load statistics", true, |s| {
                let g = s.stats_granularity;
                s.load_stats(g);
            }));
    };
    let comparison = stats
        .comparison_pct
        .map(|v| format!("{:+.1}%", v))
        .unwrap_or_else(|| "—".to_string());
    content = content.child(
        row()
            .key("stats-cards")
            .gap(6.0)
            .child(stat_card(
                c,
                "Total watch time",
                format_duration(stats.total_watch_sec),
            ))
            .child(stat_card(
                c,
                "This week",
                format_duration(stats.this_week_sec),
            ))
            .child(stat_card(
                c,
                "This month",
                format_duration(stats.this_month_sec),
            ))
            .child(stat_card(
                c,
                "Streak",
                format!(
                    "{} day{}",
                    stats.current_streak_days,
                    if stats.current_streak_days == 1 {
                        ""
                    } else {
                        "s"
                    }
                ),
            ))
            .child(stat_card(c, "Compared to previous", comparison)),
    );

    let labels: Vec<String> = stats.series.iter().map(|p| p.date_key.clone()).collect();
    let values: Vec<f32> = stats.series.iter().map(|p| p.seconds as f32).collect();
    if !values.is_empty() {
        content = content.child(
            col()
                .key("stats-series-card")
                .w_full()
                .padding(10.0)
                .radius(8.0)
                .fill(c.card)
                .border(1.0, c.border)
                .gap(6.0)
                .child(heading(
                    format!(
                        "Watch time — {}",
                        capitalize(&format!("{:?}", s.stats_granularity).to_lowercase())
                    ),
                    12.5,
                    c.text,
                ))
                .child(
                    LineChart::new("stats-series")
                        .label("Watch time")
                        .labels(labels)
                        .series("Watch time", values)
                        .height(145.0)
                        .format(|v| format_duration(v as f64))
                        .build(&kit),
                ),
        );
    }
    if !stats.by_course.is_empty() {
        let bars: Vec<(String, f32)> = stats
            .by_course
            .iter()
            .map(|b| (b.title.clone(), b.seconds as f32))
            .collect();
        content = content.child(
            col()
                .key("stats-courses-card")
                .w_full()
                .padding(10.0)
                .radius(8.0)
                .fill(c.card)
                .border(1.0, c.border)
                .gap(6.0)
                .child(heading("Time by course", 12.5, c.text))
                .child(
                    BarChart::new("stats-by-course")
                        .label("Time by course")
                        .bars(bars)
                        .horizontal()
                        .format(|v| format_duration(v as f64))
                        .build(&kit),
                ),
        );
    }
    if !stats.course_progress.is_empty() {
        let bars: Vec<(String, f32)> = stats
            .course_progress
            .iter()
            .map(|c| (c.title.clone(), c.progress_pct as f32))
            .collect();
        content = content.child(
            col()
                .key("stats-progress-card")
                .w_full()
                .padding(10.0)
                .radius(8.0)
                .fill(c.card)
                .border(1.0, c.border)
                .gap(6.0)
                .child(heading("Course completion", 12.5, c.text))
                .child(
                    BarChart::new("stats-progress")
                        .label("Course completion")
                        .bars(bars)
                        .horizontal()
                        .format(|v| format!("{:.0}%", v))
                        .build(&kit),
                ),
        );
    }
    content
}

fn stats_tab(
    c: Colors,
    key: &'static str,
    label: &'static str,
    active: bool,
    granularity: StatsGranularity,
) -> El {
    button(c, key, label, active, move |s| s.load_stats(granularity))
}

// --------------------------------------------------------------------------
// Settings
// --------------------------------------------------------------------------

fn settings_view(s: &AppState, c: Colors) -> El {
    let mut content = col()
        .key("settings")
        .w_full()
        .motion(Spring::new(0.28, 0.0))
        .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
        .grow(1.0)
        .min_h(0.0)
        .padding(14.0)
        .gap(18.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    content = content.child(
        row()
            .gap(12.0)
            .center_y()
            .child(heading("Settings", 18.0, c.text))
            .child(el().grow(1.0)),
    );

    content = content.child(
        section(c, "Appearance")
            .child(muted_text(
                "UI language: English. Choose a color theme.",
                c.muted,
            ))
            .child(
                row()
                    .gap(6.0)
                    .child(button(
                        c,
                        "theme-dark",
                        "Dark",
                        s.settings.theme == "dark",
                        |s| s.set_theme("dark"),
                    ))
                    .child(button(
                        c,
                        "theme-light",
                        "Light",
                        s.settings.theme == "light",
                        |s| s.set_theme("light"),
                    ))
                    .child(button(
                        c,
                        "theme-system",
                        "System",
                        s.settings.theme == "system",
                        |s| s.set_theme("system"),
                    )),
            ),
    );

    content = content.child(
        section(c, "Database")
            .child(muted_text("Database path (read-only)", c.muted))
            .child(label_text(s.settings.db_path.clone(), c.text))
            .child(
                row()
                    .gap(6.0)
                    .child(button_tx(
                        c,
                        "backup-db",
                        "Backup Database",
                        true,
                        |_, tx| {
                            let options = FileDialogOptions {
                                title: "Backup database".to_string(),
                                file_name: Some("co-learn-backup.db".to_string()),
                                ..Default::default()
                            }
                            .filter("SQLite database", &["db", "sqlite"]);
                            tx.save_file(options, |s: &mut AppState, result, _| match result {
                                Ok(Some(path)) => s.backup_to(path),
                                Ok(None) => {}
                                Err(e) => s.toast_error(e.to_string()),
                            });
                        },
                    ))
                    .child(button_tx(
                        c,
                        "restore-db",
                        "Restore Database",
                        false,
                        |_, tx| {
                            let options = FileDialogOptions {
                                title: "Restore database".to_string(),
                                ..Default::default()
                            }
                            .filter("SQLite database", &["db", "sqlite"]);
                            tx.open_file(options, |s: &mut AppState, result, _| match result {
                                Ok(Some(path)) => s.restore_from(path),
                                Ok(None) => {}
                                Err(e) => s.toast_error(e.to_string()),
                            });
                        },
                    )),
            )
            .child(muted_text(
                "Backups use the SQLite online backup API. Restoring asks you to restart.",
                c.muted,
            )),
    );

    let mut shortcuts_section = section(c, "Keyboard shortcuts");
    let shortcut_map = s
        .settings
        .shortcuts
        .as_object()
        .cloned()
        .unwrap_or_default();
    for action in crate::service::SHORTCUT_ACTIONS {
        let action = *action;
        let combo = shortcut_map
            .get(action)
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        let label = action.replace('_', " ");
        let capturing = s.shortcut_capture.as_deref() == Some(action);
        let mut row = row()
            .key(format!("shortcut-row-{action}"))
            .w_full()
            .gap(8.0)
            .center_y()
            .child(label_text(
                format!("{}: {}", capitalize(&label), combo),
                c.text,
            ))
            .child(el().grow(1.0));
        if capturing {
            row = row
                .child(muted_text("Press a key combination...", c.accent))
                .child(tiny_button(
                    c,
                    format!("shortcut-cancel-{action}"),
                    "Cancel",
                    |s| s.cancel_shortcut_capture(),
                ));
        } else {
            row = row.child(tiny_button(
                c,
                format!("shortcut-rebind-{action}"),
                "Rebind",
                move |s| s.start_shortcut_capture(action),
            ));
        }
        shortcuts_section = shortcuts_section.child(row);
    }
    content = content.child(
        shortcuts_section
            .child(button(
                c,
                "reset-shortcuts",
                "Reset to defaults",
                false,
                |s| s.reset_shortcuts(),
            ))
            .child(muted_text(
                "Player shortcuts only fire when an input or editor does not have focus. Conflicting keys are rejected.",
                c.muted,
            )),
    );

    content = content.child(
        section(c, "Local data")
            .child(muted_text(
                "Clear the converted subtitle cache used by the player.",
                c.muted,
            ))
            .child(button(
                c,
                "clear-cache",
                "Clear Subtitle Cache",
                false,
                |s| s.modal = Some(Modal::ClearSubtitleCache),
            ))
            .child(muted_text(
                "Close confirmation is always enabled in this version.",
                c.muted,
            )),
    );

    content = content.child(updates_section(s, c));

    content = content.child(
        section(c, "About")
            .child(label_text(format!("Co Learn {}", s.settings.app_version), c.text))
            .child(muted_text(
                "Offline-first course companion. Signed update checks are the only network feature; no telemetry or remote course assets. Bundled fonts: Inter and Vazirmatn. PDF rendering uses PDFium when available.",
                c.muted,
            )),
    );
    content
}

fn updates_section(s: &AppState, c: Colors) -> El {
    let view = &s.updater.view;
    let (status, status_color) = match view {
        View::Starting => ("Preparing update checks…".to_string(), c.muted),
        View::Disabled => (
            "Automatic updates are not available for this installation.".to_string(),
            c.muted,
        ),
        View::Idle => ("Automatic update checks are enabled.".to_string(), c.text),
        View::Checking => ("Checking for updates…".to_string(), c.text),
        View::Downloading(version) => (format!("Downloading update {version}…"), c.text),
        View::UpToDate => (
            format!(
                "You are up to date (version {}).",
                s.updater.current_version
            ),
            c.success,
        ),
        View::Installed(version) => (
            format!("Update {version} is installed. Restart Co Learn to use it."),
            c.success,
        ),
        View::Ready(version) => (
            format!("Update {version} is downloaded and verified, ready to install."),
            c.success,
        ),
        View::DownloadRequired(version) => (
            format!("Update {version} is available as a manual download."),
            c.accent,
        ),
        View::Installing(version) => (format!("Installing update {version}…"), c.text),
        View::Error(message) => (format!("Update failed: {message}"), c.danger),
    };
    let mut block = section(c, "Updates")
        .child(muted_text(
            format!(
                "Current version: {} · Automatic checks and background downloads",
                s.updater.current_version
            ),
            c.muted,
        ))
        .child(
            el().key("update-status")
                .w_full()
                .child(label_text(status, status_color)),
        );
    if matches!(view, View::Downloading(_)) {
        let progress = s.updater.progress.as_ref();
        let pct = progress.map(|p| p.percent()).unwrap_or(0);
        block = block.child(
            el().key("update-progress")
                .w_full()
                .child(progress_bar(c, 460.0, pct, c.accent)),
        );
        if let Some(progress) = progress {
            block = block.child(muted_text(
                format!("{} · {}", progress.step_label(), progress.bytes_label()),
                c.muted,
            ));
        }
    }
    if matches!(view, View::Disabled) {
        block = block.child(muted_text(
            format!("Download a fresh installer from {UPDATE_RELEASES_URL}."),
            c.muted,
        ));
    }
    let mut actions = row().gap(6.0);
    match view {
        View::Ready(_) => {
            actions = actions.child(button(
                c,
                "update-install",
                "Install Update…",
                true,
                |s| s.open_update_confirmation(),
            ));
        }
        View::DownloadRequired(_) => {
            actions = actions.child(button(
                c,
                "update-download",
                "Open Download Page…",
                true,
                |s| s.open_update_confirmation(),
            ));
        }
        View::Starting
        | View::Checking
        | View::Downloading(_)
        | View::Installing(_)
        | View::Disabled => {}
        _ => {
            actions = actions.child(button(c, "update-check", "Check for Updates", false, |s| {
                s.check_for_updates()
            }));
        }
    }
    block.child(actions).child(muted_text(
        "Co Learn checks for signed updates automatically, downloads them in the background, and always asks for confirmation before installing.",
        c.muted,
    ))
}

fn chapter_label_parts(title: &str, index: usize) -> (String, String) {
    let trimmed = title.trim();
    let digits_end = trimmed
        .char_indices()
        .take_while(|(_, ch)| {
            ch.is_ascii_digit() || matches!(ch, '\u{06F0}'..='\u{06F9}' | '\u{0660}'..='\u{0669}')
        })
        .map(|(i, ch)| i + ch.len_utf8())
        .last();
    if let Some(end) = digits_end {
        let rest = trimmed[end..]
            .trim_start_matches(|ch: char| {
                ch.is_whitespace() || matches!(ch, '-' | '–' | '—' | ':' | '.' | ')' | '(')
            })
            .trim();
        if !rest.is_empty() {
            return (trimmed[..end].to_string(), rest.to_string());
        }
    }
    (format!("{:02}", index + 1), trimmed.to_string())
}

fn kind_short(kind: &str) -> &'static str {
    match kind {
        "subtitle" => "SUB",
        "pdf" => "PDF",
        "markdown" => "MD",
        "txt" => "TXT",
        "pptx" => "PPT",
        _ => "FILE",
    }
}

fn capitalize(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn section(c: Colors, title: &'static str) -> El {
    col()
        .key(format!(
            "settings-{}",
            title.to_lowercase().replace(' ', "-")
        ))
        .w_full()
        .padding(11.0)
        .gap(6.0)
        .radius(8.0)
        .fill(c.card)
        .border(1.0, c.border)
        .child(heading(title, 13.0, c.text))
}

// --------------------------------------------------------------------------
// Modals
// --------------------------------------------------------------------------

fn modal_view(s: &AppState, c: Colors, dark: bool, modal: &Modal) -> El {
    let _ = s;
    let sheet = match modal {
        Modal::ScanPreview {
            preview, is_update, ..
        } => {
            let action = if *is_update {
                "Apply Update"
            } else {
                "Add Course"
            };
            let counts = match &preview.diff {
                Some(diff) => format!(
                    "{} added, {} removed (videos: +{} / -{}, chapters: +{} / -{}, resources: +{} / -{})",
                    diff.added,
                    diff.removed,
                    diff.added_videos,
                    diff.removed_videos,
                    diff.added_chapters,
                    diff.removed_chapters,
                    diff.added_resources,
                    diff.removed_resources
                ),
                None => format!(
                    "{} chapters · {} videos · {} resources · {} unknown duration{}",
                    preview.chapter_count,
                    preview.video_count,
                    preview.resource_count,
                    preview.unknown_duration_count,
                    if preview.unknown_duration_count == 1 {
                        ""
                    } else {
                        "s"
                    }
                ),
            };
            let mut body = col().key("scan-body").w_full().gap(8.0);
            body = body
                .child(heading(preview.title.clone(), 17.0, c.text))
                .child(label_text(preview.root_path.clone(), c.muted))
                .child(label_text(counts, c.text));
            for chapter in &preview.chapters {
                body = body.child(muted_text(
                    format!(
                        "{} — {} video{}",
                        chapter.title,
                        chapter.videos.len(),
                        if chapter.videos.len() == 1 { "" } else { "s" }
                    ),
                    c.muted,
                ));
            }
            if !preview.warnings.is_empty() {
                body = body.child(heading("Warnings", 13.0, c.danger));
                for warning in preview.warnings.iter().take(8) {
                    body = body.child(muted_text(format!("• {warning}"), c.danger));
                }
            }
            sheet_with_actions(
                c,
                "Scan Preview",
                body,
                row()
                    .gap(8.0)
                    .child(dialog_button(c, "scan-cancel", "Cancel", false, |s| {
                        s.modal = None
                    }))
                    .child(dialog_button(c, "scan-confirm", action, true, |s| {
                        s.confirm_scan_modal()
                    })),
            )
        }
        Modal::RemoveCourse { course_id, title } => {
            let id = *course_id;
            let body = col()
                .key("remove-course-body")
                .w_full()
                .gap(8.0)
                .child(
                    text(title.clone())
                        .font(TextStyle::new(15.0, 600.0))
                        .color(c.text)
                        .wrap(),
                )
                .child(label_text(
                    "Remove this course from the library? Course files on disk are not touched. Progress, notes, bookmarks, and statistics for this course will be deleted.",
                    c.text,
                ));
            sheet_with_actions(
                c,
                "Remove Course",
                body,
                row()
                    .gap(8.0)
                    .child(dialog_button(c, "remove-cancel", "Cancel", false, |s| {
                        s.modal = None
                    }))
                    .child(dialog_danger_button(
                        c,
                        "remove-confirm",
                        "Remove",
                        move |s| {
                            s.remove_course(id);
                        },
                    )),
            )
        }
        Modal::ClearSubtitleCache => sheet_with_actions(
            c,
            "Clear Subtitle Cache",
            label_text(
                "Delete all cached subtitle conversions? They will be recreated when needed.",
                c.text,
            ),
            row()
                .gap(8.0)
                .child(dialog_button(c, "cache-cancel", "Cancel", false, |s| {
                    s.modal = None
                }))
                .child(dialog_danger_button(
                    c,
                    "cache-confirm",
                    "Clear Cache",
                    |s| {
                        s.clear_subtitle_cache();
                        s.modal = None;
                    },
                )),
        ),
        Modal::ConfirmClose => {
            let playing = s.player.as_ref().map(|p| p.is_playing()).unwrap_or(false);
            let message = if playing {
                "A video is playing. Close Co Learn? Your progress will be saved."
            } else {
                "Close Co Learn?"
            };
            sheet_with_actions(
                c,
                "Close Co Learn",
                label_text(message, c.text),
                row()
                    .gap(8.0)
                    .child(dialog_button(c, "close-cancel", "Cancel", false, |s| {
                        s.modal = None
                    }))
                    .child(dialog_button_tx(
                        c,
                        "close-confirm",
                        "Close",
                        true,
                        |s, tx| s.confirm_close(tx),
                    )),
            )
        }
        Modal::RestartPrompt => sheet_with_actions(
            c,
            "Restart Required",
            label_text(
                "The database restore is staged. Restart Co Learn to use the restored data.",
                c.text,
            ),
            row()
                .gap(8.0)
                .child(dialog_button(c, "restart-later", "Later", false, |s| {
                    s.modal = None
                }))
                .child(dialog_button(c, "restart-now", "Restart Now", true, |_| {
                    let _ = crate::service::restart_process();
                })),
        ),
        Modal::UpdateReady { version } => {
            let body = col()
                .key("update-ready-body")
                .w_full()
                .gap(8.0)
                .child(label_text(
                    format!("Co Learn {version} has been downloaded and verified."),
                    c.text,
                ))
                .child(muted_text(
                    "Co Learn will close, install the update, and restart. Your progress and notes are saved locally before restarting.",
                    c.muted,
                ));
            sheet_with_actions(
                c,
                "Restart to Install Update",
                body,
                row()
                    .gap(8.0)
                    .child(dialog_button(c, "update-later", "Later", false, |s| {
                        s.modal = None
                    }))
                    .child(dialog_button(
                        c,
                        "update-install-confirm",
                        "Restart & Install",
                        true,
                        |s| s.confirm_install_update(),
                    )),
            )
        }
        Modal::UpdateDownload { version } => {
            let body = col()
                .key("update-download-body")
                .w_full()
                .gap(8.0)
                .child(label_text(
                    format!("Co Learn {version} is available as a manual download."),
                    c.text,
                ))
                .child(muted_text(
                    "This installation cannot replace itself in place. Opening the download page will let you install the update using your system package or the portable app.",
                    c.muted,
                ));
            sheet_with_actions(
                c,
                "Manual Update Required",
                body,
                row()
                    .gap(8.0)
                    .child(dialog_button(
                        c,
                        "update-download-later",
                        "Later",
                        false,
                        |s| s.modal = None,
                    ))
                    .child(dialog_button(
                        c,
                        "update-download-confirm",
                        "Open Download Page",
                        true,
                        |s| s.confirm_install_update(),
                    )),
            )
        }
        Modal::ResourcePreview(preview) => resource_preview_modal(c, dark, preview),
    };
    el().key("modal-scrim")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(c.overlay)
        .center()
        .child(sheet)
}

fn sheet_with_actions(c: Colors, title: &str, body: El, actions: El) -> El {
    col()
        .key("modal-sheet")
        .motion(Spring::new(0.26, 0.0))
        .transition(Transition::offset(0.0, 12.0).combined(Transition::opacity()))
        .w(560.0)
        .max_h(560.0)
        .padding(18.0)
        .gap(14.0)
        .radius(14.0)
        .fill(c.card)
        .border(1.0, c.border)
        .role("dialog")
        .label(title.to_string())
        .modal(true, |s: &mut AppState| s.modal = None)
        .child(heading(title.to_string(), 17.0, c.text))
        .child(
            col()
                .key("modal-body")
                .w(524.0)
                .max_h(360.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
        .child(el().w_full().h(1.0).fill(c.border.alpha(0.7)))
        // Actions are right-aligned so the primary/destructive choice reads as the last step.
        .child(
            row()
                .key("modal-actions")
                .w_full()
                .child(el().grow(1.0))
                .child(actions),
        )
}

fn resource_preview_modal(c: Colors, dark: bool, preview: &ResourcePreviewState) -> El {
    let kit = Kit::neutral(dark);
    let resource_id = preview.resource_id;
    match &preview.kind {
        PreviewKind::Markdown { text, truncated } => {
            let mut body = col().key("resource-md").w_full().gap(8.0);
            if *truncated {
                body = body.child(muted_text(
                    "This file is large and was truncated to 5 MiB.",
                    c.danger,
                ));
            }
            body = body.child(Markdown::new(text).build(&kit));
            sheet_with_actions(
                c,
                &preview.title,
                body,
                row()
                    .gap(8.0)
                    .child(dialog_button(c, "preview-close", "Close", false, |s| {
                        s.modal = None
                    })),
            )
        }
        PreviewKind::Text {
            text: content,
            truncated,
        } => {
            let mut body = col().key("resource-txt").w_full().gap(8.0);
            if *truncated {
                body = body.child(muted_text(
                    "This file is large and was truncated to 5 MiB.",
                    c.danger,
                ));
            }
            body = body.child(
                text(content.clone())
                    .font(TextStyle::new(13.0, 400.0))
                    .color(c.text)
                    .wrap(),
            );
            sheet_with_actions(
                c,
                &preview.title,
                body,
                row()
                    .gap(8.0)
                    .child(dialog_button(c, "preview-close", "Close", false, |s| {
                        s.modal = None
                    })),
            )
        }
        PreviewKind::Pdf {
            document,
            page,
            error,
            image,
            ..
        } => {
            let mut body = col().key("resource-pdf").w_full().gap(8.0);
            body = body.child(muted_text(
                format!("Page {} of {}", page + 1, document.page_count.max(1)),
                c.muted,
            ));
            if let Some(err) = error {
                body = body.child(label_text(err.clone(), c.danger));
            }
            if let Some(img) = image {
                body = body.child(
                    el().w_full().max_h(440.0).child(
                        el().key("pdf-page")
                            .w_full()
                            .h(440.0)
                            .clip_rounded(6.0)
                            .pixels_fit(img.pixels(), rune::SurfaceFit::Fit),
                    ),
                );
            }
            sheet_with_actions(
                c,
                &preview.title,
                body,
                row()
                    .gap(8.0)
                    .child(dialog_button(c, "pdf-prev", "Previous", false, |s| {
                        s.pdf_page_delta(-1)
                    }))
                    .child(dialog_button(c, "pdf-next", "Next", false, |s| {
                        s.pdf_page_delta(1)
                    }))
                    .child(dialog_button(c, "pdf-zoom-out", "Zoom -", false, |s| {
                        s.pdf_zoom(-0.25)
                    }))
                    .child(dialog_button(c, "pdf-zoom-in", "Zoom +", false, |s| {
                        s.pdf_zoom(0.25)
                    }))
                    .child(dialog_button_tx(
                        c,
                        "pdf-open-system",
                        "Open with system",
                        false,
                        move |s, tx| s.open_resource_external(resource_id, tx),
                    ))
                    .child(dialog_button(c, "preview-close", "Close", false, |s| {
                        s.modal = None
                    })),
            )
        }
    }
}

#[allow(dead_code)]
fn _keep_imports() {
    let _ = format_date_english("2026-12-18");
    let _ = PathBuf::new();
}
