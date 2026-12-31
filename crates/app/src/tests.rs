//! The window as the user sees it: real clicks, keys and drops, on real files.

mod about;
mod copy;
mod crash;
mod delete;
mod export;
mod one_by_one;
mod own_trash;
mod rules;
mod synced;
mod updates;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use gpui_kit::component::ActiveTheme;
use gpui_kit::test::TestWindowExt;
// Named imports: a glob would bring in GPUI's `test`, which hides the standard one it expands to.
use gpui_kit::{
    AppContext, ElementId, Entity, ExternalPaths, FileDropEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, TestAppContext, VisualTestContext,
    point, px, size,
};
use sleektwin_core::{News, Options, Progress, Status, watch};
use tempfile::TempDir;

use crate::preview::Preview;
use crate::results::{Filter, Item, Results};
use crate::session::{Side, name};
use crate::store::Store;
use crate::window::{MainWindow, Message, Mode, ScanAction};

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
        App::open_with(Store::nowhere(), cx)
    }

    fn open_with(store: Store, cx: &mut TestAppContext) -> App<'_> {
        cx.update(gpui_kit::init);
        let (window, cx) = cx.add_window_view(|window, cx| MainWindow::new(store, window, cx));
        let app = App {
            disk: crate::test_folder(),
            window,
            cx,
        };
        let bin = app.disk.path().join("data/Trash");
        app.window
            .update(app.cx, |window, _| window.bin = Some(bin));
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

    fn exists(&self, name: &str) -> bool {
        self.path(name).exists()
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

    fn mouse(&mut self, event: PlatformInput) {
        self.cx.update(|window, cx| {
            window.render_frame(cx);
            window.dispatch_event(event, cx);
            window.render_frame(cx);
        });
        self.cx.run_until_parked();
    }

    /// Takes the edge of a side with the mouse, and leaves it further.
    fn pull(&mut self, from: Point<Pixels>, by: f32, click_count: usize) {
        self.mouse(PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: from,
            click_count,
            ..MouseDownEvent::default()
        }));
        let to = from + point(px(by), px(0.));
        self.mouse(PlatformInput::MouseMove(MouseMoveEvent {
            position: to,
            pressed_button: Some(MouseButton::Left),
            ..MouseMoveEvent::default()
        }));
        self.mouse(PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: to,
            click_count,
            ..MouseUpEvent::default()
        }));
    }

    /// The widths of the two sides.
    fn sides(&mut self) -> (f32, Option<f32>) {
        let window = self.window.clone();
        self.cx.update(|w, cx| {
            let layout = window.read(cx).layout(w);
            (layout.left, layout.right)
        })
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
        self.read(|w| {
            let results = w.results.as_ref()?;
            Some(match w.scan {
                Some(_) => results.headline_so_far(),
                None => results.headline().0,
            })
        })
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

    fn wait(&mut self, milliseconds: u64) {
        // The window asks for its pictures when it is drawn.
        self.cx.update(|window, cx| window.render_frame(cx));
        let time = Duration::from_millis(milliseconds);
        self.cx.executor().advance_clock(time);
        self.cx.run_until_parked();
    }

    /// Its size, or why there is none.
    fn picture(&mut self) -> String {
        self.read(|w| {
            let path = w.path_of(w.selected.unwrap()).unwrap();
            match w.previews.get(&path) {
                Preview::Ready(picture) => {
                    let (width, height) = picture.size.unwrap();
                    format!("{width} x {height}")
                }
                Preview::Nothing => "none".into(),
                Preview::Reading { .. } => "reading".into(),
            }
        })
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

/// The message must not move the section away from the mouse: it would leave, come back, and so on.
#[gpui_kit::test]
fn the_message_of_a_drop_does_not_blink(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    // With two empty sides, then with a folder in Cleanup, then with a folder in both.
    for (dragged, then_add) in [
        ("Phone", Some(("cleanup", "Phone"))),
        ("Photos", Some(("reference", "Photos"))),
        ("Phone/Old", None),
    ] {
        let paths = ExternalPaths([app.path(dragged)].into_iter().collect());
        for y in (40..480).step_by(10) {
            let position = point(px(100.), px(y as f32));
            app.send(FileDropEvent::Entered {
                position,
                paths: paths.clone(),
            });
            let sides = [(); 5].map(|()| {
                app.send(FileDropEvent::Pending { position });
                app.read(|w| w.drop.as_ref().map(|drop| drop.side))
            });
            // The sides may move once, when the message appears.
            let is_still = sides[1..].iter().all(|side| *side == sides[1]);
            assert!(is_still, "{dragged} at {y}: {sides:?}");
            app.send(FileDropEvent::Exited);
        }
        if let Some((side, folder)) = then_add {
            app.drop_on(side, &[folder]);
        }
    }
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
        assert!(window.try_find("scanning").is_some());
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

#[gpui_kit::test]
fn the_other_copies_of_a_file(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    // High enough to click everything without scrolling.
    app.cx.simulate_resize(size(px(1440.), px(1200.)));
    for i in 0..6 {
        fs::write(app.path("Photos").join(format!("copy {i}.jpg")), "sorted").unwrap();
    }
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    app.click("as-list");
    assert!(!app.shows("other-copies"), "a missing file has no copy");

    app.press("end");
    assert_eq!(app.selected(), "d.jpg");
    // One copy is above the list, and three are in it.
    assert!(app.shows(("show-copy", 2_usize)) && !app.shows(("show-copy", 3_usize)));
    app.click("show-all-copies");
    assert!(app.shows(("show-copy", 5_usize)) && !app.shows(("show-copy", 6_usize)));
    assert!(!app.shows("show-all-copies"));
    // Only for this file.
    app.press("up");
    assert!(app.shows("show-all-copies"));
}

fn phone_and_photos(app: &App) -> Options {
    Options {
        cleanup: vec![app.path("Phone")],
        reference: vec![app.path("Photos")],
        ignore: Vec::new(),
        threads: 1,
        duplicates: true,
        skip_hidden: true,
        cache: None,
    }
}

/// A scan that only says what the test sends, for one minute.
fn slow_scan(app: &mut App) -> (Sender<Message>, Results, Vec<(usize, Status)>) {
    let options = phone_and_photos(app);
    let session = app.read(|w| w.folders_to_scan().clone());
    let (mut first, mut after) = (None, Vec::new());
    let end = watch(&options, &Progress::default(), |news| match news {
        News::First(report) => first = Some(Results::first(session.clone(), *report)),
        News::Files(answers) => after.extend(answers),
        News::Twins(..) => {}
    });
    let (tell, news) = channel();
    app.window.update(app.cx, |window, cx| {
        let minute = cx.background_executor().timer(Duration::from_secs(60));
        let work = cx.background_spawn(async move {
            minute.await;
            Ok(end)
        });
        window.follow_scan(Arc::default(), news, work, cx);
    });
    (tell, first.unwrap(), after)
}

/// With a video that has to be read in full. Everything else is known at once.
fn app_with_video(cx: &mut TestAppContext) -> App<'_> {
    app_with_videos(cx, &["v.mp4"])
}

fn app_with_videos<'a>(cx: &'a mut TestAppContext, videos: &[&str]) -> App<'a> {
    let mut app = App::open(cx);
    for (i, video) in videos.iter().enumerate() {
        for folder in ["Phone/Videos", "Photos/2026"] {
            let folder = app.path(folder);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(video), vec![i as u8; 300_000]).unwrap();
        }
    }
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Photos"]);
    app
}

impl App<'_> {
    fn begins(&mut self, tell: &Sender<Message>, results: Results) {
        let session = self.read(|w| w.folders_to_scan().clone());
        let first = Message::First(Box::new((session, results)));
        tell.send(first).unwrap();
        self.wait(100);
    }

    /// The line under the title.
    fn note(&mut self) -> String {
        self.read(|w| match &w.scan {
            Some(scan) => crate::views::scan::note(scan),
            None => w.results.as_ref().unwrap().headline().1,
        })
    }

    fn action(&mut self) -> ScanAction {
        self.read(MainWindow::scan_action)
    }

    /// What the row of a folder or of a file says.
    fn answer(&mut self, of: &str) -> String {
        self.read(|w| {
            let results = w.results.as_ref().unwrap();
            let mut items = w.rows.iter().map(|row| row.item);
            let item = items.find(|item| name(results.path(*item)) == of);
            results.answer(item.unwrap()).1
        })
    }
}

#[gpui_kit::test]
fn the_missing_files_can_be_sorted_out_during_the_scan(cx: &mut TestAppContext) {
    let mut app = app_with_video(cx);
    let (tell, results, after) = slow_scan(&mut app);
    app.wait(1000);
    assert!(app.shows("scanning") && app.shows("stop") && !app.shows("scan"));
    assert_eq!(app.action(), ScanAction::Stop);

    app.begins(&tell, results);
    assert!(!app.shows("scanning") && app.shows("pause") && !app.shows("stop"));
    let expected = "2 files are not in Reference so far";
    assert_eq!(app.headline().unwrap(), expected);
    let rows = ["Phone", "Camera", "Videos", "Old"];
    assert_eq!(app.rows(), rows);
    assert_eq!(app.answer("Phone"), "! Keep: 2 missing");
    assert_eq!(app.answer("Videos"), "Checking…");
    assert_eq!(app.answer("Old"), "✓ Safe to delete");

    // Neither this nor its opposite stops the scan.
    app.click("filter-missing");
    app.click("as-list");
    app.press("i");
    assert_eq!(app.headline().unwrap(), "1 file is not in Reference so far");
    app.press("secondary-z");
    assert_eq!(app.headline().unwrap(), expected);
    app.press("i");
    assert!(app.read(|w| w.scan.is_some()));

    app.click("filter-all");
    app.click("as-tree");
    assert_eq!(app.rows(), rows);
    tell.send(Message::Answers(after)).unwrap();
    app.wait(100);
    assert_eq!(app.answer("Videos"), "✓ Safe to delete");
    // It stays there, and takes its final place at the end.
    assert_eq!(app.rows(), rows);
    app.wait(60_000);
    assert!(app.shows("scan") && !app.shows("pause"));
    assert_eq!(app.action(), ScanAction::ScanAgain);
    assert_eq!(app.rows(), ["Phone", "Camera", "Old", "Videos"]);
    assert_eq!(app.headline().unwrap(), "1 file is not in Reference");
}

#[gpui_kit::test]
fn a_paused_scan_keeps_what_is_known(cx: &mut TestAppContext) {
    let mut app = app_with_video(cx);
    assert_eq!(app.action(), ScanAction::Scan);
    let (tell, results, _) = slow_scan(&mut app);
    app.begins(&tell, results);

    // The second click of a double click is not for the button that takes its place.
    let button = app
        .cx
        .update(|window, _| window.find("pause").bounds().center());
    app.pull(button, 0., 2);
    assert_eq!(app.action(), ScanAction::Pause);
    app.click("pause");
    assert_eq!(app.action(), ScanAction::Resume);
    app.pull(button, 0., 2);
    assert!(app.shows("resume") && !app.shows("pause") && !app.shows("scan"));

    assert_eq!(
        app.headline().unwrap(),
        "2 files are not in Reference so far"
    );
    assert_eq!(app.note(), "Paused at 0%. 1 file left to check.");
    assert_eq!(app.answer("Videos"), "Not checked");

    // The filter only exists as long as it has something to show.
    app.click("filter-unread");
    assert_eq!(app.rows(), ["Phone", "Videos"]);
    app.click("resume");
    assert_eq!(app.action(), ScanAction::ScanAgain);
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");
    assert_eq!(app.answer("Videos"), "✓ Safe to delete");
    assert_eq!(app.rows(), ["Phone", "Camera", "Old", "Videos"]);
    assert!(!app.shows("filter-unread"));
}

/// As if the scan had never been paused.
#[gpui_kit::test]
fn resuming_changes_nothing_on_screen(cx: &mut TestAppContext) {
    let mut app = app_with_videos(cx, &["v.mp4", "w.mp4"]);
    let (tell, results, after) = slow_scan(&mut app);
    app.begins(&tell, results);
    tell.send(Message::Answers(after[..1].to_vec())).unwrap();
    app.wait(100);
    app.click("pause");
    // The first photo is ignored, and the folder of the videos is open.
    app.press("down");
    app.press("right");
    app.press("down");
    assert_eq!(app.selected(), "a.jpg");
    app.press("i");
    let headline = "1 file is not in Reference so far";
    assert_eq!(app.headline().unwrap(), headline);
    app.click("sort-name");
    app.press("end");
    app.press("right");
    app.press("down");
    let before = (app.rows(), app.selected());
    assert_eq!(before.1, "v.mp4");
    assert_eq!(app.answer("v.mp4"), "✓ Safe to delete");
    assert_eq!(app.answer("w.mp4"), "Not checked");

    // Another pause before the scan has anything to say.
    let _ = slow_scan(&mut app);
    app.wait(1000);
    assert!(!app.shows("scanning") && app.shows("rows"));
    assert_eq!(app.action(), ScanAction::Pause);
    assert_eq!(app.headline().unwrap(), headline);
    assert_eq!(app.note(), "Looking for changes… 0 files found");
    app.click("pause");
    assert_eq!(app.action(), ScanAction::Resume);
    assert_eq!(app.note(), "Paused at 0%. 1 file left to check.");

    // The new scan finds again what was known. Until then, it says less than what is on screen.
    let (tell, results, after) = slow_scan(&mut app);
    app.begins(&tell, results);
    assert_eq!(app.answer("v.mp4"), "✓ Safe to delete");
    assert_eq!(app.answer("w.mp4"), "Not checked");
    // Ignored in the meantime.
    app.press("i");
    tell.send(Message::Answers(after[..1].to_vec())).unwrap();
    app.wait(100);
    assert_eq!(app.answer("w.mp4"), "Checking…");
    assert!(!app.rows().contains(&"v.mp4".into()));
    assert_eq!(app.selected(), "w.mp4");
    assert_eq!(app.headline().unwrap(), headline);

    // What was ignored before the pause can still come back during the scan.
    app.press("secondary-z");
    assert_eq!(app.answer("v.mp4"), "✓ Safe to delete");
    assert_eq!((app.rows(), app.selected()), before);
    app.press("secondary-z");
    assert_eq!(
        app.headline().unwrap(),
        "2 files are not in Reference so far"
    );
    assert_eq!(app.action(), ScanAction::Pause);
    tell.send(Message::Answers(after[1..].to_vec())).unwrap();
    app.wait(60_000);
    assert_eq!(app.action(), ScanAction::ScanAgain);
    assert_eq!(app.answer("w.mp4"), "✓ Safe to delete");
}

/// `p.jpg` is in Reference before the pause, and not after it. Nothing has to be read to know it.
fn app_that_loses_a_copy(cx: &mut TestAppContext) -> App<'_> {
    let mut app = app_with_video(cx);
    for folder in ["Phone/Portraits", "Photos/2026"] {
        fs::create_dir_all(app.path(folder)).unwrap();
        fs::write(app.path(folder).join("p.jpg"), "a portrait").unwrap();
    }
    let (tell, results, _) = slow_scan(&mut app);
    app.begins(&tell, results);
    assert_eq!(app.answer("Portraits"), "✓ Safe to delete");
    app.click("pause");
    for copy in ["p.jpg", "v.mp4"] {
        fs::remove_file(app.path("Photos/2026").join(copy)).unwrap();
    }
    app
}

#[gpui_kit::test]
fn a_copy_that_disappears_during_a_pause_does_not_count(cx: &mut TestAppContext) {
    let mut app = app_that_loses_a_copy(cx);
    app.click("resume");
    assert_eq!(app.action(), ScanAction::ScanAgain);
    assert_eq!(app.answer("Portraits"), "! Keep: 1 missing");
    assert_eq!(app.answer("Videos"), "! Keep: 1 missing");
    assert_eq!(app.headline().unwrap(), "4 files are not in Reference");
}

/// No answer is worse than before, but there are fewer duplicates.
#[gpui_kit::test]
fn what_disappears_during_a_pause_leaves_the_results(cx: &mut TestAppContext) {
    let mut app = app_with_video(cx);
    fs::create_dir(app.path("Phone/Twice")).unwrap();
    fs::write(app.path("Phone/Twice/a.jpg"), "only here").unwrap();
    // With the same size, so that both are compared at the beginning.
    fs::write(app.path("Photos/2026/f.jpg"), "elsewhere").unwrap();
    let (tell, results, _) = slow_scan(&mut app);
    app.begins(&tell, results);
    app.click("pause");
    fs::remove_dir_all(app.path("Phone/Twice")).unwrap();
    fs::remove_file(app.path("Photos/2026/v.mp4")).unwrap();
    app.click("resume");
    assert_eq!(app.action(), ScanAction::ScanAgain);
    assert!(!app.rows().contains(&"Twice".into()));
    assert_eq!(app.headline().unwrap(), "3 files are not in Reference");
}

/// The scan still looks for the copies that are only on one side, which can take a long time.
#[gpui_kit::test]
fn a_copy_that_disappeared_is_said_before_the_end_of_the_scan(cx: &mut TestAppContext) {
    let mut app = app_that_loses_a_copy(cx);
    let (tell, results, _) = slow_scan(&mut app);
    app.begins(&tell, results);
    assert_eq!(app.answer("Portraits"), "✓ Safe to delete");
    let progress = Progress::default();
    watch(&phone_and_photos(&app), &progress, drop).unwrap();
    app.window.update(app.cx, |window, _| {
        window.scan.as_mut().unwrap().progress = Arc::new(progress);
    });
    app.wait(100);
    assert_eq!(app.action(), ScanAction::Pause);
    assert_eq!(app.answer("Portraits"), "! Keep: 1 missing");
}

/// A video ignored during the pause is not read. If it is not ignored any more when the scan begins to
/// answer, this scan is useless.
#[gpui_kit::test]
fn what_is_ignored_during_a_pause_is_not_read(cx: &mut TestAppContext) {
    let mut app = app_with_videos(cx, &["v.mp4", "w.mp4"]);
    let (tell, results, _) = slow_scan(&mut app);
    app.begins(&tell, results);
    app.click("pause");
    app.click("filter-unread");
    app.click("as-list");
    app.press("i");
    assert_eq!(app.note(), "Paused at 0%. 1 file left to check.");
    assert!(app.read(|w| w.folders_to_scan() == &w.session));

    let (tell, results, _) = slow_scan(&mut app);
    let session = app.read(|w| w.session.clone());
    app.press("secondary-z");
    assert_eq!(app.action(), ScanAction::Pause);
    let first = Message::First(Box::new((session, results)));
    tell.send(first).unwrap();
    app.wait(100);
    assert_eq!(app.action(), ScanAction::Resume);
    assert_eq!(app.note(), "Paused at 0%. 2 files left to check.");
    app.wait(60_000);
    assert_eq!(app.action(), ScanAction::Resume);

    // Nothing is left to read once both are ignored, but there can be other duplicates.
    app.press("i");
    app.press("i");
    assert_eq!(app.action(), ScanAction::Resume);
    assert_eq!(app.headline().unwrap(), "2 files are not in Reference");
}

#[gpui_kit::test]
fn other_folders_stop_the_scan(cx: &mut TestAppContext) {
    let mut app = app_with_video(cx);
    let (tell, results, after) = slow_scan(&mut app);
    app.begins(&tell, results);
    app.click("remove-Reference-0");
    assert!(app.read(|w| w.scan.is_none() && w.results.is_none()));
    assert!(tell.send(Message::Answers(after)).is_err());
    // Without results, there is no `again`.
    assert_eq!(app.action(), ScanAction::Scan);
    app.press("secondary-z");
    assert_eq!(app.answer("Videos"), "Not checked");
    assert_eq!(app.action(), ScanAction::Resume);
}

/// The first answers and the click come together: the folders of the scan must not win.
#[gpui_kit::test]
fn a_change_wins_over_the_first_answers(cx: &mut TestAppContext) {
    let mut app = app_with_video(cx);
    let (tell, results, _) = slow_scan(&mut app);
    app.shows("stop");
    let session = app.read(|w| w.session.clone());
    let first = Message::First(Box::new((session, results)));
    tell.send(first).unwrap();
    app.click("remove-Cleanup-0");
    assert!(app.folders(Side::Cleanup).is_empty());
    assert!(app.read(|w| w.scan.is_none() && w.results.is_none()));
}

/// One key per file, from the first missing photo to the last.
#[gpui_kit::test]
fn go_through_the_pictures_in_large(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    let photo = image::RgbImage::new(40, 30);
    let path = app.path("Phone/Camera/a.jpg");
    photo
        .save_with_format(path, image::ImageFormat::Png)
        .unwrap();
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    // A folder has no picture.
    assert!(!app.shows("picture"));
    app.press("space");
    assert!(!app.shows("large"));

    app.click("filter-missing");
    app.click("as-list");
    assert_eq!(
        (app.selected(), app.picture()),
        ("a.jpg".into(), "reading".into())
    );
    app.wait(100);
    assert_eq!(app.picture(), "40 x 30");
    app.press("down");
    app.wait(50);
    app.press("up");
    app.press("down");
    app.wait(50);
    assert_eq!(app.picture(), "reading");
    app.wait(50);
    assert_eq!(app.picture(), "none");

    // No empty place in the details, but the large view still says what it is.
    assert!(!app.shows("picture") && app.shows("large-icon"));
    app.press("space");
    assert!(app.shows("large") && app.shows("open-file"));
    app.press("right");
    assert_eq!(app.selected(), "b.jpg");
    app.click("previous-file");
    assert_eq!(
        (app.selected(), app.picture()),
        ("a.jpg".into(), "40 x 30".into())
    );
    app.press("i");
    assert_eq!(app.toast(), "a.jpg is ignored for now.");
    assert_eq!(app.selected(), "b.jpg");
    assert!(app.shows("large"));
    app.press("secondary-z");
    assert_eq!(app.selected(), "a.jpg");
    app.press("escape");
    assert!(!app.shows("large"));
    app.press("space");
    // Nothing is left to show after the last one.
    app.press("i");
    app.press("i");
    assert!(!app.shows("large"));
    assert!(app.rows().is_empty());
}

/// The details move only when the answer is known, so they never blink.
#[gpui_kit::test]
fn a_file_without_a_picture_has_no_empty_place(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    let photo = image::RgbImage::new(40, 30);
    for name in ["a.jpg", "c.jpg"] {
        let path = app.path("Phone/Camera").join(name);
        photo
            .save_with_format(path, image::ImageFormat::Png)
            .unwrap();
    }
    fs::write(app.path("Phone/Camera/b.json"), "{}").unwrap();
    fs::remove_file(app.path("Phone/Camera/b.jpg")).unwrap();
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    app.click("filter-missing");
    app.click("as-list");
    assert_eq!(app.rows()[..3], ["a.jpg", "b.json", "c.jpg"]);
    // Nothing is known of the first one yet.
    assert!(!app.shows("picture") && app.shows("large-icon"));
    app.wait(100);
    assert!(app.shows("picture") && !app.shows("large-icon"));
    app.press("down");
    assert_eq!(app.picture(), "reading");
    assert!(app.shows("picture"));
    app.wait(100);
    assert!(!app.shows("picture") && app.shows("large-icon"));
    app.press("down");
    assert_eq!(app.picture(), "reading");
    assert!(!app.shows("picture"));
    app.wait(100);
    assert!(app.shows("picture"));
    // Back to one that is known: at once.
    app.press("up");
    assert!(!app.shows("picture"));
}

#[gpui_kit::test]
fn a_new_scan_reads_the_pictures_again(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("filter-missing");
    app.click("as-list");
    app.wait(100);
    assert_eq!(app.picture(), "none");
    let photo = image::RgbImage::new(4, 3);
    let path = app.path("Phone/Camera/a.jpg");
    photo
        .save_with_format(path, image::ImageFormat::Png)
        .unwrap();
    app.press("f5");
    assert_eq!(
        (app.selected(), app.picture()),
        ("a.jpg".into(), "reading".into())
    );
    app.wait(100);
    assert_eq!(app.picture(), "4 x 3");
}

#[gpui_kit::test]
fn the_sides_can_be_resized(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.cx.simulate_resize(size(px(1440.), px(860.)));
    assert_eq!(app.sides(), (280., Some(320.)));
    let (left, right) = (point(px(280.), px(400.)), point(px(1120.), px(400.)));
    app.pull(left, 30., 1);
    app.pull(right, -50., 1);
    assert_eq!(app.sides(), (310., Some(370.)));
    // The mouse is free again.
    app.mouse(PlatformInput::MouseMove(MouseMoveEvent {
        position: left,
        ..MouseMoveEvent::default()
    }));
    assert_eq!(app.sides(), (310., Some(370.)));
    // A double click goes back to the usual width.
    app.pull(point(px(310.), px(400.)), 0., 2);
    assert_eq!(app.sides(), (280., Some(370.)));
}

/// Two backups of the same phone, with one photo that exists twice in the last one.
fn app_with_backups(cx: &mut TestAppContext) -> App<'_> {
    let mut app = App::open(cx);
    let files = [
        (
            "11",
            &["Old/Camera/a.jpg", "New/Camera/a.jpg", "Sorted/Beach/a.jpg"][..],
        ),
        (
            "222",
            &[
                "Old/Camera/07/b.jpg",
                "New/Camera/07/b.jpg",
                "Sorted/Lake/b.jpg",
            ],
        ),
        (
            "3333",
            &[
                "Old/Camera/07/c.jpg",
                "New/Camera/07/c.jpg",
                "Sorted/Lake/c.jpg",
            ],
        ),
        ("5", &["New/Camera/twice.jpg", "New/Camera/twice (1).jpg"]),
        ("only here", &["New/Camera/z.jpg"]),
    ];
    for (content, paths) in files {
        for path in paths {
            let path = app.path(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
    }
    app.drop_on("cleanup", &["Old", "New"]);
    app
}

impl App<'_> {
    /// What the top of the window says.
    fn title(&mut self) -> String {
        self.read(|w| w.headline_text().0)
    }
}

#[gpui_kit::test]
fn one_scan_answers_both_questions(cx: &mut TestAppContext) {
    let mut app = app_with_backups(cx);
    app.drop_on("reference", &["Sorted"]);
    app.click("scan");
    assert_eq!(app.title(), "3 files are not in Reference");
    app.press("down");
    app.press("down");
    let selected = app.selected();

    app.click("mode-duplicates");
    assert_eq!(app.title(), "19 bytes can be freed");
    assert!(!app.shows("sort-name") && app.shows("kind-both") && !app.shows("filter-safe"));
    // Only the files have a name of their own here: the block of the two backups is closed.
    assert_eq!(app.rows(), ["twice.jpg"]);

    // The keys go from one block to the next, over the lines that only say where they are.
    app.press("home");
    app.press("right");
    app.press("down");
    app.press("right");
    app.press("down");
    assert_eq!(app.selected(), "c.jpg");
    app.press("down");
    app.press("down");
    assert_eq!(app.selected(), "a.jpg");
    app.press("down");
    assert_eq!(app.selected(), "twice.jpg");
    app.press("up");
    app.press("left");
    app.press("left");
    let is_block = app.read(|w| matches!(w.selected, Some(Item::Block(_))) && !w.rows[0].is_open);
    assert!(is_block);

    app.click("kind-cleanup");
    assert_eq!(app.selected(), "twice.jpg");
    assert_eq!(app.answer("twice.jpg"), "Keep one");
    app.click("kind-reference");
    assert!(app.read(|w| w.rows.is_empty()));
    app.click("kind-all");
    app.click("as-files");
    assert_eq!(app.rows(), ["c.jpg", "b.jpg", "a.jpg", "twice.jpg"]);

    // Each question keeps its own place.
    app.click("mode-missing");
    assert_eq!(app.selected(), selected);
    assert_eq!(app.title(), "3 files are not in Reference");
}

#[gpui_kit::test]
fn duplicates_do_not_need_a_reference(cx: &mut TestAppContext) {
    let mut app = app_with_backups(cx);
    assert_eq!(app.title(), "Add a Reference folder");
    assert!(!app.read(MainWindow::can_scan));
    app.click("mode-duplicates");
    assert_eq!(app.title(), "Ready to scan");
    app.click("scan");
    assert_eq!(app.title(), "10 bytes can be freed");
    assert_eq!(app.action(), ScanAction::ScanAgain);
    // Every file would look missing.
    app.click("mode-missing");
    assert_eq!(app.title(), "Add a Reference folder");
    assert!(app.read(|w| w.rows.is_empty()) && !app.shows("rows"));
    assert!(!app.read(MainWindow::can_scan));

    // With other folders, there is something else to find.
    app.drop_on("reference", &["Sorted"]);
    assert_eq!(app.title(), "The folders have changed");
    app.click("scan");
    assert_eq!(app.title(), "3 files are not in Reference");
}

#[gpui_kit::test]
fn ignoring_a_duplicate_keeps_all_its_copies(cx: &mut TestAppContext) {
    let mut app = app_with_backups(cx);
    app.drop_on("reference", &["Sorted"]);
    app.click("scan");
    app.click("mode-duplicates");
    app.click("as-files");
    let rows = app.rows();
    app.press("down");
    assert_eq!(app.selected(), "b.jpg");
    app.press("i");
    let text = app.read(|w| w.toast.as_ref().unwrap().text.clone());
    assert_eq!(text, "b.jpg and its copies are ignored for now (2 files).");
    assert_eq!(app.rows(), ["c.jpg", "a.jpg", "twice.jpg"]);
    assert_eq!(app.selected(), "a.jpg");
    assert_eq!(app.title(), "13 bytes can be freed");
    // The other question follows.
    let ignored = app.read(|w| w.results.as_ref().unwrap().totals().ignored);
    assert_eq!(ignored, 2);
    app.press("secondary-z");
    assert_eq!((app.rows(), app.selected()), (rows, "b.jpg".into()));
    assert_eq!(app.title(), "19 bytes can be freed");
    // A block is not one file: only its files can be ignored.
    app.click("as-blocks");
    app.press("home");
    app.press("i");
    assert_eq!(app.title(), "19 bytes can be freed");
}

/// With the keys, the selected block is entirely on screen, and not only its title.
#[gpui_kit::test]
fn the_keys_show_the_whole_block(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    // Files with 2 to 4 copies, and among them one with more copies than the window can show.
    for file in 0..40 {
        let (copies, size) = match file {
            39 => (60, 2),
            _ => (2 + file % 3, 100 - file),
        };
        for copy in 0..copies {
            let path = app.path(&format!("Old/{copy}/{file}.jpg"));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![1; size]).unwrap();
        }
    }
    app.drop_on("cleanup", &["Old"]);
    app.click("mode-duplicates");
    app.click("scan");
    app.click("as-files");
    app.cx.simulate_resize(size(px(1000.), px(640.)));

    let mut tall = 0;
    let keys = ["down"; 39].iter().chain(&["up"; 39]);
    for key in keys.chain(&["end", "home", "pagedown", "pageup"]) {
        app.press(key);
        let lines = app.read(|w| {
            let is_selected = |row: &crate::results::Row| Some(row.item.owner()) == w.selected;
            let first = w.rows.iter().position(is_selected).unwrap();
            first
                ..first
                    + w.rows[first..]
                        .iter()
                        .take_while(|r| is_selected(r))
                        .count()
        });
        let (list, title, last) = app.cx.update(|window, cx| {
            window.render_frame(cx);
            let line = |line: usize| Some(window.try_find(("duplicates", line))?.bounds());
            let list = window.find("rows").bounds();
            (list, line(lines.start).unwrap(), line(lines.end - 1))
        });
        assert!(title.top() > list.top(), "{key}");
        match last {
            // There is even room for the frame around it.
            Some(last) if lines.len() < 10 => assert!(last.bottom() < list.bottom(), "{key}"),
            // When it cannot be entirely there, its title comes first.
            _ => {
                assert!(
                    lines.len() > 50 && title.top() < list.top() + px(20.),
                    "{key}"
                );
                tall += 1;
            }
        }
    }
    // Once on the way down, and once on the way up.
    assert_eq!(tall, 2);
}

/// They are only shown to know that they exist.
#[gpui_kit::test]
fn copies_in_reference_only_come_last(cx: &mut TestAppContext) {
    let mut app = app_with_backups(cx);
    for folder in ["Beach", "Lake"] {
        fs::write(app.path(&format!("Sorted/{folder}/r.jpg")), "much larger").unwrap();
    }
    app.drop_on("reference", &["Sorted"]);
    app.click("scan");
    app.click("mode-duplicates");
    app.click("as-files");
    app.press("down");
    assert!(app.shows("ignore-selected"));
    app.press("end");
    assert_eq!(app.selected(), "r.jpg");
    assert_eq!(app.answer("r.jpg"), "Always kept");
    assert!(!app.shows("ignore-selected"));
    let rows = app.rows();
    app.press("i");
    assert_eq!(app.rows(), rows);
    assert_eq!(app.title(), "19 bytes can be freed");
}

#[gpui_kit::test]
fn duplicates_follow_the_scan(cx: &mut TestAppContext) {
    let mut app = app_with_video(cx);
    app.click("mode-duplicates");
    let (tell, results, _) = slow_scan(&mut app);
    app.begins(&tell, results);
    assert_eq!(app.title(), "12 bytes can be freed so far");
    assert_eq!(app.answer("v.mp4"), "Checking…");
    let from = app.read(|w| {
        let twins = &w.results.as_ref().unwrap().report().twins;
        let from = twins.iter().position(|sets| !sets[0].is_sure).unwrap();
        (from, twins[from].clone())
    });
    // The rows stay where they are when the answers come.
    let rows = app.read(|w| w.rows.clone());
    let (from, mut sets) = from;
    sets[0].is_sure = true;
    tell.send(Message::Twins(from, vec![sets])).unwrap();
    app.wait(100);
    assert_eq!(app.answer("v.mp4"), "✓ Safe to delete");
    assert_eq!(app.title(), "300.0 KB can be freed so far");
    assert!(app.read(|w| w.rows == rows && w.mode == Mode::Duplicates));

    app.click("pause");
    assert_eq!(app.title(), "300.0 KB can be freed so far");
    let note = app.read(|w| w.headline_text().1);
    assert_eq!(note, "Paused at 0%.");
    app.click("resume");
    assert_eq!(app.title(), "300.0 KB can be freed");
    assert_eq!(app.action(), ScanAction::ScanAgain);
}
