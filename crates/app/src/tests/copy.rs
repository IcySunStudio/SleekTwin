//! Copying the missing files to Reference.

use std::collections::BTreeMap;

use super::*;
use crate::copy::{Done, Step};

impl App<'_> {
    /// The files that will be copied, from the folder of the copies.
    fn listed_to_copy(&mut self) -> Vec<String> {
        self.read(|w| {
            let copying = w.copying.as_ref().unwrap();
            let files = (0..copying.count()).filter_map(|i| copying.inside(i));
            files.map(|file| file.replace('\\', "/")).collect()
        })
    }

    fn copy_folder(&mut self) -> PathBuf {
        self.read(|w| w.copying.as_ref().unwrap().folder.place.real.clone())
    }

    fn copy_done<R>(&mut self, read: impl FnOnce(&Done) -> R) -> R {
        self.read(|w| match &w.copying.as_ref().unwrap().step {
            Step::Done(done) => read(done),
            _ => panic!("the copy is not finished"),
        })
    }

    /// Answers the window of the system that asks for a folder.
    fn choose(&mut self, name: Option<&str>) {
        let path = name.map(|name| self.path(name));
        self.cx.simulate_path_prompt_response(|options| {
            assert!(options.directories && !options.multiple);
            path.map(|path| vec![path])
        });
        self.cx.run_until_parked();
    }

    /// With the keys.
    fn select(&mut self, name: &str) {
        let place = self.rows().iter().position(|row| row == name).unwrap();
        self.press("home");
        for _ in 0..place {
            self.press("down");
        }
        assert_eq!(self.selected(), name);
    }

    fn exists(&self, name: &str) -> bool {
        self.path(name).exists()
    }
}

#[gpui_kit::test]
fn everything_missing_is_copied(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("copy-missing");
    assert_eq!(
        app.listed_to_copy(),
        ["Phone/Camera/a.jpg", "Phone/Camera/b.jpg"]
    );
    assert_eq!(app.copy_folder(), app.path("Photos").join("To sort"));
    // Nothing happens before the user agrees.
    assert!(!app.exists("Photos/To sort"));
    app.click("start-copy");
    let (copied, failed) = app.copy_done(|done| (done.copied, done.failed.len()));
    assert_eq!((copied, failed), (2, 0));
    let copy = app.path("Photos/To sort/Phone/Camera/a.jpg");
    assert_eq!(fs::read_to_string(copy).unwrap(), "only here");
    assert!(app.exists("Phone/Camera/a.jpg"));

    // The answers follow without a new scan.
    app.click("close-copy");
    assert!(!app.shows("copy"));
    assert_eq!(app.headline().unwrap(), "Everything is in Reference");
    assert!(!app.shows("copy-missing"));
    app.click("scan");
    assert_eq!(app.headline().unwrap(), "Everything is in Reference");
}

#[gpui_kit::test]
fn one_file_or_one_folder_is_copied(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("filter-missing");
    app.press("down");
    app.press("down");
    assert_eq!(app.selected(), "a.jpg");
    app.click("copy-selected");
    assert_eq!(app.listed_to_copy(), ["Phone/Camera/a.jpg"]);
    app.press("enter");
    assert_eq!(app.copy_done(|done| done.copied), 1);
    app.press("enter");
    assert!(!app.shows("copy"));
    assert_eq!(app.headline().unwrap(), "1 file is not in Reference");

    app.click("filter-all");
    app.select("Camera");
    app.click("copy-selected");
    assert_eq!(app.listed_to_copy(), ["Phone/Camera/b.jpg"]);
    app.press("escape");
    assert!(!app.shows("copy"));
    assert!(!app.exists("Photos/To sort/Phone/Camera/b.jpg"));

    // There is nothing to copy in a folder that is safe to delete.
    app.select("Old");
    assert!(!app.shows("copy-selected") && app.shows("copy-missing"));
}

#[gpui_kit::test]
fn what_is_ignored_is_not_copied(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("filter-missing");
    app.press("down");
    app.press("down");
    app.press("i");
    app.click("copy-missing");
    assert_eq!(app.listed_to_copy(), ["Phone/Camera/b.jpg"]);
    // An answer that comes later has nothing to change.
    app.click("change-copy-folder");
    app.press("escape");
    app.choose(Some("Photos/2026"));
    assert!(!app.shows("copy") && app.read(|w| w.copy_to.is_none()));
}

#[gpui_kit::test]
fn another_folder_is_remembered(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("copy-missing");
    app.click("change-copy-folder");
    app.choose(None);
    assert_eq!(app.copy_folder(), app.path("Photos").join("To sort"));

    app.click("change-copy-folder");
    app.choose(Some("Photos/2026"));
    assert!(!app.shows("copy-warning") && !app.shows("add-copy-folder"));
    app.press("escape");
    app.click("copy-missing");
    assert_eq!(app.copy_folder(), app.path("Photos/2026"));
    app.click("start-copy");
    assert!(app.exists("Photos/2026/Phone/Camera/b.jpg"));
}

#[gpui_kit::test]
fn a_folder_can_join_reference(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    fs::create_dir(app.path("Drive")).unwrap();
    app.click("copy-missing");
    app.click("change-copy-folder");
    app.choose(Some("Drive"));
    assert!(app.shows("add-copy-folder"));
    app.click("start-copy");
    assert!(app.copy_done(|done| done.is_added && done.not_counted == 0));
    assert!(app.exists("Drive/Phone/Camera/a.jpg"));
    app.click("close-copy");
    // Without a new scan.
    assert_eq!(app.headline().unwrap(), "Everything is in Reference");
    let names: Vec<String> = app
        .folders(Side::Reference)
        .into_iter()
        .map(|f| f.0)
        .collect();
    assert_eq!(names, ["Photos", "Drive"]);
    let numbers = |app: &mut App| {
        app.read(|w| {
            let report = w.results.as_ref().unwrap().report();
            let folders = report.reference.iter().cloned();
            folders
                .zip(report.reference_totals.clone())
                .collect::<BTreeMap<_, _>>()
        })
    };
    let before = numbers(&mut app);
    assert_eq!(before[&app.path("Drive")].0, 2);
    app.click("scan");
    assert_eq!(app.headline().unwrap(), "Everything is in Reference");
    assert_eq!(before, numbers(&mut app));
}

#[gpui_kit::test]
fn a_folder_with_files_is_not_scanned_yet(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    fs::create_dir(app.path("Drive")).unwrap();
    fs::write(app.path("Drive/other.jpg"), "other").unwrap();
    app.click("copy-missing");
    app.click("change-copy-folder");
    app.choose(Some("Drive"));
    app.click("start-copy");
    app.click("close-copy");
    let drive = app.path("Drive");
    let is_not_scanned =
        |app: &mut App| app.read(|w| w.results.as_ref().unwrap().is_not_scanned(&drive));
    assert!(is_not_scanned(&mut app));
    app.click("scan");
    assert!(!is_not_scanned(&mut app));

    // Undoing removes the folder, and the answers that need it.
    app.press("ctrl-z");
    assert_eq!(app.folders(Side::Reference).len(), 1);
    assert!(app.read(|w| w.results.is_none()));
}

/// For example a USB stick for a friend.
#[gpui_kit::test]
fn a_copy_elsewhere_does_not_make_a_file_safe(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    fs::create_dir(app.path("Stick")).unwrap();
    app.click("copy-missing");
    app.click("change-copy-folder");
    app.choose(Some("Stick"));
    app.click("add-copy-folder");
    app.click("start-copy");
    let (copied, not_counted) = app.copy_done(|done| (done.copied, done.not_counted));
    assert_eq!((copied, not_counted), (2, 2));
    assert!(app.exists("Stick/Phone/Camera/a.jpg"));
    app.click("close-copy");
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");
    assert_eq!(app.folders(Side::Reference).len(), 1);
    // The next copy is for Reference again.
    app.click("copy-missing");
    assert_eq!(app.copy_folder(), app.path("Photos").join("To sort"));
}

/// The user could then delete the whole Cleanup folder, and the copies with it.
#[gpui_kit::test]
fn copies_inside_cleanup_have_to_be_kept(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    fs::create_dir(app.path("Phone/Sorted")).unwrap();
    app.click("copy-missing");
    app.click("change-copy-folder");
    app.choose(Some("Phone/Sorted"));
    app.click("add-copy-folder");
    app.click("start-copy");
    app.click("close-copy");
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");

    app.click("copy-missing");
    app.click("change-copy-folder");
    app.choose(Some("Phone/Sorted"));
    app.click("start-copy");
    app.click("close-copy");
    assert_eq!(app.answer("Phone"), "✓ Safe, keep Sorted");
    app.click("scan");
    assert_eq!(app.answer("Phone"), "✓ Safe, keep Sorted");
}

#[gpui_kit::test]
fn a_copy_that_cannot_count_is_only_warned_about(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("copy-missing");
    app.click("change-copy-folder");
    app.choose(Some("Phone"));
    assert!(app.shows("copy-warning") && !app.shows("add-copy-folder"));
    app.click("start-copy");
    assert_eq!(
        app.copy_done(|done| (done.copied, done.not_counted)),
        (2, 2)
    );
    app.click("close-copy");
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");
}

#[gpui_kit::test]
fn there_must_be_enough_room(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("copy-missing");
    let window = app.window.clone();
    window.update(app.cx, |this, cx| {
        this.copying.as_mut().unwrap().folder.free = Some(3);
        cx.notify();
    });
    app.cx.run_until_parked();
    assert!(app.shows("copy-problem"));
    app.click("start-copy");
    app.press("enter");
    assert!(app.read(|w| matches!(w.copying.as_ref().unwrap().step, Step::Ask)));
    assert!(!app.exists("Photos/To sort"));
}

#[gpui_kit::test]
fn a_file_that_cannot_be_copied_stays_missing(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    fs::write(app.path("Phone/Camera/b.jpg"), "changed in the meantime").unwrap();
    app.click("copy-missing");
    app.click("start-copy");
    let failed = app.copy_done(|done| done.failed.clone());
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].0.replace('\\', "/"), "Phone/Camera/b.jpg");
    assert!(failed[0].1.contains("changed"));
    assert!(app.shows("copy-failures") && app.shows("show-copies"));
    app.click("close-copy");
    assert_eq!(app.headline().unwrap(), "1 file is not in Reference");
}

#[gpui_kit::test]
fn nothing_else_happens_behind_the_window(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("copy-missing");
    app.press("i");
    app.press("f5");
    app.press("space");
    assert!(app.read(|w| w.scan.is_none() && !w.is_large));
    assert_eq!(app.listed_to_copy().len(), 2);
    assert_eq!(app.folders(Side::Cleanup), [("Phone".to_string(), vec![])]);
    // The button in the title bar is still there.
    app.click("start-over");
    assert!(!app.shows("copy") && app.folders(Side::Cleanup).is_empty());
}

#[gpui_kit::test]
fn a_copy_that_runs_can_be_stopped(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("copy-missing");
    let window = app.window.clone();
    // Before the other thread has started.
    app.cx.update(|w, cx| {
        window.update(cx, |this, cx| {
            this.start_copy(w, cx);
            assert!(this.is_copying());
            // The folders stay while the copy needs them.
            this.start_over(cx);
            this.close_copy(w, cx);
            assert!(this.is_copying() && !this.session.is_empty());
            this.stop_copy(cx);
        });
        w.render_frame(cx);
        assert!(w.try_find("stop-copy").is_some());
    });
    app.cx.run_until_parked();
    let (copied, is_stopped) = app.copy_done(|done| (done.copied, done.is_stopped));
    assert_eq!((copied, is_stopped), (0, true));
    assert!(!app.exists("Photos/To sort"));
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");
}

#[gpui_kit::test]
fn the_app_closes_once_the_copy_has_stopped(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    assert!(app.window.update(app.cx, |this, cx| this.may_close(cx)));
    app.click("copy-missing");
    let window = app.window.clone();
    app.cx.update(|w, cx| {
        window.update(cx, |this, cx| {
            assert!(this.may_close(cx));
            this.start_copy(w, cx);
            assert!(!this.may_close(cx));
        });
    });
    assert_eq!(app.cx.windows().len(), 1);
    app.cx.run_until_parked();
    assert_eq!(app.cx.windows().len(), 0);
}

/// More files could still turn out to be missing.
#[gpui_kit::test]
fn there_is_no_copy_during_a_scan(cx: &mut TestAppContext) {
    let mut app = app_with_video(cx);
    let (tell, results, _) = slow_scan(&mut app);
    app.begins(&tell, results);
    app.click("filter-missing");
    app.press("down");
    app.press("down");
    assert_eq!(app.selected(), "a.jpg");
    assert!(app.shows("copy-missing") && !app.shows("copy-selected"));
    app.click("copy-missing");
    assert!(!app.shows("copy"));

    // When it is paused, what is known can be dealt with.
    app.click("pause");
    app.click("copy-missing");
    assert_eq!(app.listed_to_copy().len(), 2);
    app.press("enter");
    assert_eq!(app.copy_done(|done| done.copied), 2);
    app.press("enter");
    app.click("filter-all");
    assert_eq!(app.answer("Camera"), "✓ Safe to delete");
    app.press("f5");
    assert_eq!(app.headline().unwrap(), "Everything is in Reference");
}

#[gpui_kit::test]
fn the_copy_is_only_for_missing_files(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("mode-duplicates");
    assert!(!app.shows("copy-missing"));
    app.click("mode-missing");
    assert!(app.shows("copy-missing"));
}

/// `Photos/Old phone` has to be sorted out, and `Photos` is Reference.
#[gpui_kit::test]
fn a_folder_inside_reference_can_be_sorted_out(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    for (path, content) in [("a.jpg", "sorted"), ("b.jpg", "nowhere else")] {
        fs::create_dir_all(app.path("Photos/Old phone")).unwrap();
        fs::write(app.path("Photos/Old phone").join(path), content).unwrap();
    }
    app.drop_on("cleanup", &["Photos/Old phone"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    assert_eq!(app.answer("a.jpg"), "✓ Safe to delete");
    assert_eq!(app.answer("b.jpg"), "! Missing");

    app.click("copy-missing");
    assert_eq!(app.listed_to_copy(), ["Old phone/b.jpg"]);
    app.click("start-copy");
    app.press("escape");
    assert_eq!(app.answer("b.jpg"), "✓ Safe to delete");
    assert!(app.exists("Photos/To sort/Old phone/b.jpg"));

    app.select("a.jpg");
    app.press("i");
    assert!(!app.rows().contains(&"a.jpg".into()), "it can be ignored");
}
