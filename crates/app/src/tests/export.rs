//! Saving the list as a file.

use super::*;

impl App<'_> {
    /// Answers the window of the system that asks where to save. Gives the name that it proposed.
    fn save_as(&mut self, path: Option<PathBuf>) -> PathBuf {
        let mut folder = PathBuf::new();
        self.cx.simulate_new_path_selection(|proposed| {
            folder = proposed.to_path_buf();
            path
        });
        // The file is written on another thread.
        self.cx.run_until_parked();
        folder
    }
}

#[gpui_kit::test]
fn the_list_can_be_saved(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    let list = app.path("Photos").join("list.csv");
    app.click("export");
    app.save_as(Some(list.clone()));
    assert_eq!(app.toast(), "4 rows saved in list.csv.");
    assert!(app.shows("show-saved") && !app.shows("undo"));
    let text = fs::read_to_string(&list).unwrap();
    assert_eq!(text.lines().count(), 5);
    assert!(text.contains("a.jpg") && text.contains("d.jpg"));

    // Only what is on screen, and it starts in the same folder.
    app.click("filter-missing");
    app.click("export");
    let folder = app.save_as(Some(list.clone()));
    assert_eq!(folder, app.path("Photos"));
    assert_eq!(app.toast(), "2 rows saved in list.csv.");
    let text = fs::read_to_string(&list).unwrap();
    assert!(text.contains("a.jpg") && !text.contains("d.jpg"));

    app.click("mode-duplicates");
    app.click("export");
    app.save_as(Some(list.clone()));
    assert_eq!(app.toast(), "3 rows saved in list.csv.");
}

#[gpui_kit::test]
fn a_list_that_is_not_saved(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("export");
    app.save_as(None);
    assert_eq!(app.toast(), "");

    app.click("export");
    let nowhere = app.path("Not there").join("list.csv");
    app.save_as(Some(nowhere));
    let toast = app.toast();
    assert!(
        toast.starts_with("list.csv could not be saved: "),
        "{toast}"
    );
    assert!(!app.shows("show-saved"));

    // The folders are changed while the window of the system is open.
    app.click("export");
    app.drop_on("cleanup", &["Photos/2026"]);
    let list = app.path("Photos").join("list.csv");
    app.save_as(Some(list.clone()));
    assert!(!list.exists());
}

#[gpui_kit::test]
fn an_empty_list_is_not_saved(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.click("filter-ignored");
    app.click("export");
    assert!(!app.cx.did_prompt_for_new_path());
}
