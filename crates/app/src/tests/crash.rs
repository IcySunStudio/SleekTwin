//! When the app itself fails.

use super::*;
use crate::crash::{PAGE, pretend};

impl App<'_> {
    fn report_title(&mut self) -> String {
        self.read(|w| w.reported.last.as_ref().map(|report| report.title.clone()))
            .unwrap_or_default()
    }
}

fn store_with_report() -> (TempDir, Store) {
    let folder = tempfile::tempdir().unwrap();
    pretend::closed(folder.path());
    let mut store = Store::nowhere();
    store.cache = Some(folder.path().to_path_buf());
    (folder, store)
}

#[gpui_kit::test]
fn the_next_start_offers_the_report(cx: &mut TestAppContext) {
    let (folder, store) = store_with_report();
    let mut app = App::open_with(store, cx);
    assert_eq!(app.toast(), "SleekTwin closed unexpectedly last time.");
    // It waits for the user.
    app.wait(60_000);
    app.click("open-report");
    assert!(app.shows("report") && !app.shows("toast"));

    app.click("copy-report");
    assert_eq!(app.cx.opened_url(), Some(PAGE.to_string()));
    let copied = app.cx.read_from_clipboard().unwrap().text().unwrap();
    assert_eq!(copied, "SleekTwin 0.0.0\non purpose");
    assert!(app.read(|w| w.reported.is_copied));
    app.click("close-report");
    assert!(!app.shows("report"));

    // Later.
    app.click("app-name");
    app.click("open-last-report");
    assert!(app.shows("report") && !app.shows("about"));
    assert!(!app.read(|w| w.reported.is_copied));
    app.click("open-about");
    assert!(!app.shows("report") && app.shows("about"));
    app.click("open-last-report");
    app.press("escape");
    assert!(!app.shows("report") && !app.shows("about"));

    let (_, is_new) = crate::crash::last(folder.path()).unwrap();
    assert!(!is_new);
}

#[gpui_kit::test]
fn its_message_can_be_closed(cx: &mut TestAppContext) {
    let (_folder, store) = store_with_report();
    let mut app = App::open_with(store, cx);
    app.click("close-toast");
    assert!(!app.shows("toast") && !app.shows("report"));
    // The other messages have nothing to close.
    app.drop_on("cleanup", &["Phone"]);
    app.click("start-over");
    assert!(app.shows("toast") && !app.shows("close-toast"));
}

#[gpui_kit::test]
fn without_a_report_nothing_is_said(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    assert!(!app.shows("toast"));
    app.click("app-name");
    assert!(app.shows("about") && !app.shows("open-last-report"));
}

#[gpui_kit::test]
fn a_scan_that_fails_leaves_the_window(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Photos"]);
    pretend::fails();
    app.click("scan");
    assert_eq!(app.toast(), "The scan stopped by itself.");
    assert_eq!(app.report_title(), "The scan stopped by itself");
    assert_eq!(app.read(|w| w.scan_action()), ScanAction::Scan);
    app.click("open-report");
    app.press("escape");

    // The next one is as usual.
    app.click("scan");
    let known = app.headline();
    assert_eq!(known.as_deref(), Some("2 files are not in Reference"));
    // The answers of before stay.
    pretend::fails();
    app.press("f5");
    assert_eq!(app.toast(), "The scan stopped by itself.");
    assert_eq!(app.headline(), known);
}

#[gpui_kit::test]
fn a_copy_that_fails_leaves_the_window(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("copy-missing");
    pretend::fails();
    app.click("start-copy");
    assert!(
        app.toast()
            .starts_with("The copy stopped by itself. Scan again")
    );
    assert!(!app.shows("copy"));
    assert!(app.read(|w| !w.is_busy()));
    assert_eq!(
        app.headline().as_deref(),
        Some("2 files are not in Reference")
    );
}
