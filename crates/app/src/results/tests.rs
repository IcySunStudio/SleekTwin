use std::fs;

use sleektwin_core::{Options, Progress, Suspect, check};
use tempfile::TempDir;

use super::*;
use crate::session::{Always, How, Place};

pub struct Disk(TempDir);

impl Disk {
    /// Each file is a path, with its content.
    pub fn new(files: &[(&str, &str)]) -> Disk {
        let disk = Disk(crate::test_folder());
        for (path, content) in files {
            let path = disk.path(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        disk
    }

    pub fn path(&self, name: &str) -> PathBuf {
        let root = self.0.path().canonicalize().unwrap();
        root.join(name.split('/').collect::<PathBuf>())
    }

    pub fn session(&self, cleanup: &[&str], reference: &[&str]) -> Session {
        let mut session = Session::default();
        for (side, folders) in [(Side::Cleanup, cleanup), (Side::Reference, reference)] {
            for folder in folders {
                let place = Place::find(&self.path(folder)).unwrap();
                session.add(side, place, How::Button);
            }
        }
        session
    }
}

pub fn run(session: &Session) -> Results {
    let folders = |side| session.folders(side).iter().map(|f| f.real.clone());
    let options = Options {
        cleanup: folders(Side::Cleanup).collect(),
        reference: folders(Side::Reference).collect(),
        ignore: session.rules(),
        threads: 2,
        duplicates: true,
        skip_hidden: session.always.hidden,
        cache: None,
    };
    let report = check(&options, &Progress::default()).unwrap();
    Results::new(session.clone(), report)
}

/// The rows as text, such as `v Phone` for an open folder.
fn show(results: &Results, view: &View) -> Vec<String> {
    let rows = results.rows(view);
    let text = |row: &Row| {
        let arrow = match row.item {
            Item::File(_) => "",
            Item::Folder(_) if row.is_open => "v ",
            _ => "> ",
        };
        let name = name(results.path(row.item));
        format!("{}{arrow}{name}", "  ".repeat(row.depth))
    };
    rows.iter().map(text).collect()
}

fn only(filter: Filter) -> View {
    View {
        filter,
        ..View::default()
    }
}

fn named(name: &str) -> View {
    View {
        name: name.into(),
        ..View::default()
    }
}

fn list(sort: Sort) -> View {
    View {
        as_list: true,
        sort,
        ..View::default()
    }
}

fn find(results: &Results, end: &str) -> Item {
    let folders = (0..results.folders.len()).map(Item::Folder);
    let mut items = folders.chain((0..results.holders.len()).map(Item::File));
    let end: PathBuf = end.split('/').collect();
    items
        .find(|item| results.path(*item).ends_with(&end))
        .unwrap()
}

/// The case of the mockup, smaller.
fn phone() -> Disk {
    Disk::new(&[
        ("Phone/Camera/IMG_2.jpg", "only here"),
        ("Phone/Camera/IMG_10.jpg", "only here too"),
        ("Phone/Camera/IMG_3.jpg", "beach"),
        ("Phone/Ski trip/a.jpg", "ski a"),
        ("Phone/Ski trip/day 2/b.jpg", "ski b, longer"),
        ("Phone/WhatsApp/x.jpg", "ski a"),
        ("Phone/WhatsApp/Thumbs.db", "system"),
        ("Phone/notes.txt", "only here three"),
        ("Photos/2026/Beach/sunset.jpg", "beach"),
        ("Photos/2026/Ski/a.jpg", "ski a"),
        ("Photos/2026/Ski/day 2/b.jpg", "ski b, longer"),
    ])
}

#[test]
fn what_needs_attention_comes_first() {
    let disk = phone();
    let results = run(&disk.session(&["Phone"], &["Photos"]));
    let mut view = View::default();
    let closed = [
        "v Phone",
        "  > Camera",
        "  > Ski trip",
        "  > WhatsApp",
        "  notes.txt",
    ];
    assert_eq!(show(&results, &view), closed);
    let Item::Folder(camera) = find(&results, "Camera") else {
        unreachable!()
    };
    view.opened.insert(camera, true);
    assert_eq!(
        show(&results, &view)[1..5],
        [
            "  v Camera",
            "    IMG_2.jpg",
            "    IMG_10.jpg",
            "    IMG_3.jpg"
        ]
    );
    view.reversed = true;
    assert_eq!(
        show(&results, &view)[1..3],
        ["  > WhatsApp", "  > Ski trip"]
    );
    assert_eq!(
        results.headline(),
        (
            "3 files are not in Reference".into(),
            "4 of 7 found. 28 bytes can be freed.".into()
        )
    );
}

#[test]
fn a_filter_opens_only_the_mixed_folders() {
    let disk = phone();
    let results = run(&disk.session(&["Phone"], &["Photos"]));
    assert_eq!(
        show(&results, &only(Filter::Missing)),
        [
            "v Phone",
            "  v Camera",
            "    IMG_2.jpg",
            "    IMG_10.jpg",
            "  notes.txt"
        ]
    );
    assert_eq!(
        show(&results, &only(Filter::Safe)),
        [
            "v Phone",
            "  v Camera",
            "    IMG_3.jpg",
            "  > Ski trip",
            "  > WhatsApp"
        ]
    );
    assert!(show(&results, &only(Filter::CantTell)).is_empty());
    assert_eq!(
        show(&results, &only(Filter::Ignored)),
        ["v Phone", "  v WhatsApp", "    Thumbs.db"]
    );
}

#[test]
fn a_name_finds_files_and_folders() {
    let disk = phone();
    let results = run(&disk.session(&["Phone"], &["Photos"]));
    let jpg = ["v Phone", "  v Camera", "    IMG_3.jpg"];
    assert_eq!(show(&results, &named(" g_3 ")), jpg);
    // The name of a folder brings what is inside.
    assert_eq!(show(&results, &named("SKI")), ["v Phone", "  > Ski trip"]);
    let mut view = named("ski");
    view.as_list = true;
    assert_eq!(show(&results, &view), ["a.jpg", "b.jpg"]);
    assert!(show(&results, &named("nothing")).is_empty());
}

#[test]
fn the_list_can_be_sorted() {
    let disk = phone();
    let results = run(&disk.session(&["Phone"], &["Photos"]));
    let by_name = [
        "a.jpg",
        "b.jpg",
        "IMG_2.jpg",
        "IMG_3.jpg",
        "IMG_10.jpg",
        "notes.txt",
        "x.jpg",
    ];
    assert_eq!(show(&results, &list(Sort::Name)), by_name);
    let mut view = list(Sort::Name);
    view.reversed = true;
    let from_the_end: Vec<_> = by_name.into_iter().rev().collect();
    assert_eq!(show(&results, &view), from_the_end);
    assert_eq!(show(&results, &list(Sort::Size))[0], "notes.txt");
    let by_status = show(&results, &list(Sort::Status));
    assert_eq!(
        by_status[..4],
        ["IMG_2.jpg", "IMG_10.jpg", "notes.txt", "a.jpg"]
    );
}

#[test]
fn numbers_in_names_are_sorted_by_value() {
    let sorted = ["1", "01 b", "2", "10", "a", "a1", "a1b", "a02", "a10", "b"];
    for (i, a) in sorted.iter().enumerate() {
        for (j, b) in sorted.iter().enumerate() {
            assert_eq!(compare_names(a, b), i.cmp(&j), "{a} and {b}");
        }
    }
    assert_ne!(compare_names("a1", "a01"), Ordering::Equal);
}

#[test]
fn ignoring_files_changes_the_answers_around_them() {
    let disk = phone();
    let mut session = disk.session(&["Phone"], &["Photos"]);
    let mut results = run(&session);
    let camera = find(&results, "Camera");
    let answer = |results: &Results, end| results.answer(find(results, end)).1;
    assert_eq!(answer(&results, "Camera"), "! Keep: 2 missing");

    for name in ["IMG_2.jpg", "IMG_10.jpg"] {
        let path = disk.path("Phone/Camera").join(name);
        assert!(session.ignore(Side::Cleanup, 0, &path, true));
        assert!(results.follow(&session));
    }
    assert_eq!(
        results.answer(camera),
        (Tone::Partly, "✓ Safe, 2 ignored".into())
    );
    assert_eq!(answer(&results, "Phone"), "! Keep: 1 missing");
    assert_eq!(answer(&results, "IMG_2.jpg"), "Ignored by you");
    assert_eq!(
        results.headline(),
        (
            "1 file is not in Reference".into(),
            "4 of 5 found, 3 ignored. 28 bytes can be freed.".into()
        )
    );
    // With what the system left there.
    assert_eq!(results.counts(Filter::Ignored), 3);
    assert_eq!(
        show(&results, &only(Filter::Missing)),
        ["v Phone", "  notes.txt"]
    );
    assert_eq!(
        results
            .copies(match camera {
                Item::Folder(folder) => folder,
                _ => unreachable!(),
            })
            .folders,
        1
    );

    // The same answers as a new check.
    let again = run(&session);
    assert_eq!(again.totals(), results.totals());
    assert_eq!(again.headline(), results.headline());

    // And back.
    session
        .stop_ignoring(Side::Cleanup, 0, &Path::new("Camera").join("IMG_2.jpg"))
        .unwrap();
    assert!(results.follow(&session));
    assert_eq!(answer(&results, "Camera"), "! Keep: 1 missing");
    // After the new check, this file was not looked at.
    let mut again = again;
    assert!(!again.follow(&session));
}

#[test]
fn ignoring_a_whole_folder_hides_it() {
    let disk = phone();
    let mut session = disk.session(&["Phone"], &["Photos"]);
    let mut results = run(&session);
    session.ignore(Side::Cleanup, 0, &disk.path("Phone/WhatsApp"), false);
    assert!(results.follow(&session));
    assert!(
        !show(&results, &named("whats"))
            .iter()
            .any(|row| row.contains("WhatsApp"))
    );
    assert_eq!(
        show(&results, &only(Filter::Ignored)),
        ["v Phone", "  > WhatsApp"]
    );
    assert_eq!(results.ignored_at(&disk.path("Phone/WhatsApp")), 2);
    // One by the user, and one that the system left there.
    assert_eq!(results.counts(Filter::Ignored), 2);
    assert_eq!(
        run(&session).counts(Filter::All),
        results.counts(Filter::All)
    );
}

#[test]
fn a_folder_says_where_its_copies_are() {
    let disk = phone();
    let session = disk.session(&["Phone"], &["Photos"]);
    let results = run(&session);
    let twin = |end| results.twin(find(&results, end), &session);
    let ski = twin("Ski trip");
    assert_eq!(
        (ski.sign, &ski.name[..], &ski.note[..]),
        ("=", "Ski", "same structure and names")
    );
    assert_eq!(ski.path, Some(disk.path("Photos/2026/Ski")));
    let whatsapp = twin("WhatsApp");
    assert_eq!((whatsapp.sign, &whatsapp.name[..]), ("≈", "Ski"));
    assert_eq!(
        (&whatsapp.note[..], &whatsapp.differs[..]),
        ("in this folder", "1 renamed")
    );
    let phone = twin("Phone");
    assert_eq!(
        (phone.sign, &phone.name[..], &phone.note[..]),
        ("≠", "2026", "in 3 subfolders")
    );
    let sunset = twin("IMG_3.jpg");
    assert_eq!((sunset.sign, &sunset.name[..]), ("≈", "sunset.jpg"));
    assert_eq!(
        sunset.note,
        Path::new("2026").join("Beach").display().to_string()
    );
    assert_eq!(twin("IMG_2.jpg").note, "No copy found");
}

#[test]
fn a_file_knows_its_other_copies() {
    let disk = Disk::new(&[
        ("Phone/a.jpg", "a"),
        ("Phone/b.jpg", "bb"),
        ("Photos/Best of/12.jpg", "a"),
        ("Photos/2026/a.jpg", "a"),
        ("Photos/b.jpg", "bb"),
    ]);
    let session = disk.session(&["Phone"], &["Photos"]);
    let results = run(&session);
    let [a, b] = ["Phone/a.jpg", "Phone/b.jpg"].map(|end| find(&results, end));
    let twin = results.twin(a, &session);
    assert_eq!((&twin.name[..], twin.others), ("a.jpg", 1));
    let others: Vec<_> = results.other_copies(a).collect();
    assert_eq!(others, [disk.path("Photos/Best of/12.jpg")]);
    assert_eq!(results.twin(b, &session).others, 0);
    assert_eq!(results.other_copies(b).count(), 0);
}

#[test]
fn a_reference_folder_inside_cleanup_must_be_kept() {
    let disk = Disk::new(&[
        ("Disk/Phone/a.jpg", "a"),
        ("Disk/Sorted/Photos/a.jpg", "a"),
        ("Disk/Sorted/b.jpg", "a"),
    ]);
    let results = run(&disk.session(&["Disk"], &["Disk/Sorted/Photos"]));
    let answer = |end| results.answer(find(&results, end));
    assert_eq!(answer("Disk"), (Tone::Partly, "✓ Safe, keep Photos".into()));
    assert_eq!(
        answer("Sorted"),
        (Tone::Partly, "✓ Safe, keep Photos".into())
    );
    assert_eq!(answer("Phone"), (Tone::Safe, "✓ Safe to delete".into()));
    assert_eq!(answer("Photos"), (Tone::Quiet, "In Reference".into()));
    assert_eq!(answer("Photos/a.jpg"), (Tone::Quiet, "In Reference".into()));
    assert!(results.is_kept(find(&results, "Photos")));
}

/// The other way round: a folder to sort out, among those that are sorted.
#[test]
fn a_cleanup_folder_inside_reference_has_its_own_answers() {
    let disk = Disk::new(&[
        ("Photos/Old phone/a.jpg", "a"),
        ("Photos/Old phone/b.jpg", "only here"),
        ("Photos/Old phone/Ski/c.jpg", "ccc"),
        ("Photos/2026/a.jpg", "a"),
        ("Photos/2026/c.jpg", "ccc"),
    ]);
    let results = run(&disk.session(&["Photos/Old phone"], &["Photos"]));
    let answer = |end| results.answer(find(&results, end)).1;
    assert_eq!(answer("Old phone"), "! Keep: 1 missing");
    assert_eq!(answer("Old phone/a.jpg"), "✓ Safe to delete");
    assert_eq!(answer("Old phone/b.jpg"), "! Missing");
    assert_eq!(answer("Ski"), "✓ Safe to delete");
    let missing = find(&results, "Old phone/b.jpg");
    assert_eq!(results.missing(None).len(), results.count_missing(missing));
}

#[test]
fn copies_in_several_reference_folders() {
    let disk = Disk::new(&[
        ("Phone/a.jpg", "a"),
        ("Phone/b.jpg", "bb"),
        ("Photos/a.jpg", "a"),
        ("Old/b.jpg", "bb"),
    ]);
    let session = disk.session(&["Phone"], &["Photos", "Old"]);
    let results = run(&session);
    let phone = results.twin(find(&results, "Phone"), &session);
    assert_eq!((phone.sign, &phone.name[..]), ("≈", "Photos, Old"));
    assert_eq!((&phone.note[..], phone.path), ("2 folders", None));
    let photo = results.twin(find(&results, "a.jpg"), &session);
    assert_eq!(photo.note, "Photos");
}

#[test]
fn every_chosen_folder_has_a_row() {
    let disk = Disk::new(&[
        ("Phone 10/a.jpg", "a"),
        ("Phone 2/a.jpg", "a"),
        ("Photos/a.jpg", "a"),
    ]);
    fs::create_dir(disk.path("Empty")).unwrap();
    let session = disk.session(&["Phone 10", "Phone 2", "Empty"], &["Photos"]);
    let results = run(&session);
    let expected = ["v Phone 2", "  a.jpg", "v Phone 10", "  a.jpg", "v Empty"];
    assert_eq!(show(&results, &View::default()), expected);
    assert_eq!(
        results.answer(find(&results, "Empty")),
        (Tone::Quiet, "Empty".into())
    );
    assert!(results.is_root(find(&results, "Empty")));
    assert_eq!(results.headline().0, "Everything is in Reference");
    assert_eq!(show(&results, &only(Filter::Missing)), [""; 0]);
}

#[test]
fn a_folder_that_cannot_be_read_is_not_safe() {
    // Made by hand: a test cannot rely on permissions, which do not stop an administrator.
    let root: PathBuf = std::path::absolute("Phone").unwrap();
    let file = |path: &str, status| FileResult {
        path: root.join(path),
        size: 1,
        modified: None,
        status,
        in_hidden: false,
    };
    let unread = || Status::CantTell(Doubt::NotRead("denied".into()));
    let report = Report {
        cleanup: vec![root.clone()],
        files: vec![
            file("a", unread()),
            file("b", unread()),
            FileResult {
                path: root.join("b").join("c"),
                ..file("", Status::Empty)
            },
        ],
        ..Report::default()
    };
    let results = Results::new(Session::default(), report);
    let mut view = View::default();
    assert_eq!(show(&results, &view), ["v Phone", "  > b", "  a"]);
    let folder = results.rows(&view)[1].item;
    assert_eq!(
        results.answer(folder),
        (Tone::Unknown, "? Can’t tell".into())
    );
    view.opened.insert(1, true);
    // The folder says itself why.
    assert_eq!(
        show(&results, &view),
        ["v Phone", "  v b", "    b", "    c", "  a"]
    );
    assert_eq!(results.headline().0, "2 files could not be checked");
}

#[test]
fn a_file_that_could_have_a_copy_says_so() {
    let root: PathBuf = std::path::absolute("Phone").unwrap();
    let suspect = Suspect {
        path: "b.jpg".into(),
        reason: "denied".into(),
        others: 0,
    };
    let doubts = [
        Doubt::NotRead("denied".into()),
        Doubt::CouldBe(suspect.into()),
    ];
    let files = doubts.into_iter().enumerate().map(|(i, doubt)| FileResult {
        path: root.join(i.to_string()),
        size: 1,
        modified: None,
        status: Status::CantTell(doubt),
        in_hidden: false,
    });
    let report = Report {
        files: files.collect(),
        cleanup: vec![root.clone()],
        ..Report::default()
    };
    let results = Results::new(Session::default(), report);
    let twins = [0, 1].map(|file| results.twin(Item::File(file), &Session::default()));
    let said = twins.map(|twin| (twin.sign, twin.note));
    assert_eq!(said, [("?", "denied".into()), ("?", "Not compared".into())]);
}

#[test]
fn the_answers_change_during_a_check_and_the_rows_do_not() {
    let root: PathBuf = std::path::absolute("Phone").unwrap();
    let file = |path: &str, size, status| FileResult {
        path: root.join(path),
        size,
        modified: None,
        status,
        in_hidden: false,
    };
    let report = Report {
        cleanup: vec![root.clone()],
        files: vec![
            file("a/1", 30, Status::Unread),
            file("a/2", 70, Status::Unread),
            file("b/3", 10, Status::Empty),
            file("c/4", 10, Status::Unread),
        ],
        ..Report::default()
    };
    let mut results = Results::first(Session::default(), report);
    let view = View::default();
    let rows = ["v Phone", "  > a", "  > c", "  > b"];
    assert_eq!(show(&results, &view), rows);
    let answer = |results: &Results, name: &str| results.answer(find(results, name)).1;
    assert_eq!(answer(&results, "a"), "Checking…");
    assert_eq!(answer(&results, "1"), "Checking…");
    assert_eq!(answer(&results, "b"), "✓ Safe to delete");
    assert_eq!(results.headline_so_far(), "Nothing is missing so far");
    assert_eq!(results.counts(Filter::Safe), 1);
    assert_eq!(results.counts(Filter::Unread), 3);
    assert_eq!(show(&results, &only(Filter::Safe)), ["v Phone", "  > b"]);

    results.learn(vec![(0, Status::Empty)]);
    assert_eq!(answer(&results, "a"), "Checking… 30%");
    assert_eq!(answer(&results, "Phone"), "Checking… 33%");
    // It looked identical, and is not.
    results.learn(vec![(3, Status::Missing)]);
    assert_eq!(answer(&results, "c"), "! Keep: 1 missing");
    assert_eq!(answer(&results, "Phone"), "! Keep: 1 missing");
    let so_far = results.headline_so_far();
    assert_eq!(so_far, "1 file is not in Reference so far");
    assert_eq!(show(&results, &view), rows);

    // The answers that are still to come do not know about a rule that is added now.
    let mut now = Session::default();
    now.always.added = vec!["nothing".into()];
    assert_eq!(results.needs_check(&now), Some(Late::NotDone));
    assert!(!results.follow(&now));

    results.learn(vec![(1, Status::Empty)]);
    assert_eq!(answer(&results, "a"), "✓ Safe to delete");
    results.finish(End::default());
    assert!(results.follow(&now));
    assert!(results.follow(&Session::default()));
    assert_eq!(
        show(&results, &view),
        ["v Phone", "  > c", "  > a", "  > b"]
    );
    assert_eq!(results.headline().0, "1 file is not in Reference");
}

#[test]
fn long_paths_leave_room_for_the_name() {
    let path = |parts: &[&str]| -> PathBuf {
        let root = if cfg!(windows) { r"K:\" } else { "/" };
        Path::new(root).join(parts.iter().collect::<PathBuf>())
    };
    let text = |parts: &[&str]| before(&path(parts)).replace('\\', "/");
    assert!(text(&["Photos"]).ends_with('/') && text(&["Photos"]).len() <= 3);
    assert_eq!(
        text(&["home", "someone", "photos", "2026", "Ski"]),
        "…/2026/"
    );
    let long = ["home", "a rather long name", "Ski"];
    assert_eq!(text(&long), "…/");
}

/// A rule applies at once to what is already known, with the same answers as a new check.
#[test]
fn what_is_always_ignored_leaves_the_results() {
    let disk = phone();
    let mut session = disk.session(&["Phone"], &["Photos"]);
    let mut results = run(&session);
    let before = results.totals();
    session.always.added = vec!["IMG_*".into(), "WhatsApp".into()];
    assert!(results.follow(&session));
    let again = run(&session);
    // What the system left in `WhatsApp` is counted as such here, and as ignored by the new check.
    assert_eq!(results.counts(Filter::Ignored), 5);
    assert_eq!(again.counts(Filter::Ignored), 5);
    assert_eq!(results.counts(Filter::All), again.counts(Filter::All));
    assert_eq!(results.headline(), again.headline());
    for results in [&results, &again] {
        let camera = find(results, "Camera");
        assert_eq!(results.answer(camera).1, "Ignored by you");
        assert_eq!(results.rule_of(camera), Some("IMG_*".into()));
        assert_eq!(
            results.rule_of(find(results, "x.jpg")),
            Some("WhatsApp".into())
        );
        assert_eq!(results.rule_of(find(results, "Phone")), None);
        assert_eq!(results.rule_of(find(results, "notes.txt")), None);
    }

    session.always.added.pop();
    session.always.added.push("nothing".into());
    assert!(results.follow(&session));
    session.always.added.clear();
    assert!(results.follow(&session));
    assert_eq!(results.totals(), before);
    // These files were not looked at by the other check.
    let mut again = again;
    assert!(!again.follow(&session));
}

/// Its only copy is left out too, so it would be wrong to call it safe.
#[test]
fn a_rule_can_leave_out_a_copy() {
    let disk = phone();
    let mut session = disk.session(&["Phone"], &["Photos"]);
    session.always.added = vec!["Beach".into()];
    let mut results = run(&disk.session(&["Phone"], &["Photos"]));
    assert_eq!(results.needs_check(&session), Some(Late::Copies));
    assert!(!results.follow(&session));
    let again = run(&session);
    let photo = find(&again, "IMG_3.jpg");
    assert_eq!(again.answer(photo), (Tone::Missing, "! Missing".into()));

    // It does not matter for a file that is ignored.
    session.ignore(Side::Cleanup, 0, &disk.path("Phone/Camera/IMG_3.jpg"), true);
    assert!(results.follow(&session));
    // And it does again when it comes back.
    let inside = Path::new("Camera").join("IMG_3.jpg");
    session.stop_ignoring(Side::Cleanup, 0, &inside).unwrap();
    assert!(!results.follow(&session));
}

/// A folder chosen by the user is always listed, even inside another one that leaves it out.
#[test]
fn a_rule_does_not_leave_out_a_chosen_folder() {
    let disk = Disk::new(&[
        ("Phone/a.jpg", "a"),
        ("Phone/b.jpg", "b"),
        ("Photos/Ski/a.jpg", "a"),
        ("Photos/Ski/Day 2/b.jpg", "b"),
    ]);
    for reference in [
        &["Photos", "Photos/Ski"][..],
        &["Photos/Ski", "Photos"],
        &["Photos/Ski"],
        &["Photos"],
    ] {
        for rule in ["Ski", "Day 2", "Photos", "b.jpg"] {
            let mut session = disk.session(&["Phone"], reference);
            let mut results = run(&session);
            session.always.added = vec![rule.into()];
            let again = run(&session);
            let is_right = results.totals().missing == again.totals().missing;
            assert_eq!(results.follow(&session), is_right, "{reference:?} {rule}");
        }
    }
}

#[test]
fn the_default_rules_need_a_new_check() {
    let disk = phone();
    let session = disk.session(&["Phone"], &["Photos"]);
    let mut results = run(&session);
    let defaults: [fn(&mut Always); 3] = [
        |always| always.system = false,
        |always| always.hidden = false,
        |always| always.leftovers = false,
    ];
    for turn_off in defaults {
        let mut now = session.clone();
        turn_off(&mut now.always);
        assert_eq!(results.needs_check(&now), Some(Late::NeverRead));
        assert!(!results.follow(&now));
    }
    let mut now = session;
    now.always.leftovers = false;
    // `Thumbs.db` is an ordinary file then.
    assert_eq!(run(&now).totals().missing, results.totals().missing + 1);
}

/// It was not even listed. The folder around it cannot go as a whole.
#[test]
fn a_system_folder_has_its_own_row() {
    // Every drive has one.
    let system = match cfg!(windows) {
        true => "System Volume Information",
        false => "lost+found",
    };
    let disk = Disk::new(&[
        ("Phone/a.jpg", "a"),
        (&format!("Phone/{system}/b.jpg"), "only here"),
        ("Photos/a.jpg", "a"),
    ]);
    let results = run(&disk.session(&["Phone"], &["Photos"]));
    assert_eq!(
        show(&results, &only(Filter::Ignored)),
        ["v Phone".to_string(), format!("  {system}")]
    );
    let row = results.rows(&only(Filter::Ignored))[1].item;
    assert!(results.is_system(row));
    assert_eq!(results.answer(row), (Tone::Quiet, "System folder".into()));
    assert_eq!(
        results.answer(find(&results, "Phone")),
        (Tone::Partly, "✓ Safe, 1 ignored".into())
    );
    assert_eq!(results.headline().0, "Everything left is in Reference");
}
