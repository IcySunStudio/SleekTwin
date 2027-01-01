//! A newer version is available.

use super::*;
use crate::updates::pretend;

fn store(folder: &TempDir) -> Store {
    let mut store = Store::at(folder.path().join("settings.json"));
    store.cache = Some(folder.path().to_path_buf());
    store
}

#[gpui_kit::test]
fn a_dot_says_that_there_is_a_newer_version(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    pretend::publishes(Some("v99.1.0"));
    let mut app = App::open_with(store(&folder), cx);
    app.cx.run_until_parked();
    assert_eq!(pretend::asked(), 1);
    assert!(app.shows("new-version") && !app.shows("toast"));
    assert_eq!(app.read(|w| w.updates.newer()).as_deref(), Some("99.1.0"));
    app.click("open-about");
    app.click(("open-page", 0usize));
    let page = "https://github.com/IcySunStudio/SleekTwin/releases";
    assert_eq!(app.cx.opened_url().as_deref(), Some(page));

    // Nothing more once it is off, now and later.
    app.click("tell-updates");
    assert!(!app.shows("new-version"));
    assert!(store(&folder).load().no_updates);
    pretend::a_day_later(folder.path());
    let app = App::open_with(store(&folder), cx);
    app.cx.run_until_parked();
    assert_eq!(pretend::asked(), 1);

    // It asks as soon as it is on again.
    let mut app = app;
    assert!(!app.shows("new-version"));
    app.click("open-about");
    app.click("tell-updates");
    assert_eq!(pretend::asked(), 2);
    assert!(app.shows("new-version"));
    assert!(!store(&folder).load().no_updates);
}

#[gpui_kit::test]
fn it_asks_once_a_day(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    // Offline: it asks again at the next start.
    for asked in 1..=2 {
        let mut app = App::open_with(store(&folder), cx);
        app.cx.run_until_parked();
        assert_eq!(pretend::asked(), asked);
        assert!(!app.shows("new-version") && !app.shows("toast"));
    }
    // There is an answer now, even if nothing is published. It is enough for the day.
    pretend::publishes(None);
    for _ in 0..2 {
        let app = App::open_with(store(&folder), cx);
        app.cx.run_until_parked();
        assert_eq!(pretend::asked(), 3);
    }
    pretend::publishes(Some("v99.0.0"));
    pretend::a_day_later(folder.path());
    for _ in 0..2 {
        let mut app = App::open_with(store(&folder), cx);
        app.cx.run_until_parked();
        assert_eq!(pretend::asked(), 4);
        // The second time, from what it already knows.
        assert!(app.shows("new-version"));
    }
}
