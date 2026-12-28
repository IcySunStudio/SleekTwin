use std::fs;

use super::{Destination, folder_names, listed, plan};
use crate::results::Results;
use crate::session::{How, Place, Session, Side};
use crate::views::copy::summary;

use super::Done;

#[test]
fn each_cleanup_folder_has_its_own_name() {
    let names = |folders: &[&str]| {
        let mut session = Session::default();
        for folder in folders {
            let place = Place {
                shown: folder.into(),
                real: folder.into(),
                is_folder: true,
            };
            session.add(Side::Cleanup, place, How::Button);
        }
        folder_names(&session)
    };
    let names_of_three = names(&["/backup/2025/Phone", "/backup/2026/phone", "/other/Tablet"]);
    assert_eq!(names_of_three, ["Phone", "phone (2)", "Tablet"]);
    // A whole drive.
    assert_eq!(names(&["/"]), ["Cleanup"]);
    #[cfg(windows)]
    assert_eq!(names(&[r"E:\"]), ["E"]);
    #[cfg(unix)]
    assert_eq!(names(&["/backup/a: b?", "/backup/end."]), ["a b", "end"]);
}

/// A phone, some photos, and something in between.
fn session(folder: &tempfile::TempDir) -> Session {
    let mut session = Session::default();
    for (side, name) in [(Side::Cleanup, "Phone"), (Side::Reference, "Photos")] {
        let path = folder.path().join(name);
        fs::create_dir_all(&path).unwrap();
        session.add(side, Place::find(&path).unwrap(), How::Button);
    }
    session
}

#[test]
fn the_last_folder_is_proposed_while_it_makes_sense() {
    let disk = tempfile::tempdir().unwrap();
    let root = disk.path().canonicalize().unwrap();
    let session = session(&disk);
    let listed = listed(&session);
    let first = |last: Option<&str>| {
        let last = last.map(|name| root.join(name));
        let folder = Destination::first(&session, last.as_deref(), &listed).unwrap();
        assert_eq!(folder.problem, None);
        let inside = folder.path.strip_prefix(&root).unwrap().to_path_buf();
        (
            inside.display().to_string().replace('\\', "/"),
            folder.is_new,
        )
    };
    let usual = ("Photos/To sort".to_string(), true);
    assert_eq!(first(None), usual);
    // It was deleted, or renamed: it will be made again.
    assert_eq!(first(Some("Photos/New")), ("Photos/New".into(), true));
    fs::create_dir(root.join("Photos/New")).unwrap();
    assert_eq!(first(Some("Photos/New")), ("Photos/New".into(), false));
    // From another Reference folder, that is not there any more.
    assert_eq!(first(Some("Other")), usual);
    assert_eq!(first(Some("Other/Deep/Folder")), usual);
    assert_eq!(first(Some("Phone")), usual);
}

#[test]
fn why_a_folder_is_refused() {
    let disk = tempfile::tempdir().unwrap();
    let root = disk.path().canonicalize().unwrap();
    let mut session = session(&disk);
    session.ignore(
        Side::Reference,
        0,
        &root.join("Photos").join("Private"),
        false,
    );
    let listed = listed(&session);
    let problem = |name: &str| Destination::new(root.join(name), &listed).problem;
    assert_eq!(problem("Photos"), None);
    for (name, why) in [
        ("Other", "This folder is not in Reference"),
        ("Phone/Camera", "This folder is not in Reference"),
        ("Photos/$RECYCLE.BIN", "This folder is in a recycle bin"),
        ("Photos/Private/a", "This folder is ignored"),
    ] {
        let expected = format!("{why}, so the copies would not count.");
        assert_eq!(problem(name), Some(expected), "{name}");
    }
}

fn results(session: &Session) -> Results {
    let folders = |side| session.folders(side).iter().map(|f| f.real.clone());
    let options = sleektwin_core::Options {
        cleanup: folders(Side::Cleanup).collect(),
        reference: folders(Side::Reference).collect(),
        ignore: session.rules(),
        threads: 2,
        duplicates: true,
        skip_hidden: false,
        cache: None,
    };
    let report = sleektwin_core::check(&options, &Default::default()).unwrap();
    Results::new(session.clone(), report)
}

#[test]
fn a_file_whose_copy_would_not_count_is_left_out() {
    let disk = tempfile::tempdir().unwrap();
    let session = session(&disk);
    let phone = session.folders(Side::Cleanup)[0].real.clone();
    let photos = session.folders(Side::Reference)[0].real.clone();
    for name in ["a.jpg", "Camera/.trashed-1799020800-b.jpg"] {
        fs::create_dir_all(phone.join(name).parent().unwrap()).unwrap();
        fs::write(phone.join(name), name).unwrap();
    }
    let results = results(&session);
    let to_sort = photos.join("To sort");
    let (files, left_out) = plan(&results, &session, None, &to_sort, &listed(&session));
    let to: Vec<_> = files.iter().map(|(_, file)| file.to.clone()).collect();
    assert_eq!(to, [to_sort.join("Phone").join("a.jpg")]);
    assert_eq!(left_out, 1);
    // Not when nothing at all can be copied there: the window says that instead.
    let (files, left_out) = plan(&results, &session, None, &phone, &listed(&session));
    assert_eq!((files.len(), left_out), (2, 0));
}

#[test]
fn what_the_window_says_at_the_end() {
    let failed = |n: usize| vec![("a.jpg".to_string(), "no".to_string()); n];
    let say = |count, copied, failures, is_stopped| {
        let done = Done {
            copied,
            first: None,
            failed: failed(failures),
            is_stopped,
        };
        let (title, note) = summary(count, &done);
        format!("{title}. {note}")
    };
    for (said, expected) in [
        (
            say(1, 1, 0, false),
            "✓ 1 file copied to Reference. The copy is identical to its original.",
        ),
        (
            say(1200, 1200, 0, false),
            "✓ 1,200 files copied to Reference. Each copy is identical to its original.",
        ),
        (
            say(12, 11, 1, false),
            "11 of 12 files copied to Reference. The other one is still missing.",
        ),
        (
            say(12, 5, 0, true),
            "Stopped after 5 of 12 files. The others are still missing.",
        ),
        (
            say(12, 0, 0, true),
            "Nothing was copied. These files are still missing.",
        ),
        (
            say(1, 0, 1, false),
            "Nothing was copied. This file is still missing.",
        ),
    ] {
        assert_eq!(said, expected);
    }
}
