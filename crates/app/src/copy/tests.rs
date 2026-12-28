use std::fs;
use std::path::Path;

use sleektwin_core::NotCounted;

use super::{Destination, folder_names, plan};
use crate::results::Results;
use crate::session::{How, Place, Session, Side};
use crate::views::copy::{summary, what_next};

use super::Done;

#[test]
fn each_cleanup_folder_has_its_own_name() {
    let names_in = |to: &str, folders: &[&str]| {
        let mut session = Session::default();
        for folder in folders {
            let place = Place {
                shown: folder.into(),
                real: folder.into(),
                is_folder: true,
            };
            session.add(Side::Cleanup, place, How::Button);
        }
        folder_names(&session, Path::new(to))
    };
    let names = |folders: &[&str]| names_in("/photos", folders);
    let names_of_three = names(&["/backup/2025/Phone", "/backup/2026/phone", "/other/Tablet"]);
    assert_eq!(names_of_three, ["Phone", "phone (2)", "Tablet"]);
    // Next to the Cleanup folder: the copies do not go in it.
    assert_eq!(names_in("/backup", &["/backup/Phone"]), ["Phone (2)"]);
    assert_eq!(names_in("/", &["/backup"]), ["backup (2)"]);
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
fn the_last_folder_is_proposed_while_a_scan_looks_there() {
    let disk = tempfile::tempdir().unwrap();
    let root = disk.path().canonicalize().unwrap();
    let session = session(&disk);
    let first = |last: Option<&str>| {
        let last = last.map(|name| root.join(name));
        let folder = Destination::first(&session, last.as_deref()).unwrap();
        assert_eq!((folder.why_not, folder.add), (None, None));
        let inside = folder.place.real.strip_prefix(&root).unwrap();
        let inside = inside.display().to_string().replace('\\', "/");
        (inside, folder.is_new)
    };
    let usual = ("Photos/To sort".to_string(), true);
    assert_eq!(first(None), usual);
    // It was deleted, or renamed: it will be made again.
    assert_eq!(first(Some("Photos/New")), ("Photos/New".into(), true));
    fs::create_dir(root.join("Photos/New")).unwrap();
    assert_eq!(first(Some("Photos/New")), ("Photos/New".into(), false));
    // A USB stick for a friend, or another Reference folder of last month.
    assert_eq!(first(Some("Other")), usual);
    assert_eq!(first(Some("Other/Deep/Folder")), usual);
    assert_eq!(first(Some("Phone")), usual);
}

#[test]
fn a_folder_can_join_reference_when_it_makes_the_copies_count() {
    let disk = tempfile::tempdir().unwrap();
    let root = disk.path().canonicalize().unwrap();
    let mut session = session(&disk);
    let private = root.join("Photos").join("Private");
    session.ignore(Side::Reference, 0, &private, false);
    let (yes, no) = (Some(true), None);
    for (name, why_not, add) in [
        ("Photos", None, no),
        ("Other", Some(NotCounted::Outside), yes),
        ("Phone/Camera", Some(NotCounted::InCleanup), yes),
        // It is what the user wants to empty.
        ("Phone", Some(NotCounted::InCleanup), no),
        ("Photos/$RECYCLE.BIN", Some(NotCounted::InRecycleBin), no),
        ("Other/$RECYCLE.BIN/a", Some(NotCounted::InRecycleBin), no),
        ("Photos/Private/a", Some(NotCounted::Ignored), no),
    ] {
        fs::create_dir_all(root.join(name)).unwrap();
        let place = Place::find(&root.join(name)).unwrap();
        let folder = Destination::new(&session, place);
        assert_eq!((folder.why_not, folder.add), (why_not, add), "{name}");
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
fn everything_missing_keeps_its_folders() {
    let disk = tempfile::tempdir().unwrap();
    let session = session(&disk);
    let phone = session.folders(Side::Cleanup)[0].real.clone();
    for name in ["a.jpg", "Camera/.trashed-1799020800-b.jpg"] {
        fs::create_dir_all(phone.join(name).parent().unwrap()).unwrap();
        fs::write(phone.join(name), name).unwrap();
    }
    let results = results(&session);
    let to_sort = session.folders(Side::Reference)[0].real.join("To sort");
    let files = plan(&results, &session, None, &to_sort);
    let to = |name: &str| to_sort.join("Phone").join(name);
    let mut places: Vec<_> = files.iter().map(|(_, file)| file.to.clone()).collect();
    places.sort();
    let mut expected = [to("a.jpg"), to("Camera").join(".trashed-1799020800-b.jpg")];
    expected.sort();
    assert_eq!(places, expected);
}

#[test]
fn what_the_window_says_at_the_end() {
    let failed = |n: usize| vec![("a.jpg".to_string(), "no".to_string()); n];
    let say = |count, copied, failures, is_stopped| {
        let done = Done {
            copied,
            failed: failed(failures),
            is_stopped,
            ..Done::default()
        };
        let (title, note) = summary(count, &done);
        format!("{title}. {note}")
    };
    for (said, expected) in [
        (
            say(1, 1, 0, false),
            "✓ 1 file copied. The copy is identical to its original.",
        ),
        (
            say(1200, 1200, 0, false),
            "✓ 1,200 files copied. Each copy is identical to its original.",
        ),
        (
            say(12, 11, 1, false),
            "11 of 12 files copied. The other one is still missing.",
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

#[test]
fn what_the_window_says_of_the_next_scan() {
    let say = |copied, not_counted, is_whole_folder, is_added, why_not| {
        let done = Done {
            copied,
            not_counted,
            is_whole_folder,
            is_added,
            why_not,
            ..Done::default()
        };
        what_next(&done).join(" ")
    };
    let outside = Some(NotCounted::Outside);
    let bin = Some(NotCounted::InRecycleBin);
    for (said, expected) in [
        (
            say(1, 0, false, false, None),
            "You can move it anywhere in Reference: the next scan finds it by content.",
        ),
        (
            say(2, 0, false, true, None),
            "This folder is now in Reference. You can move them anywhere in Reference: the next \
             scan finds them by content.",
        ),
        (
            say(1, 1, true, false, outside),
            "It still shows as Missing, because this folder is not in Reference.",
        ),
        (
            say(12, 12, true, false, outside),
            "They still show as Missing, because this folder is not in Reference.",
        ),
        (
            say(1, 1, false, false, bin),
            "It still shows as Missing, because it is in a recycle bin.",
        ),
        (
            say(12, 1, false, false, bin),
            "1 of them still shows as Missing, because it is in a recycle bin. You can move them \
             anywhere in Reference: the next scan finds them by content.",
        ),
        (
            say(12, 3, false, false, Some(NotCounted::Ignored)),
            "3 of them still show as Missing, because they are ignored. You can move them \
             anywhere in Reference: the next scan finds them by content.",
        ),
    ] {
        assert_eq!(said, expected);
    }
}
