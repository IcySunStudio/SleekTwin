//! Deleting on a drive that has no Recycle Bin, such as a USB stick.

use sleektwin_core::{BIN, Destination, Left};

use super::*;
use crate::delete::What;
use crate::store::Settings;
use crate::trash::{Goal, Trash, pretend};
use crate::window::Change;

impl App<'_> {
    /// As if this folder was on a USB stick. To do before the scan.
    fn on_a_stick(&self, folder: &str, trash: &str) {
        let trash = Destination::OwnTrash(self.path(trash));
        pretend::that(self.path(folder), trash);
    }

    /// A phone on a stick, after a scan.
    fn stick(cx: &mut TestAppContext) -> App<'_> {
        let mut app = App::open(cx);
        app.on_a_stick("Phone", "SleekTwin Trash");
        app.drop_on("cleanup", &["Phone"]);
        app.drop_on("reference", &["Photos"]);
        app.click("scan");
        app
    }

    /// What the left side says that there is to delete by hand.
    fn left(&mut self) -> Vec<(PathBuf, Left)> {
        let left = self.read(|w| {
            let left = w.trashes.left.iter();
            left.map(|(trash, left)| (trash.shown.clone(), *left))
                .collect::<Vec<_>>()
        });
        assert_eq!(self.shows("trash-left"), !left.is_empty());
        left
    }

    /// The user comes back from the file explorer.
    fn come_back(&mut self) {
        self.cx.deactivate_window();
        self.cx.update(|window, _| window.activate_window());
        self.cx.run_until_parked();
    }
}

fn left(files: u64, bytes: u64) -> Left {
    Left { files, bytes }
}

#[gpui_kit::test]
fn the_files_go_to_a_folder_next_to_it(cx: &mut TestAppContext) {
    let mut app = App::stick(cx);
    let old = app.item("Phone/Old");
    assert_eq!(
        app.read(|w| w.bin_label(What::Safe(old))),
        "Move the folder to SleekTwin Trash…"
    );
    app.tick("Phone/Old");
    assert_eq!(app.read(|w| w.ticks.goal), Goal::OwnTrash);
    app.click("delete-ticked");
    let trash = app.path("SleekTwin Trash");
    let to = app.deleting(|d| d.to.clone());
    assert_eq!((to.len(), to[0].files, to[0].bytes), (1, 1, 6));
    assert_eq!(to[0].trash.as_ref().unwrap().shown, trash);
    // Nothing is made before the user agrees.
    assert!(!trash.exists());
    app.click("start-delete");
    assert_eq!(app.delete_done(|d| (d.moved, d.failed.len())), (1, 0));
    assert!(app.exists("SleekTwin Trash/Phone/Old/d.jpg") && !app.exists("Phone/Old"));
    assert!(app.in_bin().is_empty());
    assert!(app.shows("show-trash") && !app.shows("open-bin"));
    app.click("close-delete");
    let top = app.read(|w| {
        w.last_change()
            .map(|(said, change)| (said.to_string(), change))
    });
    let said = "d.jpg moved to SleekTwin Trash".to_string();
    assert_eq!(top, Some((said, Change::InTrash(trash.clone()))));
    assert!(app.shows("show-trash-last") && !app.shows("open-bin-last"));

    // The reminder follows what the user does with this folder.
    assert_eq!(app.left(), [(trash.clone(), left(1, 6))]);
    app.click("scan");
    assert_eq!(app.rows(), ["Phone", "Camera"]);
    app.tick("Phone/Camera");
    app.click("delete-ticked");
    app.click("start-delete");
    app.click("close-delete");
    assert_eq!(app.left(), [(trash.clone(), left(2, 12))]);
    fs::remove_file(app.path("SleekTwin Trash/Phone/Old/d.jpg")).unwrap();
    app.come_back();
    assert_eq!(app.left(), [(trash.clone(), left(1, 6))]);
    fs::remove_dir_all(&trash).unwrap();
    app.come_back();
    assert!(app.left().is_empty());
    assert!(app.read(|w| w.trashes.places.is_empty()));
}

#[gpui_kit::test]
fn one_file_comes_back_with_undo(cx: &mut TestAppContext) {
    let mut app = App::stick(cx);
    app.click("as-list");
    let file = app.item("Phone/Camera/c.jpg");
    assert_eq!(
        app.read(|w| w.bin_label(What::Safe(file))),
        "Move to SleekTwin Trash"
    );
    app.read(|w| assert!(w.trashes.places.is_empty()));
    app.window.update_in(app.cx, |w, window, cx| {
        w.delete(What::Safe(file), window, cx);
    });
    app.cx.run_until_parked();
    assert!(app.exists("SleekTwin Trash/Phone/Camera/c.jpg"));
    let text = app.read(|w| w.toast.as_ref().unwrap().text.to_string());
    assert_eq!(text, "c.jpg moved to SleekTwin Trash.");
    assert_eq!(app.left().len(), 1);
    app.press("secondary-z");
    assert!(app.exists("Phone/Camera/c.jpg") && !app.exists("SleekTwin Trash"));
    assert!(app.left().is_empty());
}

#[gpui_kit::test]
fn each_drive_has_its_own_place(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.add_file("Card/DCIM/1.jpg", "sorted");
    app.add_file("Card/2.jpg", "something else");
    app.on_a_stick("Card", "SleekTwin Trash");
    app.drop_on("cleanup", &["Phone", "Card"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    // Each row knows where its files go.
    let label = |app: &mut App, name: &str| {
        let item = app.item(name);
        app.read(|w| w.bin_label(What::Safe(item)))
    };
    assert_eq!(
        label(&mut app, "Phone"),
        format!("Move 2 safe files to {BIN}…")
    );
    assert_eq!(
        label(&mut app, "Card"),
        "Move the folder to SleekTwin Trash…"
    );
    app.click("choose-safe");
    assert_eq!(app.read(|w| (w.ticks.files, w.ticks.goal)), (4, Goal::Both));
    app.tick("Phone");
    assert_eq!(
        app.read(|w| (w.ticks.files, w.ticks.goal)),
        (2, Goal::OwnTrash)
    );
    app.tick("Phone");
    app.click("delete-ticked");
    let to = app.deleting(|d| {
        d.to.iter()
            .map(|to| (to.trash.is_some(), to.files))
            .collect::<Vec<_>>()
    });
    assert_eq!(to, [(false, 2), (true, 2)]);
    app.click("start-delete");
    assert_eq!(
        app.delete_done(|d| (d.moved, d.to.len(), d.failed.len())),
        (4, 2, 0)
    );
    assert!(app.shows("show-trash") && app.shows("open-bin"));
    app.click("close-delete");
    assert!(!app.exists("Card") && app.exists("SleekTwin Trash/Card/DCIM/1.jpg"));
    assert!(!app.exists("Phone/Old") && !app.exists("SleekTwin Trash/Phone"));
    let top = app.read(|w| {
        w.last_change()
            .map(|(said, change)| (said.to_string(), change))
    });
    assert_eq!(top, Some(("4 files moved".to_string(), Change::InBin)));
    assert_eq!(app.left().len(), 1);
}

/// It is the longest confirmation.
#[gpui_kit::test]
fn the_buttons_stay_in_sight_in_a_small_window(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    for name in ["1", "2", "3", "4", "5"] {
        app.add_file(&format!("Card/{name}/1.jpg"), "sorted");
    }
    app.add_file("Card/only here.jpg", "nowhere else");
    app.on_a_stick("Card", "SleekTwin Trash");
    app.drop_on("cleanup", &["Phone", "Card"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    app.click("choose-safe");
    app.click("delete-ticked");
    for height in [600., 900.] {
        let size = gpui_kit::size(px(960.), px(height));
        app.cx.simulate_resize(size);
        let (window, button, content) = app.cx.update(|window, cx| {
            window.render_frame(cx);
            let bounds = |id: &'static str| window.find(id).bounds();
            (
                bounds("delete"),
                bounds("start-delete"),
                bounds("delete-content"),
            )
        });
        assert!(window.bottom() <= size.height && button.bottom() < window.bottom());
        assert!(content.bottom() < button.top());
    }
}

/// In Duplicates, the copies of one file can be on two drives.
#[gpui_kit::test]
fn copies_on_two_drives(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.add_file("Card/c.jpg", "sorted");
    app.on_a_stick("Card", "SleekTwin Trash");
    app.drop_on("cleanup", &["Phone", "Card"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    app.click("mode-duplicates");
    let set = app.read(|w| w.rows[0].item.owner());
    let Item::Set(id) = set else {
        panic!("one file, in one block");
    };
    let window = app.window.clone();
    window.update(app.cx, |window, cx| window.tick(set, false, cx));
    assert_eq!(app.read(|w| (w.ticks.files, w.ticks.goal)), (3, Goal::Both));
    let say = |app: &mut App, item| {
        app.read(|w| {
            let choice = w.results.as_ref().unwrap().choice(item, false);
            Some(choice?.1)
        })
    };
    assert_eq!(say(&mut app, set).unwrap(), "✓ 3 selected");
    // With the one of Reference, where nothing goes.
    let copies: Vec<_> = (0..4)
        .map(|copy| say(&mut app, Item::Copy(id, copy)))
        .collect();
    let bin = format!("✓ To {BIN}");
    let to = |words: &str| {
        copies
            .iter()
            .filter(|copy| copy.as_deref() == Some(words))
            .count()
    };
    assert_eq!((to(&bin), to("✓ To SleekTwin Trash")), (2, 1), "{copies:?}");
    // Without the one of the stick.
    let is_own = |copy: &Option<String>| copy.as_deref() == Some("✓ To SleekTwin Trash");
    let card = Item::Copy(id, copies.iter().position(is_own).unwrap());
    window.update(app.cx, |window, cx| window.tick(card, false, cx));
    assert_eq!(say(&mut app, set).unwrap(), format!("✓ 2 to {BIN}"));
}

#[gpui_kit::test]
fn a_whole_drive_keeps_it_inside(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.add_file("Card/DCIM/1.jpg", "sorted");
    app.on_a_stick("Card", "Card/SleekTwin Trash");
    app.drop_on("cleanup", &["Card"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    app.tick("Card");
    app.click("delete-ticked");
    // The drive is not empty afterwards, so there is nothing to ask.
    assert!(app.deleting(|d| d.emptied.is_empty()));
    app.click("start-delete");
    app.click("close-delete");
    assert!(app.exists("Card/SleekTwin Trash/DCIM/1.jpg") && !app.exists("Card/DCIM"));
    assert_eq!(app.left().len(), 1);

    // It is not a missing file, nor something to delete again.
    app.add_file("Card/2.jpg", "something else");
    app.click("scan");
    assert_eq!(app.headline().unwrap(), "Everything left is in Reference");
    app.click("filter-ignored");
    assert_eq!(app.answer("SleekTwin Trash"), "To delete yourself");
}

#[gpui_kit::test]
fn nothing_can_go_from_a_drive_that_cannot_be_written(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.add_file("Card/1.jpg", "sorted");
    pretend::that(app.path("Card"), Destination::Nowhere);
    app.drop_on("cleanup", &["Phone", "Card"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    app.click("choose-safe");
    app.click("delete-ticked");
    assert_eq!(
        app.deleting(|d| (d.count(), d.stuck.clone().unwrap().0)),
        (2, 1)
    );
    assert!(app.shows("stuck"));
    app.click("start-delete");
    assert_eq!(app.delete_done(|d| (d.moved, d.failed.len())), (2, 0));
    app.click("close-delete");
    app.click("choose-safe");
    app.click("delete-ticked");
    assert!(!app.shows("start-delete") && app.exists("Card/1.jpg"));
}

#[gpui_kit::test]
fn the_reminder_is_still_there_the_next_day(cx: &mut TestAppContext) {
    let disk = tempfile::tempdir().unwrap();
    let store = Store::at(disk.path().join("settings.json"));
    let trash = |name: &str| {
        let path = disk.path().join(name).join("SleekTwin Trash");
        Trash {
            shown: path.clone(),
            real: path,
        }
    };
    let [there, gone, away] = ["there", "gone", "away"].map(trash);
    fs::create_dir_all(&there.real).unwrap();
    fs::write(there.real.join("a.jpg"), "photo").unwrap();
    fs::create_dir(disk.path().join("gone")).unwrap();
    let settings = Settings {
        trashes: vec![there.clone(), gone, away.clone()],
        ..Settings::default()
    };
    store.save(&settings).unwrap();
    let mut app = App::open_with(Store::at(disk.path().join("settings.json")), cx);
    app.cx.run_until_parked();
    assert_eq!(app.left(), [(there.shown.clone(), left(1, 5))]);
    // The stick that is not there may come back.
    assert_eq!(store.load().trashes, [there, away]);
}
