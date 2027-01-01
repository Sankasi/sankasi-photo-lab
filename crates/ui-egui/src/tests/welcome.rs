//! The first-run Welcome tour: Back / Next walk its pages, Skip and the last page's Get Started
//! close it. (The auto-open at launch is decided by `startup::open_at_startup`, unit-tested there:
//! a headless host never gains the modal, so the tour is placed by hand here.)

use crate::headless::Headless;
use crate::state::Dialog;
use crate::{LightcraftApp, Services};
use serde_json::json;
use std::time::Duration;

const T: Duration = Duration::from_secs(20);

/// The app with the tour open on `page` (the last page of [`crate::panels::dialogs::WELCOME_PAGES`]
/// is `WELCOME_PAGES.len() - 1`).
fn tour(page: usize) -> Headless {
    let services = Services { png: None, ..Default::default() };
    let mut app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), services);
    app.ui.dialog = Some(Dialog::Welcome { page });
    let mut h = Headless::new(app, [1200.0, 800.0], 1.0);
    // fonts land on the second frame, and the dialog window settles its place a frame or two later;
    // clicks must aim at the settled layout
    h.step();
    h.settle(Duration::from_secs(5));
    h
}

fn page_of(h: &Headless) -> Option<usize> {
    match &h.app.ui.dialog {
        Some(Dialog::Welcome { page }) => Some(*page),
        _ => None,
    }
}

/// Click an automation id and let the injected press/release play out (they can straddle a frame).
fn click(h: &mut Headless, id: &str) {
    let r = h.request("ui.clickWidget", json!({"id": id}), T);
    assert_eq!(r["ok"], true, "{r}");
    h.step();
    h.step();
}

#[test]
fn welcome_pages_walk_back_next_and_skip_closes() {
    let mut h = tour(0);
    // Back is disabled on the first page: the click lands on nothing and the tour stays.
    click(&mut h, "button:welcomeBack");
    assert_eq!(page_of(&h), Some(0), "{:?}", h.app.ui.dialog);
    click(&mut h, "button:welcomeNext");
    assert_eq!(page_of(&h), Some(1), "{:?}", h.app.ui.dialog);
    click(&mut h, "button:welcomeBack");
    assert_eq!(page_of(&h), Some(0), "{:?}", h.app.ui.dialog);
    click(&mut h, "button:welcomeSkip");
    assert!(h.app.ui.dialog.is_none(), "{:?}", h.app.ui.dialog);
}

#[test]
fn welcome_last_page_gets_started_closes() {
    let last = crate::panels::dialogs::WELCOME_PAGES.len() - 1;
    let mut h = tour(last);
    click(&mut h, "button:welcomeNext");
    assert!(h.app.ui.dialog.is_none(), "{:?}", h.app.ui.dialog);
}

/// The web build omits the tour page that names the desktop-only launch flow (`--control`,
/// `lightcraft-cli mcp --connect`): a browser has no control port for an agent to attach to.
/// The host is a compile-time fact (wasm32), so this harness — native, a desktop host — tests
/// the pure decision ([`crate::dialogs::welcome_pages`]) for both answers.
#[test]
fn the_web_tour_omits_the_desktop_only_mcp_page() {
    let all = crate::dialogs::WELCOME_PAGES.as_slice();
    assert_eq!(crate::dialogs::welcome_pages(false), all, "the desktop shows every page");
    let web = crate::dialogs::welcome_pages(true);
    assert_eq!(web, &all[..all.len() - 1], "the web tour drops the last page");
    // the dropped page is the desktop-only one: its opening names the launch flow
    let (_, _, opening) = all.last().unwrap();
    assert!(opening.contains("--control 7980") && opening.contains("lightcraft-cli"), "{opening}");
}

/// No startup dialog is chosen at launch: a window host, a headless host (the harness, snapshots,
/// scripted runs), a version already seen, or a version that changed all get nothing, and
/// nothing is recorded.
#[test]
fn the_first_frame_opens_no_startup_dialog() {
    let ctx = egui::Context::default();
    let logic = |app: &mut LightcraftApp| {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.logic(ui.ctx()));
        out.textures_delta.clear();
    };
    let fresh = || LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });

    // No welcome modal at startup: no dialog is chosen for a window host, a headless host,
    // a version already seen, or a version that changed.
    for (mut app, seen) in [
        (fresh(), None),
        (fresh(), Some("0.0.1".to_string())),
        (fresh(), Some(env!("CARGO_PKG_VERSION").to_string())),
    ] {
        app.ui.seen_version = seen.clone();
        logic(&mut app);
        assert!(app.ui.dialog.is_none(), "{:?}", app.ui.dialog);
        assert_eq!(app.ui.seen_version, seen, "nothing is recorded at startup");
    }
    let mut headless = fresh();
    headless.headless_host = true;
    logic(&mut headless);
    assert!(headless.ui.dialog.is_none(), "{:?}", headless.ui.dialog);
    assert_eq!(headless.ui.seen_version, None);

    // The first logic tick requests the process-wide GPU warm-up. A nextest process can otherwise
    // exit while the driver is still initializing, racing driver teardown (issue #620).
    #[cfg(not(target_arch = "wasm32"))]
    {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !lightcraft_engine::gpu::ready() && lightcraft_engine::gpu::enabled() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(lightcraft_engine::gpu::ready() || !lightcraft_engine::gpu::enabled(), "GPU warm-up did not finish");
        assert!(lightcraft_engine::gpu::wait_idle(std::time::Duration::from_secs(30)), "GPU work did not finish");
    }
}
#[test]
fn no_startup_dialog_is_chosen_or_recorded() {
    let ctx = egui::Context::default();
    let frame = |app: &mut LightcraftApp| {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.logic(ui.ctx());
            app.ui(ui);
        });
        out.textures_delta.clear();
    };
    let mut held = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
    held.install_framework(&ctx);

    frame(&mut held);
    assert!(held.ui.dialog.is_none(), "{:?}", held.ui.dialog);
    assert_eq!(held.ui.seen_version, None, "no startup dialog, nothing recorded");

    frame(&mut held);
    assert!(held.ui.dialog.is_none(), "{:?}", held.ui.dialog);
    assert_eq!(held.ui.seen_version, None);
}
#[test]
fn an_open_dialog_keeps_its_place_at_startup() {
    let ctx = egui::Context::default();
    let logic = |app: &mut LightcraftApp| {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.logic(ui.ctx()));
        out.textures_delta.clear();
    };
    let mut held = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
    held.install_framework(&ctx);
    held.ui.dialog = Some(Dialog::ViewOptions);

    logic(&mut held);
    assert!(matches!(held.ui.dialog, Some(Dialog::ViewOptions)), "{:?}", held.ui.dialog);
    assert_eq!(held.ui.seen_version, None, "not shown, not recorded");

    held.ui.dialog = None;
    logic(&mut held);
    assert!(held.ui.dialog.is_none(), "{:?}", held.ui.dialog);
    assert_eq!(held.ui.seen_version, None);
}
#[test]
fn the_launch_window_does_not_gain_a_startup_dialog() {
    let ctx = egui::Context::default();
    let logic = |app: &mut LightcraftApp| {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.logic(ui.ctx()));
        out.textures_delta.clear();
    };
    let mut held = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
    held.install_framework(&ctx);
    held.library_problem = Some(crate::panels::library_problem::LibraryProblem::new("", "the last library did not open"));

    logic(&mut held);
    assert!(held.ui.dialog.is_none(), "{:?}", held.ui.dialog);
    assert_eq!(held.ui.seen_version, None, "not shown behind the library window, not recorded");

    held.library_problem = None;
    logic(&mut held);
    assert!(held.ui.dialog.is_none(), "{:?}", held.ui.dialog);
    assert_eq!(held.ui.seen_version, None);
}
#[test]
fn a_dismissed_library_window_gains_no_startup_dialog() {
    let ctx = egui::Context::default();
    let frame = |app: &mut LightcraftApp| {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.logic(ui.ctx());
            app.ui(ui);
        });
        out.textures_delta.clear();
    };
    let mut held = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
    held.install_framework(&ctx);
    let mut problem = crate::panels::library_problem::LibraryProblem::new("", "the last library did not open");
    problem.dismissed = true;
    held.library_problem = Some(problem);

    frame(&mut held);
    assert!(held.ui.dialog.is_none(), "{:?}", held.ui.dialog);
    assert_eq!(held.ui.seen_version, None);
    frame(&mut held);
    assert!(held.ui.dialog.is_none(), "{:?}", held.ui.dialog);
    assert_eq!(held.ui.seen_version, None);
}
#[test]
fn the_web_tour_names_export_alone_not_the_desktop_print_menu() {
    use crate::panels::dialogs::welcome_opening;
    assert_eq!(welcome_opening(4, "File › Export… · File › Print…", Some("Ctrl+P"), true), "File › Export…");
    assert_eq!(welcome_opening(4, "File › Export… · File › Print…", Some("Ctrl+P"), false), "File › Export… · File › Print… (Ctrl+P).");
    assert_eq!(welcome_opening(4, "File › Export… · File › Print…", None, false), "File › Export… · File › Print…");
}
