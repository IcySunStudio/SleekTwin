use std::fs;
use std::path::{Path, PathBuf};

use sleektwin_core::{BIN, Doubt, FileResult, Report};

use super::super::tests::{Disk, run};
use super::super::{Filter, place};
use super::*;
use crate::duplicates::Kind;
use crate::session::{Session, Side};

const FILES: [(&str, &str); 12] = [
    ("Phone/Camera/a.jpg", "only here"),
    ("Phone/Camera/b.jpg", "sorted"),
    ("Phone/Camera/07/c.jpg", "sorted too"),
    ("Phone/Old/d.jpg", "sorted"),
    ("Phone/Old/e.txt", ""),
    ("Backup/Camera/a.jpg", "only here"),
    ("Backup/Camera/07/c.jpg", "sorted too"),
    ("Photos/2026/b.jpg", "sorted"),
    ("Photos/2026/c.jpg", "sorted too"),
    ("Backup/Music/1.mp3", "song"),
    ("Phone/Music/1.mp3", "song"),
    ("Phone/Music/1 (1).mp3", "song"),
];

impl Results {
    /// What goes, from the chosen folder.
    fn names(&self, session: &Session, mode: Mode) -> Vec<String> {
        let mut files: Vec<usize> = self.goes(mode).iter().copied().collect();
        files.sort_unstable();
        let name = |file: usize| place(session, Side::Cleanup, &self.report.files[file].path);
        files
            .into_iter()
            .map(|file| name(file).replace('\\', "/"))
            .collect()
    }

    fn at(&self, path: PathBuf) -> Item {
        match self.folders.iter().position(|folder| folder.path == path) {
            Some(folder) => Item::Folder(folder),
            None => Item::File(
                self.report
                    .files
                    .iter()
                    .position(|f| f.path == path)
                    .unwrap(),
            ),
        }
    }

    /// The set of this file, and the block of this set.
    fn set_at(&self, path: PathBuf) -> (usize, usize) {
        let Item::File(file) = self.at(path) else {
            panic!("it is a folder");
        };
        let set = self.duplicates.set_of(file).unwrap();
        (set, self.duplicates.block_of(set).unwrap())
    }
}

#[test]
fn a_folder_takes_only_what_is_safe() {
    let disk = Disk::new(&FILES);
    let session = disk.session(&["Phone"], &["Photos"]);
    let mut results = run(&session);
    let state = |results: &Results, name: &str| {
        let ticked = results.ticked(results.at(disk.path(name)), false);
        (ticked.tick(), ticked.files, ticked.most)
    };
    assert_eq!(state(&results, "Phone"), (Tick::Nothing, 0, 4));
    let phone = results.at(disk.path("Phone"));
    results.toggle(phone, false);
    let all = [
        "Phone/Camera/07/c.jpg",
        "Phone/Camera/b.jpg",
        "Phone/Old/d.jpg",
        "Phone/Old/e.txt",
    ];
    assert_eq!(results.names(&session, Mode::Missing), all);
    // Missing files stay, and it is still everything that can go.
    assert_eq!(state(&results, "Phone"), (Tick::All, 4, 4));
    let missing = results.ticked(results.at(disk.path("Phone/Camera/a.jpg")), false);
    assert!(!missing.can_change());

    results.toggle(results.at(disk.path("Phone/Camera/b.jpg")), false);
    assert_eq!(state(&results, "Phone/Camera"), (Tick::Some, 1, 2));
    assert_eq!(state(&results, "Phone/Camera/07").0, Tick::All);
    // From a part to everything, then to nothing.
    results.toggle(phone, false);
    assert_eq!(state(&results, "Phone").0, Tick::All);
    results.toggle(phone, false);
    assert_eq!(state(&results, "Phone").0, Tick::Nothing);
    assert_eq!(results.bytes_that_go(Mode::Missing), 0);
}

#[test]
fn the_checkbox_above_the_list_follows_the_filters() {
    let disk = Disk::new(&FILES);
    let session = disk.session(&["Phone"], &["Photos"]);
    let mut results = run(&session);
    let view = |filter, name: &str| View {
        filter,
        name: name.into(),
        ..View::default()
    };
    assert!(
        !results
            .ticked_in_view(&view(Filter::Missing, ""))
            .can_change()
    );
    results.toggle_view(&view(Filter::All, "old"));
    let old = ["Phone/Old/d.jpg", "Phone/Old/e.txt"];
    assert_eq!(results.names(&session, Mode::Missing), old);
    let twins = duplicates::View::default();
    assert_eq!(
        results.hidden_by(Mode::Missing, &view(Filter::All, "old"), &twins),
        0
    );
    assert_eq!(
        results.hidden_by(Mode::Missing, &view(Filter::All, "d.jpg"), &twins),
        1
    );
    assert_eq!(
        results.hidden_by(Mode::Missing, &view(Filter::Missing, ""), &twins),
        2
    );
    assert_eq!(results.ticked_in_view(&View::default()).tick(), Tick::Some);
    results.toggle_view(&View::default());
    assert_eq!(results.goes(Mode::Missing).len(), 4);
    // The others stay ticked.
    results.toggle_view(&view(Filter::All, "old"));
    assert_eq!(results.goes(Mode::Missing).len(), 2);
}

#[test]
fn what_is_ignored_does_not_go() {
    let disk = Disk::new(&FILES);
    let mut session = disk.session(&["Phone"], &["Photos"]);
    let mut results = run(&session);
    let before = session.clone();
    results.toggle(results.at(disk.path("Phone")), false);
    session.ignore(Side::Cleanup, 0, &disk.path("Phone/Old"), false);
    assert!(results.follow(&session));
    assert_eq!(results.goes(Mode::Missing).len(), 2);
    assert!(
        !results
            .ticked(results.at(disk.path("Phone/Old")), false)
            .can_change()
    );
    // `Undo` brings back the ticks too.
    assert!(results.follow(&before));
    assert_eq!(results.goes(Mode::Missing).len(), 4);
}

#[test]
fn nothing_goes_from_reference_or_from_the_system() {
    let disk = Disk::new(&[
        ("Phone/a.jpg", "photo"),
        ("Phone/Sorted/a.jpg", "photo"),
        ("Phone/Sorted/empty", ""),
    ]);
    let session = disk.session(&["Phone"], &["Phone/Sorted"]);
    let mut results = run(&session);
    results.toggle(results.at(disk.path("Phone")), false);
    assert_eq!(results.names(&session, Mode::Missing), ["Phone/a.jpg"]);

    // Made by hand: it must not depend on what is on this computer.
    let system = match cfg!(windows) {
        true => PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("Fonts"),
        false => "/usr/share/fonts".into(),
    };
    let file = |name: &str| FileResult {
        path: system.join(name),
        size: 0,
        modified: None,
        status: Status::Empty,
        in_hidden: false,
    };
    let report = Report {
        cleanup: vec![system.clone()],
        files: vec![file("a"), file("b")],
        ..Report::default()
    };
    let mut results = Results::new(Session::default(), report);
    results.toggle(Item::Folder(0), false);
    results.toggle(Item::File(1), false);
    assert!(results.goes(Mode::Missing).is_empty());
    assert!(!results.ticked(Item::Folder(0), false).can_change());

    // Nor when the user knows that there is no copy.
    let missing = |name: &str| FileResult {
        status: Status::Missing,
        ..file(name)
    };
    let report = Report {
        cleanup: vec![system.clone()],
        files: vec![missing("a"), file("b")],
        ..Report::default()
    };
    let results = Results::new(Session::default(), report);
    assert!(!results.has_unsafe_files(Item::Folder(0)));
    assert!(results.all_files(Item::Folder(0)).is_empty());
}

/// When a folder could not be opened, there is one line for it, and nothing is known of what is inside.
#[test]
fn a_folder_that_could_not_be_opened_never_goes() {
    let disk = Disk::new(&FILES);
    let session = disk.session(&["Phone"], &["Photos"]);
    let mut report = run(&session).report;
    let closed = disk.path("Phone/Closed");
    fs::create_dir(&closed).unwrap();
    report.files[0].path = closed;
    report.files[0].status = Status::CantTell(Doubt::NotRead("access denied".into()));
    let results = Results::new(session, report);
    assert!(results.all_files(Item::File(0)).is_empty());
}

#[test]
fn the_last_copies_are_not_safe() {
    let disk = Disk::new(&[
        ("Phone/Music/1.mp3", "song"),
        ("Phone/Music/1 (1).mp3", "song"),
        ("Phone/Old/2.mp3", "another song"),
        ("Phone/New/2.mp3", "another song"),
    ]);
    let results = run(&disk.session(&["Phone"], &[]));
    let mut found = Vec::new();
    for name in ["Music/1.mp3", "New/2.mp3"] {
        let (_, block) = results.set_at(disk.path("Phone").join(name));
        let places = results
            .duplicates
            .content(block, results.ground())
            .places
            .len();
        found.extend((0..places).map(|i| results.safe_files(Item::Place(block, i)).len()));
    }
    // The two copies of `Music` are the only ones.
    assert_eq!(found, [0, 1, 1]);
}

/// On a network drive, one file can have two addresses. It would leave Reference.
#[test]
fn a_file_that_is_in_reference_too_never_goes() {
    let disk = Disk::new(&FILES);
    let mut session = disk.session(&["Phone"], &["Photos"]);
    let mut report = run(&session).report;
    let same = disk.path("Phone/Camera/a.jpg");
    let entry = report.files.iter_mut().find(|file| file.path == same);
    entry.unwrap().status = Status::SameFile(disk.path("Photos/2026/a.jpg"));
    let mut results = Results::new(session.clone(), report);

    let Item::Folder(phone) = results.at(disk.path("Phone")) else {
        panic!("it is a file");
    };
    let file = results.at(same.clone());
    assert!(!results.has_unsafe_files(file));
    assert!(results.safe_files(file).is_empty() && results.all_files(file).is_empty());
    let count = results.all_files(Item::Folder(phone)).len();
    assert_eq!(count, results.folder(phone).totals.files - 1);
    assert_eq!(results.same_files(phone), 1);
    session.ignore(Side::Cleanup, 0, &same, false);
    assert!(results.follow(&session));
    assert_eq!(results.same_files(phone), 0);
}

#[test]
fn the_two_questions_have_their_own_ticks() {
    let disk = Disk::new(&FILES);
    let session = disk.session(&["Phone", "Backup"], &["Photos"]);
    let mut results = run(&session);
    results.toggle(results.at(disk.path("Phone")), false);
    assert!(results.goes(Mode::Duplicates).is_empty());
    let (song, _) = results.set_at(disk.path("Phone/Music/1.mp3"));
    results.toggle(Item::Set(song), false);
    let songs = ["Phone/Music/1 (1).mp3", "Phone/Music/1.mp3"];
    assert_eq!(results.names(&session, Mode::Duplicates), songs);
    results.untick_all(Mode::Missing);
    assert!(results.goes(Mode::Missing).is_empty());
    assert_eq!(results.goes(Mode::Duplicates).len(), 2);
}

/// `Backup` and `Phone` have the same photo twice, and Reference has neither.
#[test]
fn a_line_a_folder_and_a_block() {
    let mut files = Vec::new();
    for folder in ["Backup", "Phone"] {
        for name in ["1.jpg", "2.jpg", "07/3.jpg", "07/4.jpg"] {
            files.push((format!("{folder}/{name}"), name));
        }
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), *text))
        .collect();
    let disk = Disk::new(&files);
    let session = disk.session(&["Backup", "Phone"], &[]);
    let mut results = run(&session);
    let (_, id) = results.set_at(disk.path("Phone/1.jpg"));
    let block = Item::Block(id);
    let line = |results: &Results, folder: &str| {
        let content = results.duplicates.content(id, results.ground());
        let place = content
            .places
            .iter()
            .position(|place| place.path == disk.path(folder));
        Item::Place(id, place.unwrap())
    };
    let backup = line(&results, "Backup");
    let phone = line(&results, "Phone");
    let state = |results: &Results, item, is_inside| {
        let ticked = results.ticked(item, is_inside);
        (ticked.tick(), ticked.files)
    };
    let say =
        |results: &Results, item, is_inside| results.choice(item, is_inside).map(|(_, text)| text);
    let to = |n: usize| Some(format!("✓ {n} to {BIN}"));

    // The first line stays.
    results.toggle(block, false);
    assert_eq!(state(&results, block, false), (Tick::All, 4));
    assert_eq!(state(&results, phone, false), (Tick::All, 4));
    assert_eq!(say(&results, phone, false), to(4));
    assert_eq!(say(&results, backup, false).unwrap(), "Last copy, kept");
    assert!(!results.ticked(backup, false).can_change());

    // Without a subfolder. The other copies of these files could go now.
    let rows = results.duplicate_rows(
        &duplicates::View {
            opened: [(block, true)].into(),
            ..duplicates::View::default()
        },
        "",
    );
    let folder = rows
        .iter()
        .find(|row| matches!(row.item, Item::Inside(..)))
        .unwrap()
        .item;
    let file = rows
        .iter()
        .find(|row| matches!(row.item, Item::Set(_)))
        .unwrap()
        .item;
    results.toggle(folder, true);
    assert_eq!(state(&results, folder, true), (Tick::Nothing, 0));
    assert_eq!(say(&results, folder, true).unwrap(), "Kept");
    assert_eq!(say(&results, file, true).unwrap(), format!("✓ To {BIN}"));
    assert_eq!(state(&results, phone, false), (Tick::Some, 2));
    assert_eq!(state(&results, block, false), (Tick::Some, 2));
    assert_eq!(results.ticked(backup, false), Ticked { files: 0, most: 2 });
    // Ticked again, it follows the line that the user has chosen.
    results.toggle(folder, true);
    assert_eq!(state(&results, phone, false), (Tick::All, 4));
    results.toggle(folder, true);

    // The other line completes what is left.
    results.toggle(backup, false);
    assert_eq!(state(&results, backup, false), (Tick::All, 2));
    assert_eq!(state(&results, block, false), (Tick::All, 4));
    let half = [
        "Backup/07/3.jpg",
        "Backup/07/4.jpg",
        "Phone/1.jpg",
        "Phone/2.jpg",
    ];
    assert_eq!(results.names(&session, Mode::Duplicates), half);
    results.toggle(block, false);
    assert!(results.goes(Mode::Duplicates).is_empty());

    // Also when the chosen line is the first one.
    results.toggle(backup, false);
    results.toggle(folder, true);
    let left = ["Backup/1.jpg", "Backup/2.jpg"];
    assert_eq!(results.names(&session, Mode::Duplicates), left);
    results.toggle(folder, true);
    assert_eq!(state(&results, backup, false), (Tick::All, 4));
    results.untick_all(Mode::Duplicates);

    // With nothing ticked, a folder keeps the first line too.
    results.toggle(folder, true);
    assert_eq!(
        results.names(&session, Mode::Duplicates),
        ["Phone/07/3.jpg", "Phone/07/4.jpg"]
    );
}

#[test]
fn ignoring_the_copy_that_stays_keeps_another_one() {
    let disk = Disk::new(&[("A/1", "song"), ("B/1", "song"), ("C/1", "song")]);
    let mut session = disk.session(&["A", "B", "C"], &[]);
    let mut results = run(&session);
    let (set, _) = results.set_at(disk.path("A/1"));
    results.toggle(Item::Set(set), false);
    assert_eq!(results.names(&session, Mode::Duplicates), ["B/1", "C/1"]);
    session.ignore(Side::Cleanup, 0, &disk.path("A/1"), true);
    assert!(results.follow(&session));
    assert_eq!(results.names(&session, Mode::Duplicates), ["C/1"]);
    session.ignore(Side::Cleanup, 1, &disk.path("B/1"), true);
    assert!(results.follow(&session));
    assert!(results.goes(Mode::Duplicates).is_empty());
}

#[test]
fn the_shortest_name_stays_in_the_same_folder() {
    let disk = Disk::new(&[
        ("Phone/a (1).jpg", "photo"),
        ("Phone/a.jpg", "photo"),
        ("Phone/Copy of a.jpg", "photo"),
    ]);
    let session = disk.session(&["Phone"], &[]);
    let mut results = run(&session);
    let (set, block) = results.set_at(disk.path("Phone/a.jpg"));
    assert_eq!(results.path(Item::Set(set)), disk.path("Phone/a.jpg"));
    results.toggle(Item::Block(block), false);
    let longer = ["Phone/Copy of a.jpg", "Phone/a (1).jpg"];
    assert_eq!(results.names(&session, Mode::Duplicates), longer);
    // It is a line for each file, and the line of the folder stands for all of them.
    let say = |item| results.choice(item, true).unwrap().1;
    assert_eq!(say(Item::Set(set)), format!("✓ 2 to {BIN}"));
}

/// Small numbers that look random, and are the same each time.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}

/// Whatever the user clicks, one copy of everything stays, a checkbox is never more than two clicks away from
/// nothing, and the results after a deletion are those of a new scan.
#[test]
fn any_clicks_then_a_deletion() {
    let mut chosen = 0;
    let mut deleted = 0;
    for seed in 0..60 {
        let mut random = Random(seed);
        let disk = Disk::new(&[]);
        for folder in ["Old", "New", "Photos"] {
            fs::create_dir_all(disk.path(folder)).unwrap();
            for _ in 0..random.below(16) {
                let inside = ["", "/07", "/07/Beach", "/08"][random.below(4)];
                let name = ["a", "b", "c", ".d", "Thumbs.db"][random.below(5)];
                let path = disk.path(&format!("{folder}{inside}/{name}"));
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(
                    path,
                    ["", "1", "22", "333", "4444", "55555", "7"][random.below(7)],
                )
                .unwrap();
            }
        }
        let session = disk.session(&["Old", "New"], &["Photos"]);
        let mut results = run(&session);
        let mode = [Mode::Missing, Mode::Duplicates][random.below(2)];
        for _ in 0..random.below(7) {
            let rows = clickable(&results, mode, &mut random);
            if rows.is_empty() {
                break;
            }
            let (item, is_inside) = rows[random.below(rows.len())];
            results.toggle(item, is_inside);
            check_rules(&results, seed);
            if mode == Mode::Duplicates && random.below(3) == 0 {
                chosen += pick_and_check(&mut results, &disk, &mut random);
                check_rules(&results, seed);
            }
        }
        for (item, is_inside) in clickable(&results, mode, &mut random) {
            let before = results.goes(mode).clone();
            results.toggle(item, is_inside);
            if results.ticked(item, is_inside).tick() != Tick::Nothing {
                assert_eq!(
                    results.ticked(item, is_inside).tick(),
                    Tick::All,
                    "{seed} {item:?}"
                );
                results.toggle(item, is_inside);
            }
            assert_eq!(
                results.ticked(item, is_inside).tick(),
                Tick::Nothing,
                "{seed} {item:?}"
            );
            results.ticks.edit(mode).files = before;
        }

        // The engine has its own tests. Here, only what the window shows after it.
        let goes = results.goes(mode).clone();
        for &file in &goes {
            fs::remove_file(&results.report.files[file].path).unwrap();
        }
        deleted += goes.len();
        let (after, _) = results.copy().without(&goes, &[]);
        let again = run(&session);
        assert_eq!(after.totals(), again.totals(), "{seed}");
        assert_eq!(after.headline(), again.headline(), "{seed}");
        assert_eq!(
            after.duplicates_headline(),
            again.duplicates_headline(),
            "{seed}"
        );
        let list = View {
            as_list: true,
            ..View::default()
        };
        let say = |results: &Results| -> Vec<(PathBuf, String)> {
            let rows = results.rows(&list).into_iter();
            rows.map(|row| (results.path(row.item).into(), results.answer(row.item).1))
                .collect()
        };
        assert_eq!(say(&after), say(&again), "{seed}");
        let twins = |results: &Results| -> Vec<(PathBuf, usize, String)> {
            let view = duplicates::View {
                as_list: true,
                ..duplicates::View::default()
            };
            let rows = results.duplicate_rows(&view, "").into_iter();
            let rows = rows.filter(|row| matches!(row.item, Item::Set(_)));
            let mut twins: Vec<_> = rows
                .map(|row| {
                    let copies = results.duplicates.files_behind(row.item, results.ground());
                    let path = results.path(row.item).to_path_buf();
                    (
                        path,
                        copies[0].1.len(),
                        results.duplicates.gain_text(row.item),
                    )
                })
                .collect();
            twins.sort();
            twins
        };
        assert_eq!(twins(&after), twins(&again), "{seed}");
    }
    assert!(deleted > 100, "{deleted}");
    assert!(chosen > 50, "{chosen}");
}

/// One copy of each file stays, what the filters hide does not change, and the menu has said how many copies it
/// would add. Returns this number.
fn pick_and_check(results: &mut Results, disk: &Disk, random: &mut Random) -> usize {
    let view = duplicates::View {
        kind: [None, Some(Kind::Both), Some(Kind::Cleanup)][random.below(3)],
        ..duplicates::View::default()
    };
    let name = ["", "07", "a"][random.below(3)];
    let lines = results.to_pick(&view, name).lines;
    if lines.is_empty() {
        return 0;
    }
    let (pick, count) = lines[random.below(lines.len())].clone();
    let before = results.goes(Mode::Duplicates).clone();
    results.pick(&pick, &view, name);
    let after = results.goes(Mode::Duplicates);
    assert_eq!(after.difference(&before).count(), count, "{pick:?}");

    let shown = results.duplicates.shown_sets(&view, name);
    let set = |file: &usize| results.duplicates.set_of(*file).unwrap();
    let others = |files: &HashSet<usize>| -> HashSet<usize> {
        let files = files.iter().filter(|file| !shown.contains(&set(file)));
        files.copied().collect()
    };
    assert_eq!(others(&before), others(after));
    for &shown in &shown {
        let count = after.iter().filter(|file| set(file) == shown).count();
        let has_reference = results.duplicates.has_reference(shown);
        match &pick {
            Pick::InReference if !has_reference => {}
            Pick::In(folder) => {
                // All those of the folder, but the last copy.
                let left = results.copies_to_pick(shown).into_iter();
                let left = left.flat_map(|copies| copies.files).filter(|file| {
                    results.report.files[*file].path.starts_with(folder) && !after.contains(file)
                });
                let left = left.count();
                assert!(
                    left == 0 || left == 1 && count == results.most(shown),
                    "{pick:?}"
                );
            }
            _ => assert_eq!(count, results.most(shown), "{pick:?}"),
        }
    }
    if matches!(pick, Pick::InReference | Pick::In(_)) {
        assert!(before.is_subset(after), "{pick:?}");
    }
    // The same line again changes nothing.
    let again = results.to_pick(&view, name).lines;
    let again = again.iter().find(|(other, _)| *other == pick);
    assert_eq!(again.unwrap().1, 0, "{pick:?}");
    assert!(disk.path("Photos").exists());
    count
}

#[test]
fn a_line_of_the_menu_selects_what_it_says() {
    let disk = Disk::new(&[
        ("Photos/sorted.jpg", "sorted"),
        ("Backup/sorted.jpg", "sorted"),
        ("Phone/sorted.jpg", "sorted"),
        ("Backup/Camera/a.jpg", "in both"),
        ("Phone/a.jpg", "in both"),
        ("Backup/b.jpg", "twice there"),
        ("Backup/Camera/b.jpg", "twice there"),
        ("Phone/Old/b.jpg", "twice there"),
        ("Phone/Camera/c.jpg", "not in Backup"),
        ("Phone/Camera/c (1).jpg", "not in Backup"),
        // Without any copy: there is no line for this folder.
        ("Tablet/d.jpg", "only there"),
    ]);
    for (path, days) in [
        ("Backup/Camera/a.jpg", 20_000),
        ("Phone/a.jpg", 20_100),
        ("Backup/b.jpg", 20_300),
        ("Backup/Camera/b.jpg", 20_200),
        ("Phone/Old/b.jpg", 20_200),
        ("Phone/Camera/c.jpg", 20_300),
        ("Phone/Camera/c (1).jpg", 20_100),
    ] {
        let file = fs::File::options().write(true).open(disk.path(path));
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(days * 86_400);
        file.unwrap().set_modified(time).unwrap();
    }
    let session = disk.session(&["Backup", "Phone", "Tablet"], &["Photos"]);
    let mut results = run(&session);
    let all = duplicates::View::default();
    let backup = Pick::In(disk.path("Backup"));
    let phone = Pick::In(disk.path("Phone"));
    let names = |results: &Results| {
        let mut names = results.names(&session, Mode::Duplicates);
        names.sort_unstable();
        names
    };
    for (pick, goes) in [
        (
            &Pick::InReference,
            vec!["Backup/sorted.jpg", "Phone/sorted.jpg"],
        ),
        (
            &backup,
            vec![
                "Backup/Camera/a.jpg",
                "Backup/Camera/b.jpg",
                "Backup/b.jpg",
                "Backup/sorted.jpg",
            ],
        ),
        (
            &phone,
            // There is no copy of `c.jpg` elsewhere: one stays.
            vec![
                "Phone/Camera/c (1).jpg",
                "Phone/Old/b.jpg",
                "Phone/a.jpg",
                "Phone/sorted.jpg",
            ],
        ),
        (
            &Pick::AllButOldest,
            // Two copies of `b.jpg` have the same date: the shortest path stays.
            vec![
                "Backup/Camera/b.jpg",
                "Backup/b.jpg",
                "Backup/sorted.jpg",
                "Phone/Camera/c.jpg",
                "Phone/a.jpg",
                "Phone/sorted.jpg",
            ],
        ),
        (
            &Pick::AllButShortestPath,
            vec![
                "Backup/Camera/a.jpg",
                "Backup/Camera/b.jpg",
                "Backup/sorted.jpg",
                "Phone/Camera/c (1).jpg",
                "Phone/Old/b.jpg",
                "Phone/sorted.jpg",
            ],
        ),
    ] {
        results.untick_all(Mode::Duplicates);
        results.pick(pick, &all, "");
        assert_eq!(names(&results), goes, "{pick:?}");
    }

    // One folder, then the other: they add up, and the last copies stay.
    results.untick_all(Mode::Duplicates);
    results.pick(&backup, &all, "");
    let counts: Vec<usize> = results
        .to_pick(&all, "")
        .lines
        .iter()
        .map(|l| l.1)
        .collect();
    // The last two lines would change what is ticked: they decide for all the copies.
    assert_eq!(counts, [1, 0, 2, 3, 3]);
    results.pick(&phone, &all, "");
    assert_eq!(
        names(&results),
        [
            "Backup/Camera/a.jpg",
            "Backup/Camera/b.jpg",
            "Backup/b.jpg",
            "Backup/sorted.jpg",
            "Phone/Camera/c (1).jpg",
            "Phone/sorted.jpg",
        ]
    );

    // Only what the filters show.
    results.untick_all(Mode::Duplicates);
    results.pick(&Pick::AllButShortestPath, &all, "a.jpg");
    assert_eq!(names(&results), ["Backup/Camera/a.jpg"]);
    let both = duplicates::View {
        kind: Some(Kind::Both),
        ..all.clone()
    };
    results.pick(&phone, &both, "");
    assert_eq!(names(&results), ["Backup/Camera/a.jpg", "Phone/sorted.jpg"]);

    let there = |view: &duplicates::View, name: &str| results.to_pick(view, name);
    let picks = |there: ToPick| -> Vec<Pick> { there.lines.into_iter().map(|l| l.0).collect() };
    let found = there(&all, "");
    assert_eq!((found.files, found.is_waiting), (4, false));
    assert!(found.has_reference && found.has_only_cleanup);
    assert_eq!(picks(found).len(), 5);
    assert_eq!(picks(there(&both, "")), [Pick::InReference, backup, phone]);
    // All its copies are in the same folder.
    let last = [Pick::AllButOldest, Pick::AllButShortestPath];
    assert_eq!(picks(there(&all, "c.jpg")), last);
}

/// The rows that have a checkbox. In Duplicates, the blocks are opened or not.
fn clickable(results: &Results, mode: Mode, random: &mut Random) -> Vec<(Item, bool)> {
    let rows = match mode {
        Mode::Missing => results.rows(&View {
            opened: (0..results.folders.len())
                .map(|folder| (folder, true))
                .collect(),
            ..View::default()
        }),
        Mode::Duplicates => {
            let mut view = duplicates::View {
                as_list: random.below(2) == 0,
                ..duplicates::View::default()
            };
            for _ in 0..4 {
                for row in results.duplicate_rows(&view, "") {
                    view.opened.insert(row.item, true);
                }
            }
            results.duplicate_rows(&view, "")
        }
    };
    let rows = rows
        .into_iter()
        .filter(|row| !matches!(row.item, Item::Count(_)));
    let rows = rows.map(|row| (row.item, row.depth > 0 && mode == Mode::Duplicates));
    rows.filter(|(item, is_inside)| results.ticked(*item, *is_inside).can_change())
        .collect()
}

fn check_rules(results: &Results, seed: u64) {
    for file in results.goes(Mode::Missing) {
        let status = &results.report.files[*file].status;
        assert!(matches!(status, Status::Safe(_) | Status::Empty), "{seed}");
    }
    let goes = results.goes(Mode::Duplicates);
    for file in goes {
        let stays = results.copies_that_stay(*file, goes, 1);
        assert_eq!(stays.len(), 1, "{seed}");
        let content = |path: &Path| fs::read(path).unwrap();
        assert_eq!(
            content(&stays[0].0),
            content(&results.report.files[*file].path),
            "{seed}"
        );
    }
}
