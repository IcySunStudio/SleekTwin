//! Deleting in a folder that a service such as OneDrive keeps online too.

use sleektwin_core::BIN;

use super::*;
use crate::delete::What;
use crate::synced::{pretend, warning};

impl App<'_> {
    /// The words of the confirmation about it.
    fn warning(&mut self) -> Option<String> {
        let words = self.deleting(|d| warning(&d.online, d.count()));
        assert_eq!(self.shows("online"), words.is_some());
        words
    }
}

#[gpui_kit::test]
fn the_confirmation_says_so(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.add_file("Cloud/Card/DCIM/1.jpg", "sorted");
    app.add_file("Cloud/Card/only here.jpg", "nowhere else");
    pretend::that(app.path("Cloud"), "OneDrive");
    app.drop_on("cleanup", &["Phone", "Cloud/Card"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    let words = "Card is in a OneDrive folder".to_string();

    // Not for what is elsewhere.
    app.tick("Phone");
    app.click("delete-ticked");
    assert_eq!(app.warning(), None);
    app.click("cancel-delete");
    app.tick("Cloud/Card");
    app.click("delete-ticked");
    assert_eq!(app.warning(), Some(words.clone()));
    app.click("cancel-delete");
    app.tick("Phone");
    app.click("delete-ticked");
    assert_eq!(app.warning(), Some(words.clone()));
    // It is only a warning. The results of after know it too.
    app.click("start-delete");
    assert_eq!(app.delete_done(|d| (d.moved, d.failed.len())), (1, 0));
    app.click("close-delete");
    assert!(!app.exists("Cloud/Card/DCIM") && app.exists("Phone/Old/d.jpg"));

    // A file without a copy has a confirmation of its own.
    let only = app.item("Cloud/Card/only here.jpg");
    let window = app.window.clone();
    app.cx.update(|w, cx| {
        window.update(cx, |this, cx| this.delete(What::Anyway(only), w, cx));
    });
    assert!(app.shows("lost"));
    assert_eq!(app.warning(), Some(words));
}

#[gpui_kit::test]
fn a_synced_folder_inside_the_chosen_one(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.add_file("Phone/Cloud/1.jpg", "sorted");
    pretend::that(app.path("Phone/Cloud"), "OneDrive");
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    app.tick("Phone");
    app.click("delete-ticked");
    let words = "1 of these 3 files is in a OneDrive folder";
    assert_eq!(app.warning().as_deref(), Some(words));
}

/// There is no confirmation for it, so the message says it.
#[gpui_kit::test]
fn a_single_file_says_it_afterwards(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    pretend::that(app.path("Phone/Old"), "OneDrive");
    app.drop_on("cleanup", &["Phone"]);
    app.drop_on("reference", &["Photos"]);
    app.click("scan");
    app.click("as-list");
    let mut say = |name: &str| {
        let file = app.item(name);
        let window = app.window.clone();
        app.cx.update(|w, cx| {
            window.update(cx, |this, cx| this.delete(What::Safe(file), w, cx));
        });
        app.cx.run_until_parked();
        app.read(|w| w.toast.as_ref().unwrap().text.to_string())
    };
    let moved = |name: &str| format!("{name} moved to the {BIN}.");
    assert_eq!(say("Phone/Camera/c.jpg"), moved("c.jpg"));
    let online = moved("d.jpg") + " It may also be deleted online.";
    assert_eq!(say("Phone/Old/d.jpg"), online);
}
