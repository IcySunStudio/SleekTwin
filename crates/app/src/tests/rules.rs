//! The window for what is always ignored.

use gpui_kit::{ScrollDelta, ScrollEvent, SharedString};

use super::*;
use crate::rules::Draft;

impl App<'_> {
    fn write(&mut self, text: &str) {
        self.cx.update(|window, cx| {
            window.render_frame(cx);
            window.input(text, cx);
        });
        self.cx.run_until_parked();
    }

    fn draft(&mut self) -> Draft {
        self.read(|w| w.rules.as_ref().unwrap().draft.clone())
    }

    fn added(&mut self) -> Vec<String> {
        self.read(|w| w.session.always.added.clone())
    }

    fn counts(&mut self) -> Option<Vec<usize>> {
        self.read(|w| w.rules.as_ref().unwrap().counts.clone())
    }
}

#[gpui_kit::test]
fn a_rule_says_what_it_does_before_it_is_added(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("edit-rules");
    assert!(app.shows("rules") && app.draft() == Draft::Empty);
    app.write("i*.jp");
    // The letter is for the text field, not for the selected file.
    let what = "Every name like this one, where * stands for any text. None in Cleanup.";
    assert_eq!(app.draft(), Draft::Ready(what.into()));
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");
    app.press("home");
    app.press("delete");
    app.press("end");
    app.write("g");
    let what = "Every name that ends with .jpg. Ignores 4 files in Cleanup.";
    assert_eq!(app.draft(), Draft::Ready(what.into()));
    assert!(app.added().is_empty());

    app.press("enter");
    assert_eq!(app.added(), ["*.jpg"]);
    assert_eq!((app.counts(), app.draft()), (Some(vec![4]), Draft::Empty));
    assert_eq!(app.title(), "Everything is ignored");
    // Not twice.
    app.write("*.jpg");
    app.press("enter");
    assert_eq!(app.added(), ["*.jpg"]);

    app.click(("remove-rule", 0_usize));
    assert!(app.added().is_empty());
    assert_eq!(app.title(), "2 files are not in Reference");
    app.press("escape");
    assert!(!app.shows("rules"));
    // The keys are for the results again.
    app.press("down");
    assert_eq!(app.selected(), "Camera");
}

#[gpui_kit::test]
fn a_rule_that_leaves_out_a_copy_needs_a_scan(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("edit-rules");
    assert!(!app.shows("scan-from-rules"));
    app.write("2026");
    // It is said while the results are still there.
    let what = "Every file or folder named “2026”. It leaves out copies in Reference, so a new scan is \
                needed.";
    assert_eq!(app.draft(), Draft::Ready(what.into()));
    assert_eq!(app.title(), "2 files are not in Reference");
    app.click("add-rule");
    assert_eq!(app.headline(), None);
    assert_eq!(app.title(), "What is ignored has changed");
    assert_eq!(app.counts(), None);
    app.click("scan-from-rules");
    assert!(!app.shows("rules"));
    assert_eq!(app.title(), "4 files are not in Reference");

    app.click("edit-rules");
    app.click(("remove-rule", 0_usize));
    assert_eq!(app.title(), "What is ignored has changed");
    app.press("escape");
    app.click("scan");
    assert_eq!(app.title(), "2 files are not in Reference");
    app.click(SharedString::from("remove-Reference-0"));
    assert_ne!(app.title(), "What is ignored has changed");
}

/// The menu of a file gives its name, which can be made shorter before adding it.
#[gpui_kit::test]
fn a_rule_can_start_from_a_name(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.cx.update(|window, cx| {
        app.window
            .update(cx, |w, cx| w.open_rules("Camera".into(), window, cx));
    });
    app.write("s");
    app.press("enter");
    assert_eq!(app.added(), ["Cameras"]);
}

#[gpui_kit::test]
fn a_rule_that_is_too_broad_is_refused(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.click("edit-rules");
    app.write("*");
    let why = "this would ignore everything";
    assert_eq!(app.draft(), Draft::Refused(why.into()));
    app.press("enter");
    app.click("add-rule");
    assert!(app.added().is_empty());
}

#[gpui_kit::test]
fn the_rules_outlive_the_folders(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.click("edit-rules");
    app.write("*.tmp");
    app.press("enter");
    app.click("ignore-hidden");
    app.press("escape");
    app.drop_on("cleanup", &["Phone"]);
    app.click("start-over");
    let always = app.read(|w| w.session.always.clone());
    assert!(always.added == ["*.tmp"] && !always.hidden && always.system);
    assert!(app.read(|w| w.session.is_empty()));
}

#[gpui_kit::test]
fn a_default_rule_can_be_turned_off(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    fs::write(app.path("Phone/Camera/Thumbs.db"), "small pictures").unwrap();
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    assert_eq!(app.title(), "2 files are not in Reference");
    app.click("edit-rules");
    app.click("ignore-leftovers");
    assert_eq!(app.title(), "What is ignored has changed");
    app.press("escape");
    app.click("scan");
    assert_eq!(app.title(), "3 files are not in Reference");
}

/// The answers that are still to come do not know about it.
#[gpui_kit::test]
fn a_new_rule_stops_the_scan(cx: &mut TestAppContext) {
    let mut app = app_with_video(cx);
    let (tell, results, _) = slow_scan(&mut app);
    app.begins(&tell, results);
    assert!(app.read(|w| w.scan.is_some() && w.results.is_some()));
    app.click("edit-rules");
    app.write("*.tmp");
    let what = "Every name that ends with .tmp. None in Cleanup. Adding it stops the scan.";
    assert_eq!(app.draft(), Draft::Ready(what.into()));
    assert!(app.read(|w| w.scan.is_some()));
    app.press("enter");
    assert!(app.read(|w| w.scan.is_none() && w.results.is_none()));
    assert_eq!(app.title(), "What is ignored has changed");
}

#[gpui_kit::test]
fn hidden_folders_are_only_for_duplicates(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    for path in ["Phone/.git/x", "Phone/Old/.git/x"] {
        let path = app.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "in both").unwrap();
    }
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    assert_eq!(app.title(), "4 files are not in Reference");
    let note = |w: &MainWindow| {
        let results = w.results.as_ref().unwrap();
        [false, true].map(|with_hidden| w.ignored_note(results, with_hidden))
    };
    assert_eq!(app.read(note), [None, Some("2 files in this scan".into())]);
    app.click("mode-duplicates");
    app.click("as-files");
    assert_eq!(app.rows(), ["c.jpg"]);
}

/// The end of the list used to be drawn over the button, and could not be reached.
#[gpui_kit::test]
fn a_long_list_of_rules_scrolls(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.cx.simulate_resize(size(px(1000.), px(640.)));
    app.click("edit-rules");
    for name in ["one", "two", "three", "four", "five", "six"] {
        app.write(name);
        app.press("enter");
    }
    let last_and_button = |app: &mut App| {
        app.cx.update(|window, cx| {
            window.render_frame(cx);
            let last = window.find("ignore-leftovers").bounds();
            (last, window.find("close-rules").bounds())
        })
    };
    let (last, button) = last_and_button(&mut app);
    assert!(last.top() > button.top());
    let scroll = ScrollEvent {
        position: point(px(500.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-2000.))),
        ..Default::default()
    };
    app.cx.simulate_event(scroll);
    let (last, button) = last_and_button(&mut app);
    assert!(last.bottom() < button.top());
}

/// The scan finds fewer files than the row that was selected before the change.
#[gpui_kit::test]
fn undo_after_a_scan_that_finds_fewer_files(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("edit-rules");
    app.write("*.tmp");
    app.press("enter");
    app.press("escape");
    app.click("scan");
    app.click("as-list");
    app.press("end");
    assert_eq!(app.selected(), "d.jpg");
    // This needs another scan.
    app.click("edit-rules");
    app.click(("remove-rule", 0_usize));
    app.press("escape");
    assert!(app.read(|w| w.results.is_none()));

    for photo in ["Phone/Camera/a.jpg", "Phone/Old/d.jpg"] {
        fs::remove_file(app.path(photo)).unwrap();
    }
    app.click("scan");
    assert_eq!(app.rows(), ["b.jpg", "c.jpg"]);
    app.press("end");
    app.press("secondary-z");
    assert_eq!(app.added(), ["*.tmp"]);
    assert_eq!(app.rows(), ["b.jpg", "c.jpg"]);
    // What is selected now does not move.
    assert_eq!(app.selected(), "c.jpg");
}
