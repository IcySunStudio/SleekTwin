//! The window as the user sees it: real clicks, keys and drops, on real files.

use std::fs;
use std::path::PathBuf;

use gpui_kit::component::ActiveTheme;
use gpui_kit::test::TestWindowExt;
// Named imports: a glob would bring in GPUI's `test`, which hides the standard one it expands to.
use gpui_kit::{
    ElementId, Entity, ExternalPaths, FileDropEvent, PlatformInput, TestAppContext,
    VisualTestContext,
};
use tempfile::TempDir;

use crate::results::{Filter, Item};
use crate::session::{Side, name};
use crate::store::Store;
use crate::window::MainWindow;

struct App<'a> {
    disk: TempDir,
    window: Entity<MainWindow>,
    cx: &'a mut VisualTestContext,
}

/// A phone with two photos that are nowhere else, and one that is sorted.
const PHONE: [(&str, &str); 6] = [
    ("Phone/Camera/a.jpg", "only here"),
    ("Phone/Camera/b.jpg", "only here too"),
    ("Phone/Camera/c.jpg", "sorted"),
    ("Phone/Old/d.jpg", "sorted"),
    ("Photos/2026/c.jpg", "sorted"),
    ("Photos/2026/e.jpg", "something else"),
];

impl App<'_> {
    fn open(cx: &mut TestAppContext) -> App<'_> {
        cx.update(gpui_kit::init);
        let (window, cx) =
            cx.add_window_view(|window, cx| MainWindow::new(Store::nowhere(), window, cx));
        let app = App {
            disk: tempfile::tempdir().unwrap(),
            window,
            cx,
        };
        for (path, content) in PHONE {
            let path = app.path(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        app
    }

    /// After a scan.
    fn with_results(cx: &mut TestAppContext) -> App<'_> {
        let mut app = App::open(cx);
        app.drop_on("cleanup", &["Phone"]);
        app.drop_on("reference", &["Photos"]);
        app.click("scan");
        app
    }

    fn path(&self, name: &str) -> PathBuf {
        let root = self.disk.path().canonicalize().unwrap();
        root.join(name.split('/').collect::<PathBuf>())
    }

    fn click(&mut self, id: impl Into<ElementId>) {
        let id = id.into();
        self.cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        });
        self.cx.run_until_parked();
    }

    fn press(&mut self, key: &str) {
        self.cx.update(|window, cx| {
            window.render_frame(cx);
            window.press(key, cx);
        });
        self.cx.run_until_parked();
    }

    fn send(&mut self, event: FileDropEvent) {
        self.cx.update(|window, cx| {
            window.render_frame(cx);
            window.dispatch_event(PlatformInput::FileDrop(event), cx);
            window.render_frame(cx);
        });
        self.cx.run_until_parked();
    }

    /// Brings files from the file explorer over a part of the window.
    fn drag_over(&mut self, id: &'static str, names: &[&str]) {
        let paths = names.iter().map(|name| self.path(name)).collect();
        let position = self.cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds().center()
        });
        self.send(FileDropEvent::Entered {
            position,
            paths: ExternalPaths(paths),
        });
        self.send(FileDropEvent::Pending { position });
    }

    fn drop_on(&mut self, id: &'static str, names: &[&str]) {
        self.drag_over(id, names);
        let position = self
            .cx
            .update(|window, _| window.find(id).bounds().center());
        self.send(FileDropEvent::Submit { position });
    }

    fn shows(&mut self, id: impl Into<ElementId>) -> bool {
        let id = id.into();
        self.cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some()
        })
    }

    fn read<R>(&mut self, read: impl FnOnce(&MainWindow) -> R) -> R {
        self.window.read_with(self.cx, |window, _| read(window))
    }

    fn headline(&mut self) -> Option<String> {
        self.read(|w| Some(w.results.as_ref()?.headline().0))
    }

    fn rows(&mut self) -> Vec<String> {
        self.read(|w| {
            let path = |row: &crate::results::Row| w.path_of(row.item);
            let paths = w.rows.iter().filter_map(path);
            paths.map(|path| name(&path)).collect()
        })
    }

    fn selected(&mut self) -> String {
        self.read(|w| w.selected.and_then(|item| w.path_of(item)))
            .map_or(String::new(), |path| name(&path))
    }

    fn toast(&mut self) -> String {
        self.read(|w| {
            w.toast
                .as_ref()
                .map_or(String::new(), |t| t.text.to_string())
        })
    }

    /// The names of the folders of a side, with what is ignored in them.
    fn folders(&mut self, side: Side) -> Vec<(String, Vec<PathBuf>)> {
        self.read(|w| {
            let folders = w.session.folders(side).iter();
            let ignored =
                |f: &crate::session::Chosen| f.ignored.iter().map(|i| i.path.clone()).collect();
            folders.map(|f| (f.name(), ignored(f))).collect()
        })
    }
}

#[gpui_kit::test]
fn the_first_time(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("main").bounds().size, window.viewport_size());
    });
    // There is nothing to scan, and nothing to empty.
    app.click("scan");
    assert!(app.read(|w| w.scan.is_none() && w.results.is_none()));
    assert!(!app.shows("start-over"));
}

#[gpui_kit::test]
fn drop_two_folders_and_scan(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.drop_on("cleanup", &["Phone"]);
    app.click("scan");
    assert!(
        app.read(|w| w.scan.is_none()),
        "a Reference folder is needed"
    );
    app.drop_on("reference", &["Photos"]);
    assert_eq!(app.headline(), None);
    app.click("scan");
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");
    assert_eq!(app.rows(), ["Phone", "Camera", "Old"]);
    assert_eq!(app.selected(), "Phone");
}

#[gpui_kit::test]
fn the_window_says_what_a_drop_does_before_it_happens(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.drop_on("cleanup", &["Phone"]);
    assert!(!app.shows("drop-note"));

    app.drag_over("cleanup", &["Phone/Camera"]);
    assert!(app.shows("drop-note"));
    // The user changes their mind.
    app.send(FileDropEvent::Exited);
    assert!(!app.shows("drop-note"));
    assert_eq!(app.folders(Side::Cleanup), [("Phone".to_string(), vec![])]);

    app.drop_on("cleanup", &["Phone/Camera"]);
    assert!(!app.shows("drop-note"));
    assert_eq!(app.toast(), "Camera is ignored for now.");
    app.drop_on("reference", &["Phone/Old"]);
    let ignored = vec![PathBuf::from("Camera"), PathBuf::from("Old")];
    assert_eq!(app.folders(Side::Cleanup), [("Phone".to_string(), ignored)]);
    assert_eq!(app.folders(Side::Reference), [("Old".to_string(), vec![])]);

    app.click("undo");
    app.press("secondary-z");
    assert_eq!(app.folders(Side::Cleanup), [("Phone".to_string(), vec![])]);
    assert!(app.folders(Side::Reference).is_empty());
}

#[gpui_kit::test]
fn a_drop_works_after_a_key(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.press("f5");
    app.drop_on("cleanup", &["Phone"]);
    assert_eq!(app.folders(Side::Cleanup), [("Phone".to_string(), vec![])]);
}

#[gpui_kit::test]
fn go_through_the_missing_files_with_one_key(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("filter-missing");
    app.click("as-list");
    assert_eq!(app.rows(), ["a.jpg", "b.jpg"]);
    assert_eq!(app.selected(), "a.jpg");
    let first = app.read(|w| w.rows[0].item);
    let Item::File(file) = first else {
        unreachable!();
    };
    app.click(("file", file));

    app.press("i");
    assert_eq!(
        (app.rows(), app.selected()),
        (vec!["b.jpg".into()], "b.jpg".into())
    );
    assert_eq!(app.toast(), "a.jpg is ignored for now.");
    assert_eq!(app.headline().unwrap(), "1 file is not in Reference");
    app.press("i");
    assert!(app.rows().is_empty());
    assert_eq!(app.headline().unwrap(), "Everything left is in Reference");
    // There is nothing left to ignore.
    app.press("i");

    app.press("secondary-z");
    assert_eq!(
        (app.rows(), app.selected()),
        (vec!["b.jpg".into()], "b.jpg".into())
    );
    // Typed in the filter, it is only a letter.
    app.click("filter-all");
    app.press("secondary-f");
    app.cx.update(|window, cx| window.input("i", cx));
    app.cx.run_until_parked();
    assert_eq!(app.read(|w| w.view.name.clone()), "i");
    assert_eq!(app.toast(), "");
}

#[gpui_kit::test]
fn the_keyboard_goes_through_the_tree(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click(("folder", 0_usize));
    app.press("down");
    assert_eq!(app.selected(), "Camera");
    app.press("right");
    assert_eq!(
        app.rows(),
        ["Phone", "Camera", "a.jpg", "b.jpg", "c.jpg", "Old"]
    );
    app.press("end");
    assert_eq!(app.selected(), "Old");
    app.press("up");
    app.press("left");
    assert_eq!(app.selected(), "Camera");
    app.press("left");
    app.press("i");
    assert_eq!(
        (app.rows(), app.selected()),
        (vec!["Phone".into(), "Old".into()], "Old".into())
    );
    // A chosen folder is removed from the list, not ignored.
    app.press("home");
    app.press("i");
    assert_eq!(app.rows(), ["Phone", "Old"]);
}

#[gpui_kit::test]
fn an_answer_that_may_be_wrong_is_not_shown(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("remove-Reference-0");
    assert_eq!(app.headline(), None);
    assert!(!app.shows("rows"));
    app.click("undo");
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");

    // Something was ignored during the scan, and has to be checked now.
    app.drop_on("cleanup", &["Phone/Camera"]);
    app.click("scan");
    assert_eq!(app.headline().unwrap(), "Everything left is in Reference");
    app.click("stop-ignoring-0-Cleanup-0");
    assert_eq!(app.headline(), None);
    app.click("scan");
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");
}

#[gpui_kit::test]
fn a_change_during_a_scan_stops_it(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    // The clicks come before the scan can end.
    app.cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("scan", cx);
        window.render_frame(cx);
        assert!(window.try_find("rows").is_none());
        window.click("stop", cx);
    });
    app.cx.run_until_parked();
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");

    app.cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("scan", cx);
        window.render_frame(cx);
        window.click("remove-Reference-0", cx);
    });
    app.cx.run_until_parked();
    assert!(app.folders(Side::Reference).is_empty());
    assert!(app.read(|w| w.scan.is_none() && w.results.is_none()));
}

#[gpui_kit::test]
fn start_over_can_be_undone(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("start-over");
    assert!(app.read(|w| w.session.is_empty() && w.results.is_none()));
    assert!(!app.shows("start-over"));
    app.cx
        .executor()
        .advance_clock(std::time::Duration::from_secs(60));
    app.cx.run_until_parked();
    app.click("undo");
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");
    assert!(app.path("Phone/Camera/a.jpg").exists());
}

#[gpui_kit::test]
fn a_folder_that_disappeared_is_explained(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    fs::rename(app.path("Photos"), app.path("Photos 2")).unwrap();
    app.press("f5");
    assert_eq!(app.headline(), None);
    let problem = app.read(|w| w.problem.clone()).unwrap();
    assert!(problem.contains("Photos"), "{problem}");
}

#[gpui_kit::test]
fn files_and_wrong_folders_are_refused_with_a_reason(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.drop_on("cleanup", &["Phone/Camera/a.jpg"]);
    assert_eq!(app.toast(), "a.jpg is not a folder.");
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Phone"]);
    assert_eq!(app.toast(), "Phone is already in Cleanup.");
    assert!(app.folders(Side::Reference).is_empty());
}

#[gpui_kit::test]
fn the_filters_and_the_list(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("filter-safe");
    assert_eq!(app.rows(), ["Phone", "Camera", "c.jpg", "Old"]);
    app.click("filter-all");
    assert_eq!(app.rows(), ["Phone", "Camera", "Old"]);
    app.click("as-list");
    app.click("sort-name");
    assert_eq!(app.rows(), ["a.jpg", "b.jpg", "c.jpg", "d.jpg"]);
    app.click("sort-name");
    assert_eq!(app.rows(), ["d.jpg", "c.jpg", "b.jpg", "a.jpg"]);
    assert_eq!(app.read(|w| w.view.filter), Filter::All);
}

#[gpui_kit::test]
fn light_and_dark(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    let is_dark = |app: &mut App| app.cx.update(|_, cx| cx.theme().is_dark());
    let before = is_dark(&mut app);
    app.click("colors");
    assert_ne!(is_dark(&mut app), before);
    app.click("colors");
    assert_eq!(is_dark(&mut app), before);
}
