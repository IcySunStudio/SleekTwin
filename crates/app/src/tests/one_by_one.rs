//! Deleting one row at a time, and undoing it.

use super::*;
use crate::delete::{Lost, What};
use crate::results::{Pick, Tick};
use crate::window::{Change, Offer};

impl App<'_> {
    fn go_to(&mut self, name: &str) {
        let item = self.item(name);
        let window = self.window.clone();
        window.update(self.cx, |window, cx| window.select(item, cx));
        self.cx.run_until_parked();
    }

    /// What the entries of the right-click menu do.
    fn delete(&mut self, what: What) {
        let window = self.window.clone();
        self.cx
            .update(|w, cx| window.update(cx, |this, cx| this.delete(what, w, cx)));
        self.cx.run_until_parked();
    }

    /// The names of the entries about deletion, in the right-click menu.
    fn entries(&mut self, name: &str) -> Vec<String> {
        let item = self.item(name);
        self.read(|w| {
            let results = w.results.as_ref().unwrap();
            let mut entries = Vec::new();
            if results.safe_count(item) > 0 {
                entries.push(w.bin_label(What::Safe(item)));
            }
            if results.has_unsafe_files(item) {
                entries.push(w.bin_label(What::Anyway(item)));
            }
            entries
        })
    }

    /// The top of the window, and whether `Undo` is there.
    fn top(&mut self) -> Option<(String, bool)> {
        let top = self.read(|w| {
            let last = w.last_change();
            last.map(|(said, change)| (said.to_string(), change == Change::CanUndo))
        });
        let is = |undo| matches!(top, Some((_, can_undo)) if can_undo == undo);
        assert_eq!(self.shows("undo-last"), is(true));
        assert_eq!(self.shows("open-bin-last"), is(false));
        top
    }

    fn message(&mut self) -> (String, bool) {
        self.read(|w| {
            let toast = w.toast.as_ref().expect("a message");
            (toast.text.to_string(), matches!(toast.offer, Offer::Undo))
        })
    }

    /// All that the window says about the files, and the files on the disk.
    fn state(&mut self) -> (Vec<String>, [String; 2], Vec<(PathBuf, String)>) {
        let rows = self.read(|w| {
            let results = w.results.as_ref().unwrap();
            let rows = w.rows.iter();
            rows.map(|row| format!("{:?} {:?}", row, results.answer(row.item)))
                .collect()
        });
        let twins = self.read(|w| w.results.as_ref().unwrap().duplicates_headline().0);
        let mut files = Vec::new();
        for side in ["Phone", "Photos"] {
            let mut left = vec![self.path(side)];
            while let Some(folder) = left.pop() {
                for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
                    match entry.path().is_dir() {
                        true => left.push(entry.path()),
                        false => {
                            files.push((entry.path(), fs::read_to_string(entry.path()).unwrap()))
                        }
                    }
                }
            }
        }
        files.sort();
        (rows, [self.headline().unwrap(), twins], files)
    }
}

fn moved(name: &str) -> (String, bool) {
    (
        format!("{name} moved to the {}.", sleektwin_core::BIN),
        true,
    )
}

fn back(name: &str) -> (String, bool) {
    (format!("{name} is back where it was."), false)
}

#[gpui_kit::test]
fn a_safe_file_goes_at_once(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("as-list");
    let before = app.state();
    app.go_to("Phone/Camera/c.jpg");
    assert_eq!(
        app.entries("Phone/Camera/c.jpg"),
        [format!("Move to {}", sleektwin_core::BIN)]
    );
    app.click("bin-Cleanup");
    assert!(!app.shows("delete"));
    assert_eq!(app.message(), moved("c.jpg"));
    assert!(!app.exists("Phone/Camera/c.jpg") && app.exists("Photos/2026/c.jpg"));
    assert_eq!(app.rows(), ["a.jpg", "b.jpg", "d.jpg"]);
    // The next one, to go on.
    assert_eq!(app.selected(), "d.jpg");

    app.click("undo");
    assert_eq!(app.message(), back("c.jpg"));
    assert_eq!(app.selected(), "c.jpg");
    assert_eq!(app.state(), before);
    if cfg!(unix) {
        assert!(app.in_bin().is_empty());
    }
}

#[gpui_kit::test]
fn the_last_change_is_undone_first(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("as-list");
    let first = app.state();
    app.go_to("Phone/Camera/c.jpg");
    app.click("bin-Cleanup");
    let second = app.state();
    app.go_to("Phone/Camera/a.jpg");
    app.press("i");
    let third = app.state();
    // The only file of its folder: they go together.
    app.go_to("Phone/Old/d.jpg");
    app.click("bin-Cleanup");
    assert!(!app.exists("Phone/Old") && app.exists("Phone"));
    for (state, selected) in [(third, "d.jpg"), (second, "a.jpg"), (first, "c.jpg")] {
        app.press("secondary-z");
        assert_eq!(app.state(), state);
        assert_eq!(app.selected(), selected);
    }
    // There is nothing more to undo but the folders.
    assert!(app.exists("Phone/Old/d.jpg"));
}

#[gpui_kit::test]
fn a_missing_file_goes_only_after_a_question(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("as-list");
    let before = app.state();
    app.go_to("Phone/Camera/a.jpg");
    let entry = format!("Move to {}…", sleektwin_core::BIN);
    assert_eq!(app.entries("Phone/Camera/a.jpg"), [entry]);
    let file = app.item("Phone/Camera/a.jpg");
    let why = app.read(|w| w.lost_by(What::Anyway(file)));
    assert_eq!(why.unwrap(), "It is not in Reference");
    app.click("bin-Cleanup");
    assert!(app.shows("delete") && app.shows("lost") && app.shows("what-goes"));
    let lost = Lost {
        missing: 1,
        ..Lost::default()
    };
    assert_eq!(app.deleting(|d| d.lost.clone()), Some(lost));
    app.press("enter");
    app.click("cancel-delete");
    assert_eq!(app.state(), before);

    app.click("bin-Cleanup");
    app.click("start-delete");
    assert!(!app.shows("delete") && !app.exists("Phone/Camera/a.jpg"));
    assert_eq!(app.message(), moved("a.jpg"));
    assert_eq!(app.headline().unwrap(), "1 file is not in Reference");
    app.click("undo");
    assert_eq!(app.state(), before);
}

#[gpui_kit::test]
fn a_folder_asks_first(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    let bin = sleektwin_core::BIN;
    let all = |labels: &[&str]| -> Vec<String> {
        let labels = labels.iter();
        labels
            .map(|label| format!("Move {label} to {bin}…"))
            .collect()
    };
    assert_eq!(
        app.entries("Phone"),
        all(&["2 safe files", "the whole folder"])
    );
    assert_eq!(
        app.entries("Phone/Camera"),
        all(&["1 safe file", "the whole folder"])
    );
    assert_eq!(app.entries("Phone/Old"), all(&["the folder"]));
    let camera = app.item("Phone/Camera");
    let why = app.read(|w| w.lost_by(What::Anyway(camera)));
    assert_eq!(why.unwrap(), "2 files are not in Reference");
    app.tick("Phone/Old");
    app.go_to("Phone/Camera");
    app.click("bin-Cleanup");
    // Only what is safe there, whatever is ticked.
    assert_eq!(app.deleting(|d| (d.count(), d.stays.missing)), (1, 2));
    assert_eq!(app.places(), [("Phone/Camera".to_string(), 1)]);
    app.click("start-delete");
    assert_eq!(app.delete_done(|d| (d.moved, d.failed.len())), (1, 0));
    app.click("close-delete");
    assert!(!app.exists("Phone/Camera/c.jpg") && app.exists("Phone/Old/d.jpg"));
    assert_eq!(app.count(), 1);
    // Nothing more is safe there. The menu can still delete the rest.
    assert!(!app.shows("bin-Cleanup"));
    // It has asked first: this one comes back from the Recycle Bin too.
    assert_eq!(
        app.top(),
        Some((format!("c.jpg moved to the {bin}"), false))
    );
    app.go_to("Phone/Old");
    app.press("i");
    let ignored = "Old is ignored for now".to_string();
    assert_eq!(app.top(), Some((ignored, true)));
    app.press("secondary-z");
    assert_eq!(app.top(), None);

    let phone = app.item("Phone");
    app.delete(What::Anyway(phone));
    let lost = app.deleting(|d| d.lost.clone().unwrap());
    assert_eq!((lost.missing, lost.unknown), (2, 0));
    assert_eq!(lost.names, ["a.jpg", "b.jpg"]);
    assert_eq!(app.deleting(|d| (d.count(), d.stays.missing)), (3, 0));
    assert_eq!(app.deleting(|d| d.emptied.len()), 1);
    app.click("start-delete");
    app.click("close-delete");
    assert!(!app.exists("Phone") && app.exists("Photos/2026/c.jpg"));
    assert!(app.folders(Side::Cleanup).is_empty());
}

#[gpui_kit::test]
fn what_the_user_ignores_or_keeps_never_goes(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.add_file("Phone/Sorted/only there.jpg", "in Reference");
    app.add_file("Phone/notes/n.txt", "ignored");
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Photos", "Phone/Sorted"]);
    app.drop_on("cleanup", &["Phone/notes"]);
    app.click("scan");
    let phone = app.item("Phone");
    app.delete(What::Anyway(phone));
    assert_eq!(
        app.deleting(|d| (d.count(), d.emptied.len(), d.stays.ignored > 0)),
        (4, 0, true)
    );
    app.click("start-delete");
    assert_eq!(app.delete_done(|d| (d.moved, d.failed.len())), (4, 0));
    app.click("close-delete");
    assert!(app.exists("Phone/Sorted/only there.jpg") && app.exists("Phone/notes/n.txt"));
    assert!(!app.exists("Phone/Camera") && !app.exists("Phone/Old"));
}

/// The message goes away, and this stays.
#[gpui_kit::test]
fn the_top_of_the_window_says_what_undo_does(cx: &mut TestAppContext) {
    let bin = sleektwin_core::BIN;
    let mut app = App::with_results(cx);
    assert_eq!(
        app.top(),
        Some(("Photos was added to Reference".into(), true))
    );
    app.click("as-list");
    app.go_to("Phone/Camera/a.jpg");
    app.press("i");
    let ignored = Some(("a.jpg is ignored for now".to_string(), true));
    assert_eq!(app.top(), ignored);
    app.go_to("Phone/Camera/c.jpg");
    app.click("bin-Cleanup");
    let gone = Some((format!("c.jpg moved to the {bin}"), true));
    assert_eq!(app.top(), gone);
    app.click("undo-last");
    assert!(app.exists("Phone/Camera/c.jpg"));
    assert_eq!(app.top(), ignored);

    // Several files only come back from the Recycle Bin. `Ctrl+Z` does nothing: it would be about what was
    // ignored before.
    app.click("as-tree");
    app.go_to("Phone");
    app.click("bin-Cleanup");
    app.click("start-delete");
    app.click("close-delete");
    let gone = Some((format!("2 files moved to the {bin}"), false));
    assert_eq!(app.top(), gone);
    let state = app.state();
    app.press("secondary-z");
    assert_eq!(app.state(), state);
    assert_eq!(app.top(), gone);

    // Until something else is done.
    app.click("scan");
    assert_eq!(app.top(), None);
    app.click("start-over");
    let emptied = Some(("Both lists were emptied".to_string(), true));
    assert_eq!(app.top(), emptied);
    app.press("secondary-z");
    assert_eq!((app.folders(Side::Cleanup).len(), app.top()), (1, None));
}

#[gpui_kit::test]
fn what_is_ignored_for_now_never_goes(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("as-list");
    app.go_to("Phone/Camera/a.jpg");
    app.press("i");
    app.click("as-tree");
    // This folder does not go whole.
    let labels = ["2 safe files", "all 3 files"];
    let labels = labels.map(|label| format!("Move {label} to {}…", sleektwin_core::BIN));
    assert_eq!(app.entries("Phone"), labels);
    let phone = app.item("Phone");
    app.delete(What::Anyway(phone));
    let lost = app.deleting(|d| d.lost.clone().unwrap());
    assert_eq!((lost.missing, lost.names), (1, vec!["b.jpg".to_string()]));
    app.click("start-delete");
    assert_eq!(app.delete_done(|d| (d.moved, d.failed.len())), (3, 0));
    app.click("close-delete");
    assert!(app.exists("Phone/Camera/a.jpg") && !app.exists("Phone/Camera/b.jpg"));
}

/// Nothing was asked about it.
#[gpui_kit::test]
fn the_chosen_folder_stays_around_the_last_file(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.add_file("Card/c.jpg", "sorted");
    app.add_file("Sorted/c.jpg", "sorted");
    app.drop_on("cleanup", &["Card"]);
    app.drop_on("reference", &["Sorted"]);
    app.click("scan");
    app.click("as-list");
    app.go_to("Card/c.jpg");
    app.click("bin-Cleanup");
    assert!(!app.exists("Card/c.jpg") && app.exists("Card"));
    assert_eq!(app.folders(Side::Cleanup).len(), 1);
}

#[gpui_kit::test]
fn copies_go_one_by_one_and_one_stays(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    for folder in ["Old", "New", "Trip"] {
        app.add_file(&format!("Phone/{folder}/1.jpg"), "the same");
    }
    app.drop_on("cleanup", &["Phone"]);
    app.click("mode-duplicates");
    app.click("scan");
    let before = app.state();
    let item = app.read(|w| w.rows[0].item);
    let window = app.window.clone();
    window.update(app.cx, |window, cx| window.select(item, cx));
    app.cx.run_until_parked();
    // One of three.
    app.click("bin-Cleanup-1");
    assert_eq!(app.message(), moved("1.jpg"));
    assert!(app.shows("bin-Cleanup") && !app.shows("bin-Cleanup-2"));
    app.click("bin-Cleanup");
    let left = ["Old", "New", "Trip"].map(|folder| app.exists(&format!("Phone/{folder}/1.jpg")));
    assert_eq!(left.iter().filter(|exists| **exists).count(), 1);
    // The last one is not a copy of anything any more.
    assert!(!app.rows().contains(&"1.jpg".into()));
    app.press("secondary-z");
    app.press("secondary-z");
    assert_eq!(app.state(), before);
}

#[gpui_kit::test]
fn a_file_that_has_changed_stays(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("as-list");
    app.go_to("Phone/Camera/c.jpg");
    app.add_file("Phone/Camera/c.jpg", "changed in the meantime");
    app.click("bin-Cleanup");
    let words = "c.jpg stays where it is: it has changed since the scan.";
    assert_eq!(app.message(), (words.into(), false));
    assert!(app.exists("Phone/Camera/c.jpg") && !app.shows("delete"));
    assert_eq!(app.answer("c.jpg"), "? Can’t tell");

    app.go_to("Phone/Old/d.jpg");
    fs::remove_file(app.path("Phone/Old/d.jpg")).unwrap();
    app.click("bin-Cleanup");
    let words = "d.jpg is not there any more.";
    assert_eq!(app.message(), (words.into(), false));
    assert_eq!(app.rows(), ["a.jpg", "b.jpg", "c.jpg"]);
}

#[gpui_kit::test]
fn nothing_is_replaced_by_an_undo(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("as-list");
    app.go_to("Phone/Camera/c.jpg");
    app.click("bin-Cleanup");
    app.add_file("Phone/Camera/c.jpg", "a new one");
    app.click("undo");
    let words = "c.jpg could not be put back: something else has its name there now.";
    assert_eq!(app.message(), (words.into(), false));
    let content = fs::read_to_string(app.path("Phone/Camera/c.jpg")).unwrap();
    assert_eq!(content, "a new one");
    assert_eq!(app.rows(), ["a.jpg", "b.jpg", "d.jpg"]);
    // It is not tried again.
    app.press("secondary-z");
    assert_eq!(app.rows().len(), 0);
}

/// The file stays in the Recycle Bin. The changes in the folders can still be undone.
#[gpui_kit::test]
fn a_new_scan_ends_the_undo_of_a_deletion(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("as-list");
    app.go_to("Phone/Camera/a.jpg");
    app.press("i");
    app.go_to("Phone/Camera/c.jpg");
    app.click("bin-Cleanup");
    app.click("scan");
    assert!(!app.shows("undo"));
    assert_eq!(app.rows(), ["b.jpg", "d.jpg"]);
    app.press("secondary-z");
    assert!(!app.exists("Phone/Camera/c.jpg"));
    assert!(app.folders(Side::Cleanup)[0].1.is_empty());

    // The same after a copy: the results are not those of the deletion any more.
    app.click("scan");
    app.go_to("Phone/Old/d.jpg");
    app.click("bin-Cleanup");
    app.click("copy-missing");
    app.click("start-copy");
    app.click("close-copy");
    let rows = app.rows();
    app.press("secondary-z");
    assert!(!app.exists("Phone/Old/d.jpg"));
    assert!(app.rows() == rows || app.rows().is_empty());
}

#[gpui_kit::test]
fn the_icon_waits_for_the_scan(cx: &mut TestAppContext) {
    let mut app = app_with_video(cx);
    let (tell, results, _) = slow_scan(&mut app);
    app.begins(&tell, results);
    app.click("as-list");
    app.go_to("Phone/Old/d.jpg");
    app.click("bin-Cleanup");
    assert!(app.exists("Phone/Old/d.jpg") && !app.shows("delete"));
    let pick = |app: &mut App| {
        let window = app.window.clone();
        window.update(app.cx, |window, cx| {
            window.pick_copies(&Pick::InReference, cx)
        });
        app.read(|w| w.results.as_ref().unwrap().goes(Mode::Duplicates).len())
    };
    assert_eq!(pick(&mut app), 0);
    app.click("pause");
    // `c.jpg` and `d.jpg` are already known. Nothing is selected in what is not.
    assert_eq!(pick(&mut app), 2);
    let is_waiting = app.read(|w| {
        let results = w.results.as_ref().unwrap();
        results.to_pick(&Default::default(), "").is_waiting
    });
    assert!(is_waiting);
    app.go_to("Phone/Old/d.jpg");
    // The video is not read in full yet: nothing can be said of the whole folder.
    let phone = app.window.read_with(app.cx, |w, _| {
        let results = w.results.as_ref().unwrap();
        results.has_unsafe_files(Item::Folder(0))
    });
    assert!(!phone);
    app.click("bin-Cleanup");
    assert_eq!(app.message(), moved("d.jpg"));
}

#[gpui_kit::test]
fn a_long_deletion_shows_its_window(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("as-list");
    app.go_to("Phone/Camera/c.jpg");
    let item = app.item("Phone/Camera/c.jpg");
    let window = app.window.clone();
    // Before the other thread has started.
    app.cx.update(|w, cx| {
        window.update(cx, |this, cx| {
            this.delete(What::Safe(item), w, cx);
            assert!(this.is_deleting());
            // Nothing else happens in the meantime.
            this.delete(What::Safe(item), w, cx);
            this.undo(cx);
            this.start_scan(cx);
            assert!(this.is_deleting() && this.scan.is_none());
        });
        w.render_frame(cx);
        assert!(w.try_find("delete").is_none());
        std::thread::sleep(Duration::from_millis(500));
        window.update(cx, |_, cx| cx.notify());
        w.render_frame(cx);
        assert!(w.try_find("stop-delete").is_some());
    });
    app.cx.run_until_parked();
    assert!(!app.shows("delete"));
    assert_eq!(app.message(), moved("c.jpg"));
}

/// Whatever is deleted or ignored one by one, everything comes back.
#[gpui_kit::test]
fn any_changes_can_be_undone(cx: &mut TestAppContext) {
    let mut deleted = 0;
    let mut app = App::with_results(cx);
    let mut random = 7_usize;
    let mut below = |n: usize| {
        random = random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (random >> 33) % n
    };
    for (i, content) in ["1", "2", "2", "", "3", "3", "3", "sorted", "4"]
        .iter()
        .enumerate()
    {
        let folder = ["Phone", "Phone/Camera", "Phone/Camera/07", "Phone/Trip"][i % 4];
        app.add_file(&format!("{folder}/{i}.jpg"), content);
    }
    app.click("scan");
    for _ in 0..12 {
        let mode = ["mode-missing", "mode-duplicates"][below(2)];
        app.click(mode);
        let mut states = vec![app.state()];
        for _ in 0..5 {
            let actions = app.read(|w| {
                let rows = w.rows.iter().map(|row| row.item);
                rows.filter(|item| w.bin_action(*item).is_some())
                    .collect::<Vec<_>>()
            });
            if actions.is_empty() {
                break;
            }
            let item = actions[below(actions.len())];
            if below(4) == 0 && mode == "mode-missing" {
                let window = app.window.clone();
                window.update(app.cx, |window, cx| window.ignore(item, cx));
                app.cx.run_until_parked();
            } else {
                let what = app.read(|w| w.bin_action(item).unwrap());
                // What is kept in memory follows every change.
                app.read(|w| {
                    let results = w.results.as_ref().unwrap();
                    for item in w.rows.iter().map(|row| row.item) {
                        assert_eq!(results.safe_count(item), results.safe_files(item).len());
                    }
                });
                let label = app.read(|w| w.bin_label(what));
                if matches!(what, What::Safe(_)) && label.ends_with('…') {
                    // Several files: it asks first, and there is nothing to undo.
                    continue;
                }
                app.delete(what);
                if app.shows("start-delete") {
                    app.click("start-delete");
                }
                deleted += 1;
            }
            let state = app.state();
            // Ignoring what is already ignored is not a change.
            if states.last() != Some(&state) {
                states.push(state);
            }
        }
        states.pop();
        for state in states.into_iter().rev() {
            app.press("secondary-z");
            assert_eq!(app.state(), state);
        }
    }
    assert!(deleted > 20, "{deleted}");
    assert_eq!(app.read(|w| w.ticks.shown.tick()), Tick::Nothing);
}
