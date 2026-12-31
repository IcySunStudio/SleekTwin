use std::process::Command;

use super::*;

const HOW: &str = "SLEEKTWIN_TEST_FAILS";
const WHERE: &str = "SLEEKTWIN_TEST_FOLDER";

/// Really fails, in another program: what happens then is for the whole program. Gives the folder of the report.
fn fails(how: &str) -> tempfile::TempDir {
    let folder = crate::test_folder();
    let ended = Command::new(env::current_exe().unwrap())
        .args(["--exact", "crash::tests::in_another_program", "--ignored"])
        .env(HOW, how)
        .env(WHERE, folder.path().join("new"))
        .output()
        .unwrap();
    let is_ok = ["a work", "expected", "unseen"].contains(&how);
    assert_eq!(ended.status.success(), is_ok, "{how}: {ended:?}");
    folder
}

#[test]
#[ignore = "started by the other tests"]
fn in_another_program() {
    let (Ok(how), Some(folder)) = (env::var(HOW), env::var_os(WHERE)) else {
        return;
    };
    watch(Some(folder.into()));
    if how != "no window" {
        has_window();
    }
    let elsewhere = || std::thread::spawn(|| panic!("the reason")).join();
    match &how[..] {
        "the window" | "no window" => panic!("the reason"),
        "during" => {
            state().during.push("a scan");
            panic!("the reason");
        }
        // As a file that is read by another thread than the scan.
        "a work" => {
            let done = during("a scan", || elsewhere().expect("a consequence"));
            let report = done.unwrap_err();
            assert!(report.text.contains("the reason"), "{report:?}");
            assert!(state().first.is_none() && state().during.is_empty());
            assert_eq!(during("a copy", || 3), Ok(3));
            end();
        }
        "expected" => {
            assert_eq!(expected(|| panic!("a damaged photo")), None::<()>);
            assert_eq!(expected(|| 3), Some(3));
            end();
        }
        "unseen" => {
            elsewhere().unwrap_err();
            end();
        }
        _ => unreachable!(),
    }
}

#[test]
fn the_next_start_says_it_once() {
    let folder = fails("during");
    let folder = folder.path().join("new");
    let (report, is_new) = last(&folder).unwrap();
    assert!(is_new);
    assert_eq!(report.title, "SleekTwin closed unexpectedly");
    let when = report.when();
    assert!(
        when.starts_with("Today at ") && when.ends_with(", during a scan."),
        "{when}"
    );
    let lines: Vec<&str> = report.text.lines().collect();
    assert_eq!(lines[0], format!("SleekTwin {VERSION}"));
    let system = if cfg!(windows) { "Windows 1" } else { "Linux" };
    assert!(lines[1].contains(env::consts::ARCH), "{report:?}");
    assert!(
        cfg!(not(windows)) || lines[1].starts_with(system),
        "{report:?}"
    );
    assert!(lines[2].contains(", open for "), "{report:?}");
    assert_eq!(lines[3..6], ["During a scan", "", "the reason"]);
    let place = lines[6];
    assert!(
        place.starts_with("crates/app/src/crash/tests.rs, line "),
        "{place}"
    );
    assert_eq!(lines.len(), 7);

    // It stays, for the window about the app.
    assert_eq!(last(&folder), Some((report, false)));
    // The window will say it.
    assert!(!folder.join(TEXT).exists());
}

/// Nobody would know why otherwise.
#[test]
fn without_a_window_the_report_opens_by_itself() {
    let folder = fails("no window");
    let folder = folder.path().join("new");
    let text = fs::read_to_string(folder.join(TEXT)).unwrap();
    assert!(text.starts_with("SleekTwin could not open\n\nNothing has been sent"));
    assert!(
        text.contains(PAGE) && text.contains("\nthe reason\n"),
        "{text}"
    );
    assert!(folder.join(TEXT).with_extension("opened").exists());
    // It has been said.
    assert!(!last(&folder).unwrap().1);
}

#[test]
fn a_work_that_fails_does_not_look_like_the_end_of_the_app() {
    let folder = fails("a work");
    let (report, is_new) = last(&folder.path().join("new")).unwrap();
    assert!(!is_new);
    assert_eq!(report.title, "The scan stopped by itself");
    // The reason comes first.
    let (first, then) = report.text.split_once("\n\nThen\n\n").unwrap();
    assert!(first.contains("\nthe reason\n"), "{first}");
    assert!(
        then.contains("\na consequence") && !then.contains("Then"),
        "{then}"
    );
}

#[test]
fn a_damaged_photo_leaves_no_report() {
    let folder = fails("expected");
    assert_eq!(last(&folder.path().join("new")), None);
}

/// The app was closed by the user after it.
#[test]
fn a_problem_that_closed_nothing_is_not_said_at_the_next_start() {
    let folder = fails("unseen");
    let (report, is_new) = last(&folder.path().join("new")).unwrap();
    assert!(!is_new);
    assert_eq!(report.title, "Something went wrong");
}

#[test]
fn an_older_report_gives_its_day() {
    let folder = tempfile::tempdir().unwrap();
    pretend::closed(folder.path());
    let (mut report, _) = last(folder.path()).unwrap();
    report.at -= 48 * 3600;
    report.during = None;
    let when = report.when();
    assert!(
        !when.contains("oday") && when.contains(" at ") && when.ends_with('.'),
        "{when}"
    );

    // A damaged report, or none.
    fs::write(folder.path().join(FILE), "{").unwrap();
    assert_eq!(last(folder.path()), None);
    assert_eq!(last(&folder.path().join("none")), None);
}

#[test]
fn the_name_of_the_user_is_not_there() {
    for (text, expected) in [
        (
            "no such file: /home/ann/Photos",
            "no such file: /home/[user]/Photos",
        ),
        (
            r"C:\Users\ann\Photos\ann.jpg",
            r"C:\Users\[user]\Photos\[user].jpg",
        ),
        (r#""C:\\Users\\ann\\a""#, r#""C:\\Users\\[user]\\a""#),
        (
            "/media/ann/Disk and /home/ann",
            "/media/[user]/Disk and /home/[user]",
        ),
        // Something else.
        ("/home/anna/annex, by ann", "/home/anna/annex, by ann"),
    ] {
        assert_eq!(without_name(text, "ann"), expected);
        assert_eq!(without_name(text, ""), text);
    }
}

#[test]
fn a_place_is_the_same_on_every_computer() {
    for (file, expected) in [
        (
            r"crates\app\src\window.rs",
            "crates/app/src/window.rs, line 7",
        ),
        (
            "/home/ann/.cargo/registry/src/index.crates.io-19/gpui-0.3.0/src/app.rs",
            "gpui-0.3.0/src/app.rs, line 7",
        ),
    ] {
        assert_eq!(place(file, 7), expected);
    }
}
