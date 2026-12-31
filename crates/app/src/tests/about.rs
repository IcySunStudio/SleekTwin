//! The window about the app.

use super::*;

#[gpui_kit::test]
fn it_opens_from_the_logo_and_from_the_button(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    assert!(!app.shows("about"));
    for id in ["app-name", "open-about"] {
        app.click(id);
        assert!(app.shows("about"), "{id}");
        app.click("close-about");
        assert!(!app.shows("about"));
    }
    app.click("app-name");
    // The other keys wait: this one would hide a file.
    let selected = app.selected();
    app.press("down");
    app.press("i");
    assert!(app.shows("about"));
    assert_eq!(app.selected(), selected);
    app.press("escape");
    assert!(!app.shows("about"));
}

/// The title bar stays there during a confirmation.
#[gpui_kit::test]
fn it_can_be_over_another_window(cx: &mut TestAppContext) {
    let mut app = App::with_results(cx);
    app.tick("Phone/Old");
    app.click("delete-ticked");
    app.click("open-about");
    assert!(app.shows("about") && app.shows("delete"));
    // One at a time, from the one in front. The files are still there.
    app.press("enter");
    app.press("escape");
    assert!(!app.shows("about") && app.shows("delete"));
    app.press("escape");
    assert!(!app.shows("delete") && app.exists("Phone/Old/d.jpg"));
}

#[gpui_kit::test]
fn its_pages_open(cx: &mut TestAppContext) {
    let mut app = App::open(cx);
    app.click("app-name");
    let project = "https://github.com/IcySunStudio/SleekTwin";
    for (i, page) in ["releases", "issues/new"].into_iter().enumerate() {
        app.click(("open-page", i));
        assert_eq!(app.cx.opened_url(), Some(format!("{project}/{page}")));
    }
    // There is no folder for the file.
    app.click(("open-page", 2usize));
    assert_eq!(app.cx.opened_path(), None);
    let text = app.read(|w| w.toast.as_ref().unwrap().text.to_string());
    assert!(
        text.starts_with("The licenses could not be opened"),
        "{text}"
    );

    let folder = app.path("cache");
    app.window.update(app.cx, |window, _| {
        window.store.cache = Some(folder.clone())
    });
    app.click("app-name");
    app.click(("open-page", 2usize));
    let file = folder.join("SleekTwin licenses.txt");
    assert_eq!(app.cx.opened_path().as_ref(), Some(&file));
    let text = fs::read_to_string(file).unwrap();
    assert!(text.starts_with("SleekTwin\nCopyright (c) 2026 IcySun Studio"));
}
