//! Moving what is safe to the Recycle Bin.

use gpui_kit::SharedString;

use super::*;
use crate::delete::{Deleting, Done, Step};
use crate::duplicates::Kind;
use crate::results::{Tick, Ticked};

impl App<'_> {
    pub fn item(&mut self, name: &str) -> Item {
        let path = self.path(name);
        self.read(|w| {
            let mut items = w.rows.iter().map(|row| row.item);
            items
                .find(|item| w.path_of(*item).as_ref() == Some(&path))
                .unwrap()
        })
    }

    pub fn tick(&mut self, name: &str) {
        let id = match self.item(name) {
            Item::Folder(folder) => format!("tick-folder-{folder}"),
            Item::File(file) => format!("tick-file-{file}"),
            item => format!("tick-{item:?}"),
        };
        self.click(SharedString::from(id));
    }

    pub fn ticked(&mut self, name: &str) -> Ticked {
        let item = self.item(name);
        self.read(|w| w.results.as_ref().unwrap().ticked(item, false))
    }

    /// How many files are ticked, as the bottom of the window says.
    pub fn count(&mut self) -> usize {
        self.read(|w| w.ticks.files)
    }

    pub fn deleting<R>(&mut self, read: impl FnOnce(&Deleting) -> R) -> R {
        self.read(|w| read(w.deleting.as_ref().unwrap()))
    }

    pub fn delete_done<R>(&mut self, read: impl FnOnce(&Done) -> R) -> R {
        self.deleting(|deleting| match &deleting.step {
            Step::Done(done) => {
                // Only shown when the test fails.
                println!("not moved: {:?}", done.failed);
                read(done)
            }
            _ => panic!("the deletion is not finished"),
        })
    }

    pub fn places(&mut self) -> Vec<(String, usize)> {
        self.deleting(|deleting| {
            let places = deleting.places.iter();
            places
                .map(|place| (place.folder.replace('\\', "/"), place.files))
                .collect()
        })
    }

    /// Writes a file that was not there before the test.
    pub fn add_file(&self, name: &str, content: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// What is in the bin of the test. The one of Windows is the real one.
    pub fn in_bin(&self) -> Vec<String> {
        let files = fs::read_dir(self.path("data/Trash/files"))
            .into_iter()
            .flatten();
        let mut names: Vec<String> = files.map(|file| name(&file.unwrap().path())).collect();
        names.sort();
        names
    }
}

#[gpui_kit::test]
fn a_folder_goes_to_the_bin(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    assert!(!app.shows("delete-ticked") && !app.shows("untick-all"));
    app.tick("Phone/Old");
    assert_eq!(app.count(), 1);
    // The row is selected too, for the details.
    assert_eq!(app.selected(), "Old");
    assert_eq!(app.ticked("Phone").tick(), Tick::Some);
    app.click("delete-ticked");
    assert_eq!(app.places(), [("Phone/Old".to_string(), 1)]);
    assert_eq!(app.deleting(|d| d.only.clone()).unwrap(), "d.jpg");
    assert!(app.deleting(|d| d.emptied.is_empty()));
    // Nothing happens before the user agrees, and a key is not enough.
    app.press("enter");
    app.press("space");
    assert!(app.exists("Phone/Old/d.jpg"));
    app.click("start-delete");
    assert_eq!(
        app.delete_done(|d| (d.moved, d.bytes, d.failed.len())),
        (1, 6, 0)
    );
    assert!(!app.exists("Phone/Old") && app.exists("Photos/2026/c.jpg"));
    if cfg!(unix) {
        // In one piece, so that it can be put back in one piece.
        assert_eq!(app.in_bin(), ["Old"]);
    }
    assert!(app.shows("open-bin"));

    // The answers follow without a new scan, and the next row is selected.
    app.press("enter");
    assert!(!app.shows("delete"));
    assert_eq!(app.rows(), ["Phone", "Camera"]);
    assert_eq!(app.selected(), "Camera");
    assert_eq!((app.count(), app.ticked("Phone").most), (0, 1));
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");
    app.click("scan");
    assert_eq!(app.rows(), ["Phone", "Camera"]);
}

#[gpui_kit::test]
fn everything_that_is_safe_at_once(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("choose-safe");
    assert_eq!(app.count(), 2);
    assert!(!app.shows("choose-safe") && app.shows("delete-ticked"));
    // The checkbox above the list has the three states too.
    assert_eq!(app.read(|w| w.ticks.shown.tick()), Tick::All);
    app.click("tick-all");
    assert_eq!(app.count(), 0);
    app.click("tick-all");
    app.click("untick-all");
    assert_eq!(app.count(), 0);

    // Only what the filter shows. The bottom of the window says what it hides.
    app.click("filter-safe");
    app.click("choose-safe");
    app.click("filter-missing");
    assert_eq!(app.read(|w| (w.ticks.files, w.ticks.hidden)), (2, 2));
    assert!(!app.read(|w| w.ticks.shown.can_change()));
    app.click("filter-all");
    app.click("delete-ticked");
    assert_eq!(app.deleting(|d| (d.stays.missing, d.stays.ignored)), (2, 0));
    app.click("start-delete");
    app.click("close-delete");
    assert!(app.exists("Phone/Camera/a.jpg") && app.exists("Phone/Camera/b.jpg"));
    assert!(!app.exists("Phone/Camera/c.jpg") && !app.exists("Phone/Old"));
    assert!(!app.shows("choose-safe") && app.shows("copy-missing"));
}

#[gpui_kit::test]
fn the_user_decides_for_the_chosen_folder(cx: &mut TestAppContext) {
    for is_kept in [false, true] {
        let mut app = App::open(cx);
        app.add_file("Card/DCIM/1.jpg", "sorted");
        app.add_file("Card/DCIM/Thumbs.db", "from the system");
        app.add_file("Card/2.jpg", "something else");
        app.drop_on("cleanup", &["Phone", "Card"]);
        app.drop_on("reference", &["Photos"]);
        app.click("scan");
        app.tick("Card");
        app.click("delete-ticked");
        let emptied = app.deleting(|d| {
            d.emptied
                .iter()
                .map(|(_, name)| name.clone())
                .collect::<Vec<_>>()
        });
        assert_eq!(emptied, ["Card"]);
        assert_eq!(
            app.deleting(|d| (d.count(), d.leftovers, d.with_folders)),
            (2, 1, true)
        );
        if is_kept {
            app.click("remove-emptied");
        }
        app.click("start-delete");
        assert_eq!(app.delete_done(|d| (d.moved, d.failed.len())), (2, 0));
        app.click("close-delete");
        assert!(!app.exists("Card/DCIM"));
        assert_eq!(app.exists("Card"), is_kept);
        let mut left = vec![("Phone".to_string(), vec![])];
        if is_kept {
            left.push(("Card".into(), vec![]));
            assert_eq!(app.answer("Card"), "Empty");
        }
        assert_eq!(app.folders(Side::Cleanup), left);
        // The next scan finds the same.
        let rows = app.rows();
        app.click("scan");
        assert_eq!(app.rows(), rows);
    }
}

/// The largest folders first, cut into smaller ones as long as the list stays short.
#[gpui_kit::test]
fn the_confirmation_says_where_the_files_are(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    for (name, content) in [("1", "sorted"), ("2", "something else"), ("3", "sorted")] {
        app.add_file(&format!("Card/DCIM/{name}.jpg"), content);
        app.add_file(&format!("Card/WhatsApp/{name}.jpg"), content);
    }
    app.add_file("Card/WhatsApp/4.jpg", "nowhere else");
    app.add_file("Card/5.jpg", "sorted");
    app.drop_on("cleanup", &["Card"]);
    app.drop_on("reference", &["Photos"]);
    app.add_file("Card/Notes/6.txt", "nowhere else either");
    app.click("scan");
    app.click("choose-safe");
    app.click("delete-ticked");
    // Also in the folders that are not listed, because nothing goes there.
    assert_eq!(app.deleting(|d| d.stays.missing), 2);
    let place = |name: &str, files| (name.to_string(), files);
    assert_eq!(
        app.places(),
        [
            place("Card/DCIM", 3),
            place("Card/WhatsApp", 3),
            place("Card", 1)
        ]
    );
    app.press("escape");
    app.click("untick-all");
    app.tick("Card/WhatsApp");
    app.click("delete-ticked");
    assert_eq!(app.places(), [place("Card/WhatsApp", 3)]);
    assert_eq!(app.deleting(|d| d.stays.missing), 1);
    app.press("escape");

    // A folder that goes whole is one line, whatever is inside.
    fs::remove_file(app.path("Card/WhatsApp/4.jpg")).unwrap();
    fs::remove_dir_all(app.path("Card/Notes")).unwrap();
    app.click("scan");
    app.click("choose-safe");
    app.click("delete-ticked");
    assert_eq!(app.places(), [place("Card", 7)]);
}

#[gpui_kit::test]
fn what_has_changed_stays(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("choose-safe");
    app.add_file("Phone/Old/d.jpg", "changed in the meantime");
    app.click("delete-ticked");
    app.click("start-delete");
    let (moved, failed) = app.delete_done(|d| (d.moved, d.failed.clone()));
    assert_eq!((moved, failed.len()), (1, 1));
    assert_eq!(failed[0].0.replace('\\', "/"), "Phone/Old/d.jpg");
    assert_eq!(failed[0].1, "it has changed since the scan");
    assert!(app.shows("failures") && app.exists("Phone/Old/d.jpg"));
    app.press("escape");
    assert_eq!(app.count(), 0);
    assert!(!app.shows("delete") && !app.shows("choose-safe"));
    // Its answer is not certain any more.
    assert_eq!(app.answer("Old"), "? Can’t tell");
    app.click("scan");
    assert_eq!(app.answer("Old"), "! Keep: 1 missing");
}

#[gpui_kit::test]
fn what_is_not_there_any_more_leaves_the_results(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("choose-safe");
    fs::remove_file(app.path("Phone/Camera/c.jpg")).unwrap();
    app.click("delete-ticked");
    app.click("start-delete");
    let failed = app.delete_done(|d| d.failed.clone());
    assert_eq!(failed[0].1, "it is not there any more");
    app.click("close-delete");
    app.click("as-list");
    assert_eq!(app.rows(), ["a.jpg", "b.jpg"]);
}

#[gpui_kit::test]
fn nothing_goes_without_its_copy(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("choose-safe");
    fs::remove_file(app.path("Photos/2026/c.jpg")).unwrap();
    app.click("delete-ticked");
    app.click("start-delete");
    assert_eq!(app.delete_done(|d| (d.moved, d.failed.len())), (0, 2));
    assert!(app.exists("Phone/Camera/c.jpg") && app.exists("Phone/Old/d.jpg"));
    assert!(!app.shows("open-bin"));
    app.click("close-delete");
    assert_eq!(app.answer("Old"), "? Can’t tell");
    assert!(!app.shows("choose-safe"));
}

#[gpui_kit::test]
fn one_copy_stays_when_it_is_nowhere_else(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    for name in ["1", "2", "3"] {
        app.add_file(&format!("Old/Trip/{name}.jpg"), name);
        app.add_file(&format!("Backup/Trip/{name}.jpg"), name);
    }
    app.drop_on("cleanup", &["Old", "Backup"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    app.click("mode-duplicates");
    assert!(!app.shows("choose-safe") && !app.shows("tick-all"));
    let block = app.read(|w| w.rows[0].item);
    app.click(SharedString::from(format!("tick-{block:?}")));
    assert_eq!(app.count(), 3);
    // Each question has its own ticks.
    app.click("mode-missing");
    assert_eq!(app.count(), 0);
    app.click("mode-duplicates");
    app.click("delete-ticked");
    app.click("start-delete");
    assert_eq!(app.delete_done(|d| (d.moved, d.failed.len())), (3, 0));
    app.click("close-delete");
    assert_eq!(app.rows().len(), 0);
    for name in ["1", "2", "3"] {
        let copies =
            ["Old", "Backup"].map(|folder| app.exists(&format!("{folder}/Trip/{name}.jpg")));
        assert_eq!(copies.iter().filter(|exists| **exists).count(), 1);
    }
    assert_eq!(app.folders(Side::Cleanup).len(), 1);
}

#[gpui_kit::test]
fn reference_inside_cleanup_is_never_touched(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.add_file("Phone/Sorted/a.jpg", "only here");
    app.add_file("Phone/Sorted/b.jpg", "only here too");
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Photos", "Phone/Sorted"]);
    app.click("scan");
    app.tick("Phone");
    app.click("delete-ticked");
    assert!(app.deleting(|d| d.emptied.is_empty()));
    app.click("start-delete");
    assert_eq!(app.delete_done(|d| (d.moved, d.failed.len())), (4, 0));
    app.click("close-delete");
    assert!(app.exists("Phone/Sorted/a.jpg") && app.exists("Phone/Sorted/b.jpg"));
    assert!(!app.exists("Phone/Camera") && !app.exists("Phone/Old"));
    assert_eq!(app.folders(Side::Cleanup).len(), 1);
}

/// There is no file in it to say that it is in use.
#[gpui_kit::test]
fn an_empty_folder_of_reference_stays_too(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    fs::create_dir_all(app.path("Phone/Old/To sort")).unwrap();
    app.drop_on("reference", &["Photos", "Phone/Old/To sort"]);
    app.drop_on("cleanup", &["Phone"]);
    app.click("scan");
    app.tick("Phone/Old");
    app.click("delete-ticked");
    app.click("start-delete");
    app.click("close-delete");
    assert!(app.exists("Phone/Old/To sort") && !app.exists("Phone/Old/d.jpg"));

    // The same for a chosen folder.
    app.click("start-over");
    app.add_file("Card/1.jpg", "sorted");
    fs::create_dir_all(app.path("Card/To sort")).unwrap();
    app.drop_on("cleanup", &["Card"]);
    app.drop_on("reference", &["Photos", "Card/To sort"]);
    app.click("scan");
    app.click("choose-safe");
    app.click("delete-ticked");
    assert!(app.deleting(|d| d.emptied.is_empty()));
    app.click("start-delete");
    app.click("close-delete");
    assert!(app.exists("Card/To sort") && !app.exists("Card/1.jpg"));
    assert_eq!(app.folders(Side::Cleanup).len(), 1);
}

#[gpui_kit::test]
fn what_is_ignored_keeps_its_folder(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.add_file("Card/1.jpg", "sorted");
    app.add_file("Card/notes/2.txt", "ignored");
    app.drop_on("cleanup", &["Card"]);
    app.drop_on("reference", &["Photos"]);
    app.drop_on("cleanup", &["Card/notes"]);
    app.click("scan");
    app.click("choose-safe");
    app.click("delete-ticked");
    assert_eq!(app.deleting(|d| (d.stays.ignored, d.emptied.len())), (1, 0));
    app.click("start-delete");
    app.click("close-delete");
    assert!(app.exists("Card/notes/2.txt") && !app.exists("Card/1.jpg"));
}

/// Only some of the copies are looked at again: it has to be those that stay.
#[gpui_kit::test]
fn the_only_copy_that_stays_is_found_among_many(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    let folders: Vec<String> = (10..30).map(|n| format!("Many/{n}")).collect();
    for folder in &folders {
        app.add_file(&format!("{folder}/1.jpg"), "the same");
    }
    app.drop_on("cleanup", &["Many"]);
    app.click("mode-duplicates");
    app.click("scan");
    let last = folders.len() - 1;
    let window = app.window.clone();
    window.update(app.cx, |window, cx| {
        let set = window.rows[0].item;
        let Item::Set(set) = set.owner() else {
            panic!("one file, in one block");
        };
        for copy in 0..last {
            window.tick(Item::Copy(set, copy), false, cx);
        }
    });
    assert_eq!(app.count(), last);
    app.click("delete-ticked");
    app.click("start-delete");
    assert_eq!(app.delete_done(|d| (d.moved, d.failed.len())), (last, 0));
    assert!(app.exists("Many/29/1.jpg") && !app.exists("Many/28"));
}

#[gpui_kit::test]
fn the_ticks_do_not_survive_a_new_scan(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("choose-safe");
    app.click("scan");
    assert_eq!(app.count(), 0);
    // A copy in Reference changes nothing for the files that are ticked.
    app.click("choose-safe");
    app.click("copy-missing");
    app.click("start-copy");
    app.click("close-copy");
    assert_eq!(app.count(), 2);
    assert_eq!(app.ticked("Phone"), Ticked { files: 2, most: 4 });
    // What is ignored does not go.
    app.press("home");
    app.press("down");
    app.press("i");
    assert_eq!(app.count(), 1);
    app.press("secondary-z");
    assert_eq!(app.count(), 2);
}

#[gpui_kit::test]
fn nothing_is_deleted_during_a_scan(cx: &mut TestAppContext) {
    let mut app = app_with_video(cx);
    let (tell, results, after) = slow_scan(&mut app);
    app.begins(&tell, results);
    app.click("tick-all");
    assert_eq!((app.count(), app.read(|w| w.ticks.shown.most)), (2, 2));
    // The video is read in full now. It can be ticked, and was not. This is counted once per second.
    std::thread::sleep(Duration::from_secs(1));
    tell.send(Message::Answers(after)).unwrap();
    app.wait(100);
    assert_eq!((app.count(), app.read(|w| w.ticks.shown.most)), (2, 3));
    app.click("tick-all");
    assert_eq!(app.count(), 3);
    app.click("delete-ticked");
    assert!(!app.shows("delete"));

    // During a pause, it is possible.
    app.click("pause");
    app.click("delete-ticked");
    assert_eq!(app.deleting(Deleting::count), 3);
    app.click("cancel-delete");
    // The ticks stay on what is still safe.
    fs::write(app.path("Phone/Old/d.jpg"), "another one").unwrap();
    app.click("resume");
    assert_eq!(app.count(), 2);
    app.click("scan");
    assert_eq!(app.count(), 0);
}

#[gpui_kit::test]
fn a_deletion_that_runs_can_be_stopped(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("choose-safe");
    app.click("delete-ticked");
    let window = app.window.clone();
    // Before the other thread has started.
    app.cx.update(|w, cx| {
        window.update(cx, |this, cx| {
            this.start_delete(w, cx);
            assert!(this.is_deleting());
            // The folders and the answers stay while they are needed.
            this.start_over(cx);
            this.close_delete(w, cx);
            this.start_scan(cx);
            assert!(this.is_deleting() && this.scan.is_none() && !this.session.is_empty());
            this.stop_delete(cx);
        });
        w.render_frame(cx);
        assert!(w.try_find("stop-delete").is_some());
    });
    app.cx.run_until_parked();
    assert_eq!(app.delete_done(|d| (d.moved, d.is_stopped)), (0, true));
    app.click("close-delete");
    // To go on later.
    assert_eq!(app.count(), 2);
    assert!(app.exists("Phone/Camera/c.jpg"));
}

#[gpui_kit::test]
fn the_app_waits_for_the_deletion_to_stop(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("choose-safe");
    app.click("delete-ticked");
    let window = app.window.clone();
    app.cx.update(|w, cx| {
        window.update(cx, |this, cx| {
            assert!(this.may_close(cx));
            this.start_delete(w, cx);
            assert!(!this.may_close(cx));
        });
    });
    app.cx.run_until_parked();
    assert!(app.cx.windows().is_empty());
    assert!(app.exists("Phone/Camera/c.jpg"));
}

#[gpui_kit::test]
fn nothing_else_happens_behind_the_window(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("choose-safe");
    app.click("delete-ticked");
    for key in ["i", "f5", "down", "space"] {
        app.press(key);
    }
    assert!(app.read(|w| w.scan.is_none() && !w.is_large));
    assert_eq!((app.count(), app.selected()), (2, "Phone".into()));
    app.click("cancel-delete");
    assert!(!app.shows("delete") && app.exists("Phone/Old/d.jpg"));
    assert_eq!(app.count(), 2);
    app.click("delete-ticked");
    app.click("start-over");
    assert!(!app.shows("delete") && app.folders(Side::Cleanup).is_empty());
}

/// `Phone` stays because of its missing files, and `Old` goes whole.
#[gpui_kit::test]
fn the_files_of_the_system_go_with_their_folder(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.add_file("Phone/Old/Thumbs.db", "from the system");
    app.add_file("Phone/Camera/Thumbs.db", "from the system");
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    app.click("choose-safe");
    app.click("delete-ticked");
    assert_eq!(app.deleting(|d| (d.count(), d.leftovers)), (2, 1));
    app.click("start-delete");
    app.click("close-delete");
    assert!(!app.exists("Phone/Old") && app.exists("Phone/Camera/Thumbs.db"));
    let ignored = |app: &mut App| app.read(|w| w.results.as_ref().unwrap().totals().leftovers);
    assert_eq!(ignored(&mut app), 1);
    app.click("scan");
    assert_eq!(ignored(&mut app), 1);
}

#[gpui_kit::test]
fn everything_fits_in_a_small_window(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("choose-safe");
    for (width, has_export) in [(1440., true), (960., false)] {
        app.cx.simulate_resize(gpui_kit::size(px(width), px(600.)));
        assert_eq!(app.shows("export"), has_export);
        let ends = app.cx.update(|window, cx| {
            window.render_frame(cx);
            let clear = window.find("untick-all").bounds();
            (clear.right(), window.find("copy-missing").bounds().left())
        });
        assert!(ends.0 < ends.1, "{ends:?} in {width}");
    }
    app.click("untick-all");
    assert!(app.shows("export"));
}

#[gpui_kit::test]
fn copies_can_be_selected_all_at_once(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    for folder in ["Phone/Old", "Phone/New", "Tablet"] {
        app.add_file(&format!("{folder}/1.jpg"), "the same");
        app.add_file(&format!("{folder}/2.jpg"), "the same too");
    }
    app.drop_on("cleanup", &["Phone", "Tablet"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    assert!(!app.shows("pick"));
    app.click("mode-duplicates");
    app.click("pick");
    assert!(app.shows("popup-menu"));
    app.press("escape");
    let lines = |app: &mut App| -> Vec<(String, usize)> {
        let choices = app.read(|w| w.choices().unwrap());
        let lines = choices.lines.into_iter();
        lines.map(|line| (line.label, line.count)).collect()
    };
    let expect = |lines: [(&str, usize); 5]| lines.map(|(label, n)| (label.to_string(), n));
    let pick = |app: &mut App, line: usize| {
        let window = app.window.clone();
        window.update(app.cx, |window, cx| {
            let pick = window.choices().unwrap().lines.remove(line).pick;
            window.pick_copies(&pick, cx);
        });
        app.cx.run_until_parked();
        app.count()
    };
    // `c.jpg` and `d.jpg` are the same file, which is in Reference. The two others have three copies.
    assert_eq!(
        lines(&mut app),
        expect([
            ("Of what Reference already has", 2),
            ("In Phone", 6),
            ("In Tablet", 2),
            ("All but the oldest", 6),
            ("All but the shortest path", 6),
        ])
    );
    assert_eq!(pick(&mut app, 0), 2);
    assert_eq!(pick(&mut app, 2), 4);
    assert_eq!(lines(&mut app)[1], ("In Phone".into(), 2));
    app.click("untick-all");

    let window = app.window.clone();
    window.update(app.cx, |window, cx| {
        window.change_duplicates(cx, |view| view.kind = Some(Kind::Both));
    });
    let choices = app.read(|w| w.choices().unwrap());
    assert_eq!(choices.scope.unwrap(), "Only for the file of the filter.");
    assert_eq!(pick(&mut app, 0), 2);
    window.update(app.cx, |window, cx| {
        window.change_duplicates(cx, |view| view.kind = None);
    });
    // What the filter was hiding is added.
    assert_eq!(pick(&mut app, 1), 6);
    app.click("delete-ticked");
    app.click("start-delete");
    assert_eq!(app.delete_done(|d| (d.moved, d.failed.len())), (6, 0));
    app.click("close-delete");
    assert!(app.exists("Tablet/1.jpg") && app.exists("Tablet/2.jpg"));
    assert!(!app.exists("Phone/Old") && !app.exists("Phone/New"));
    assert!(!app.exists("Phone/Camera/c.jpg") && app.exists("Phone/Camera/a.jpg"));
    // Nothing exists twice any more.
    app.click("pick");
    assert!(!app.shows("popup-menu"));
}
