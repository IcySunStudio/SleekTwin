use std::fs;

use sleektwin_core::{NewCopy, News, Options, Progress, Rule, watch};
use tempfile::TempDir;

use super::*;
use crate::results::{Results, Tone};
use crate::session::{How, Place as Chosen, Session};

struct Disk(TempDir);

impl Disk {
    /// Each line is a content, then the files that have it.
    fn new(files: &[(&str, &[&str])]) -> Disk {
        let disk = Disk(tempfile::tempdir().unwrap());
        for (content, paths) in files {
            paths
                .iter()
                .for_each(|path| disk.write(path, content.as_bytes()));
        }
        disk
    }

    fn write(&self, path: &str, content: &[u8]) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn path(&self, name: &str) -> PathBuf {
        let root = self.0.path().canonicalize().unwrap();
        root.join(name.split('/').collect::<PathBuf>())
    }

    fn session(&self, cleanup: &[&str], reference: &[&str]) -> Session {
        let mut session = Session::default();
        for (side, folders) in [(Side::Cleanup, cleanup), (Side::Reference, reference)] {
            for folder in folders {
                let place = Chosen::find(&self.path(folder)).unwrap();
                session.add(side, place, How::Button);
            }
        }
        session
    }
}

fn options(session: &Session) -> Options {
    let folders = |side| session.folders(side).iter().map(|f| f.shown.clone());
    Options {
        cleanup: folders(Side::Cleanup).collect(),
        reference: folders(Side::Reference).collect(),
        ignore: session.rules(),
        threads: 1,
        duplicates: true,
        skip_hidden: session.always.hidden,
        cache: None,
    }
}

/// Learns everything on the way, as the window does.
fn run(session: &Session) -> Results {
    let mut results = None;
    let end = watch(&options(session), &Progress::default(), |news| {
        match (news, &mut results) {
            (News::First(report), none) => {
                *none = Some(Results::first(session.clone(), *report));
            }
            (News::Files(answers), Some(results)) => results.learn(answers),
            (News::Twins(from, sets), Some(results)) => {
                results.learn_twins(from, sets);
            }
            _ => unreachable!(),
        }
    });
    let mut results = results.unwrap();
    results.finish(end.unwrap());
    results
}

/// The rows as text.
fn show(results: &Results, session: &Session, view: &View, text: &str) -> Vec<String> {
    let (duplicates, ground) = (results.duplicates(), results.ground());
    let shown = |side: Side, path: &Path| {
        let path = crate::results::place(session, side, path).replace('\\', "/");
        match side {
            Side::Cleanup => format!("- {path}"),
            Side::Reference => format!("= {path}"),
        }
    };
    let rows = results.duplicate_rows(view, text).into_iter();
    let rows = rows.map(|row| {
        let (_, answer) = results.answer(row.item);
        let indent = "  ".repeat(row.depth);
        match row.item {
            Item::Block(block) => {
                let (title, note) = duplicates.title(block, ground);
                let title = [title, note].join(" ");
                format!("# {}, {}", title.trim(), duplicates.gain_of_item(row.item))
            }
            Item::Place(block, place) => {
                let place = &duplicates.content(block, ground).places[place];
                let spread = match place.spread {
                    0 => String::new(),
                    n => format!(" over {n}"),
                };
                let path = shown(place.side, &place.path);
                format!("{path}{spread}, {}: {answer}", place.count())
            }
            Item::Count(block) => duplicates.subfolders(block, ground),
            Item::Inside(_, folder) => {
                format!("{indent}{}/: {answer}", duplicates.folder_name(folder))
            }
            Item::Set(_) if row.depth == 0 => {
                let title = name(results.path(row.item));
                format!("# {title}, {}", duplicates.gain_of_item(row.item))
            }
            Item::Set(_) => format!("{indent}{}", name(results.path(row.item))),
            Item::Copy(set, copy) => {
                let (side, path, _) = duplicates.copies(set, ground).nth(copy).unwrap();
                format!("{}: {answer}", shown(side, path))
            }
            _ => unreachable!(),
        }
    });
    rows.collect()
}

fn all_open(results: &Results) -> View {
    let mut view = View::default();
    loop {
        let rows = results.duplicate_rows(&view, "");
        let closed = rows
            .iter()
            .filter(|row| matches!(row.item, Item::Block(_) | Item::Inside(..)) && !row.is_open);
        let closed: Vec<Item> = closed.map(|row| row.item).collect();
        if closed.is_empty() {
            return view;
        }
        view.opened
            .extend(closed.into_iter().map(|item| (item, true)));
    }
}

#[test]
fn two_backups_are_one_block_with_all_their_folders() {
    let disk = Disk::new(&[
        (
            "11",
            &["Old/Camera/a.jpg", "New/Camera/a.jpg", "Photos/Beach/a.jpg"],
        ),
        (
            "222",
            &[
                "Old/Camera/07/b.jpg",
                "New/Camera/07/b.jpg",
                "Photos/Lake/b.jpg",
            ],
        ),
        (
            "3333",
            &[
                "Old/Camera/07/x/y/c.jpg",
                "New/Camera/07/x/y/c.jpg",
                "Photos/Lake/c.jpg",
            ],
        ),
        // The same photos somewhere else in the other backup.
        (
            "4",
            &[
                "Old/Sent/d.jpg",
                "New/WhatsApp/Sent images/d.jpg",
                "Photos/Lake/d.jpg",
            ],
        ),
        (
            "5",
            &[
                "Old/Sent/e.jpg",
                "New/WhatsApp/Sent images/e.jpg",
                "Photos/Lake/e.jpg",
            ],
        ),
        ("only here", &["New/Camera/f.jpg"]),
    ]);
    let session = disk.session(&["Old", "New"], &["Photos"]);
    let results = run(&session);
    assert_eq!(
        show(&results, &session, &all_open(&results), ""),
        [
            "# 3 identical files, 18",
            "= Photos over 2, 3 files: Always kept",
            "- New/Camera, 3 of 4 files: ✓ 3 files safe",
            "- Old/Camera, all its files: ✓ Safe to delete",
            "3 files, 3 subfolders",
            "  07/: ✓ 2 files safe",
            "    x/: ✓ 1 file safe",
            "      y/: ✓ 1 file safe",
            "        c.jpg",
            "    b.jpg",
            "  a.jpg",
            "# 2 identical files, 4",
            "= Lake, 2 of 4 files: Always kept",
            "- New/WhatsApp/Sent images, all its files: ✓ Safe to delete",
            "- Old/Sent, all its files: ✓ Safe to delete",
            "2 files",
            "  d.jpg",
            "  e.jpg",
        ]
    );
    assert_eq!(results.duplicates_headline().0, "22 bytes can be freed");
}

#[test]
fn identical_folders_are_blocks_by_themselves() {
    let disk = Disk::new(&[
        ("1", &["Phone/Ski trip/a.jpg", "Photos/2026/Ski/a.jpg"]),
        (
            "22",
            &["Phone/Ski trip/Day 2/b.jpg", "Photos/2026/Ski/Day 2/b.jpg"],
        ),
        // These have another file in Reference: their files are together.
        ("333", &["Phone/Lake/c.jpg", "Photos/2026/Lake/c.jpg"]),
        ("other", &["Photos/2026/Lake/other.jpg"]),
        ("4444", &["Phone/Camera/d.jpg", "Photos/2025/d.jpg"]),
        ("another", &["Photos/2025/another.jpg"]),
    ]);
    let session = disk.session(&["Phone"], &["Photos"]);
    let results = run(&session);
    assert_eq!(
        show(&results, &session, &View::default(), ""),
        [
            "# 2 identical files, 7",
            "= Photos over 2, 2 files: Always kept",
            "- Phone, 2 of 4 files: ✓ 2 files safe",
            "# Ski trip identical folders, 2 files, 3",
            "= 2026/Ski, all its files: Always kept",
            "- Phone/Ski trip, all its files: ✓ Safe to delete",
        ]
    );
}

#[test]
fn without_a_copy_in_reference_one_has_to_stay() {
    let disk = Disk::new(&[
        (
            "11",
            &[
                "Phone/Camera/a.jpg",
                "Phone/Camera/a (1).jpg",
                "Phone/Camera/a (2).jpg",
            ],
        ),
        (
            "222",
            &["Phone/Camera/07/b.jpg", "Phone/Camera/07/b (1).jpg"],
        ),
        ("4444", &["Photos/Italy/c.jpg", "Photos/Best/c.jpg"]),
        ("55555", &["Photos/Italy/d.jpg", "Photos/Best/d.jpg"]),
    ]);
    let session = disk.session(&["Phone"], &["Photos"]);
    let results = run(&session);
    assert_eq!(
        show(&results, &session, &all_open(&results), ""),
        [
            "# 2 files with copies in the same folder, 7",
            "- Phone/Camera, all its files: Keep one",
            "2 files, 1 subfolder",
            "  07/: Keep one",
            "    b.jpg",
            "  a.jpg",
            // Nothing is deleted there: these are only to know.
            "# Best identical folders, 2 files, 0",
            "= Best, all its files: Always kept",
            "= Italy, all its files: Always kept",
            "2 files",
            "  d.jpg",
            "  c.jpg",
        ]
    );
    let duplicates = results.duplicates();
    let kinds = [
        None,
        Some(Kind::Both),
        Some(Kind::Cleanup),
        Some(Kind::Reference),
    ];
    // As many as there are on screen: blocks, or files.
    let counts = |as_list| kinds.map(|kind| duplicates.count(kind, as_list));
    assert_eq!(counts(false), [2, 0, 1, 1]);
    assert_eq!(counts(true), [4, 0, 2, 2]);
    let view = View {
        as_list: true,
        kind: Some(Kind::Cleanup),
        ..View::default()
    };
    assert_eq!(
        show(&results, &session, &view, ""),
        [
            "# a.jpg, 4",
            "- Phone/Camera/a.jpg: Keep one",
            "- Phone/Camera/a (1).jpg: Keep one",
            "- Phone/Camera/a (2).jpg: Keep one",
            "# b.jpg, 3",
            "- Phone/Camera/07/b.jpg: Keep one",
            "- Phone/Camera/07/b (1).jpg: Keep one",
        ]
    );
}

/// Videos that look identical may not be.
#[test]
fn nothing_is_safe_before_it_is_read_in_full() {
    let disk = Disk::new(&[]);
    for (video, middle) in [("a.mp4", 1), ("07/b.mp4", 2)] {
        let mut content = vec![0; 300_000];
        content[150_000] = middle;
        content[0] = middle;
        for side in ["Phone/Camera", "Photos/Lake"] {
            disk.write(&format!("{side}/{video}"), &content);
        }
    }
    disk.write("Phone/Camera/07/c.jpg", b"only here");
    let session = disk.session(&["Phone"], &["Photos"]);
    let mut first = None;
    let _ = watch(&options(&session), &Progress::default(), |news| {
        if let News::First(report) = news {
            first = Some(report);
        }
    });
    let mut results = Results::first(session.clone(), *first.unwrap());
    let rows = |results: &Results, answer: &str| {
        let rows = show(results, &session, &all_open(results), "");
        assert_eq!(
            rows,
            [
                "# 2 files that look identical, 600000".to_string(),
                "= Lake, all its files: Always kept".into(),
                format!("- Phone/Camera, 2 of 3 files: {answer}"),
                "2 files, 1 subfolder".into(),
                format!("  07/: {answer}"),
                "    b.mp4".into(),
                "  a.mp4".into(),
            ]
        );
    };
    rows(&results, "Checking…");
    assert_eq!(results.duplicates().gain, 0);
    // The same after a pause: what was not read is never an answer.
    results.pause(0.5);
    rows(&results, "Not checked");
}

/// The words of the first block, before its videos are read in full and after it.
#[test]
fn a_block_says_that_it_is_not_sure_yet() {
    let words = |videos: &[(u8, &str)]| {
        let disk = Disk::new(&[]);
        for (content, path) in videos {
            disk.write(path, &vec![*content; 300_000]);
        }
        let session = disk.session(&["Phone"], &["Photos"]);
        let mut first = None;
        let _ = watch(&options(&session), &Progress::default(), |news| {
            if let News::First(report) = news {
                first = Some(report);
            }
        });
        let first = Results::first(session.clone(), *first.unwrap());
        [first, run(&session)].map(|results| {
            let duplicates = results.duplicates();
            let item = results.duplicate_rows(&View::default(), "")[0].item;
            let Item::Block(block) = item else {
                panic!("these files are together");
            };
            let (title, note) = duplicates.title(block, results.ground());
            format!("{title}, {note}, {}", duplicates.gain_text(item))
        })
    };
    let same = [(1, "Phone/Ski/a.mp4"), (2, "Phone/Ski/b.mp4")];
    let sorted = [(1, "Photos/Lake/a.mp4"), (2, "Photos/Lake/b.mp4")];
    let other = [(3, "Phone/Ski/c.mp4")];
    assert_eq!(
        words(&[&same[..], &sorted, &other].concat()),
        [
            "2 files that look identical, , Up to 600.0 KB to free",
            "2 identical files, , 600.0 KB to free",
        ]
    );
    assert_eq!(
        words(&[&same[..], &sorted].concat()),
        [
            "Ski, folders that look identical, 2 files, Up to 600.0 KB to free",
            "Ski, identical folders, 2 files, 600.0 KB to free",
        ]
    );
    let again = [(1, "Phone/Ski/a (1).mp4"), (2, "Phone/Ski/b (1).mp4")];
    assert_eq!(
        words(&[&same[..], &again, &[(4, "Photos/d.mp4")]].concat()),
        [
            "2 files, that look identical, in the same folder, Up to 600.0 KB to free",
            "2 files, with copies in the same folder, 600.0 KB to free",
        ]
    );
}

#[test]
fn a_missing_file_says_where_its_other_copies_are() {
    let disk = Disk::new(&[
        ("twice", &["Phone/a.jpg", "Phone/WhatsApp/a.jpg"]),
        (
            "three times",
            &["Phone/b.jpg", "Phone/1/b.jpg", "Phone/2/b.jpg"],
        ),
        ("once", &["Phone/c.jpg"]),
        ("sorted", &["Photos/d.jpg"]),
    ]);
    let mut session = disk.session(&["Phone"], &["Photos"]);
    let mut results = run(&session);
    let note = |results: &Results, name: &str| {
        let path = disk.path(name);
        let files = &results.report().files;
        results.missing_note(files.iter().position(|file| file.path == path).unwrap())
    };
    let one = "Not in Reference. 1 other copy in Cleanup.";
    assert_eq!(note(&results, "Phone/a.jpg"), one);
    let two = "Not in Reference. 2 other copies in Cleanup.";
    assert_eq!(note(&results, "Phone/1/b.jpg"), two);
    assert_eq!(note(&results, "Phone/c.jpg"), "Not in Reference.");
    // An ignored copy is not counted.
    session.ignore(Side::Cleanup, 0, &disk.path("Phone/2/b.jpg"), true);
    assert!(results.follow(&session));
    assert_eq!(note(&results, "Phone/1/b.jpg"), one);
}

/// Everything that has a copy is safe, but the folder has more than that.
#[test]
fn a_folder_with_something_else_says_it() {
    let disk = Disk::new(&[
        ("11", &["Phone/Camera/a.jpg", "Photos/Lake/a.jpg"]),
        ("222", &["Phone/Camera/b.jpg", "Photos/Lake/b.jpg"]),
        ("only here", &["Phone/Camera/c.jpg"]),
    ]);
    let mut session = disk.session(&["Phone"], &["Photos"]);
    let answer = |results: &Results, session: &Session| {
        show(results, session, &View::default(), "").remove(2)
    };
    let mut results = run(&session);
    assert_eq!(
        answer(&results, &session),
        "- Phone/Camera, 2 of 3 files: ✓ 2 files safe"
    );
    session.ignore(Side::Cleanup, 0, &disk.path("Phone/Camera/c.jpg"), true);
    assert!(results.follow(&session));
    assert_eq!(
        answer(&results, &session),
        "- Phone/Camera, all its files: ✓ Safe, 1 ignored"
    );
}

#[test]
fn a_name_shows_only_what_has_it() {
    let disk = Disk::new(&[
        ("11", &["Old/Camera/a.jpg", "New/Camera/a.jpg"]),
        ("222", &["Old/Camera/07/b.jpg", "New/Camera/07/b.jpg"]),
        ("3", &["Old/notes.txt", "New/sub/notes.txt"]),
    ]);
    let session = disk.session(&["Old", "New"], &["Photos"].map(|_| "Old")[..0]);
    let results = run(&session);
    let show = |text: &str| show(&results, &session, &View::default(), text);
    let places = [
        "- New/Camera, all its files: Keep one",
        "- Old/Camera, all its files: Keep one",
    ];
    let title = "# Camera identical folders, 2 files, 5";
    assert_eq!(show("CAMERA"), [title, places[0], places[1]]);
    assert_eq!(
        show(" b.j "),
        [
            title,
            places[0],
            places[1],
            "2 files, 1 subfolder",
            "  07/: Keep one",
            "    b.jpg"
        ]
    );
    assert_eq!(show("sub").len(), 3);
    assert!(show("nothing").is_empty());
}

/// A small generator, always with the same numbers.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695);
        (self.0 >> 33) as usize % limit
    }
}

/// On random folders: nothing is lost, nothing is counted twice, and both windows agree.
#[test]
fn every_answer_is_right_on_random_folders() {
    let mut followed = 0;
    for seed in 0..60 {
        let mut random = Random(seed);
        let disk = Disk::new(&[]);
        let folders = ["", "/x", "/x/y", "/z", "/.h"];
        for side in ["Old", "New", "Photos"] {
            fs::create_dir_all(disk.path(side)).unwrap();
            for _ in 0..12 {
                let folder = folders[random.below(5)];
                let name = ["a", "b", "c", "d"][random.below(4)];
                // Large enough for some to need a full reading, and to look like each other.
                let content = random.below(9);
                let mut bytes = vec![
                    0;
                    if content < 6 {
                        5 + content % 3
                    } else {
                        140_000
                    }
                ];
                let middle = bytes.len() / 2;
                bytes[middle] = content as u8;
                disk.write(&format!("{side}{folder}/{name}"), &bytes);
            }
        }
        let mut session = disk.session(&["Old", "New"], &["Photos"]);
        session.always.hidden = random.below(2) == 0;
        let mut results = run(&session);
        check(&results, &disk, &session);

        // What is ignored gives the same as a new check without these files.
        for _ in 0..4 {
            let rows = results.duplicate_rows(&View::default(), "");
            let file = random.below(results.report().files.len());
            let path = results.report().files[file].path.clone();
            let folder = session.cleanup_folder_of(&path).unwrap();
            let before = session.clone();
            session.ignore(Side::Cleanup, folder, &path, true);
            assert!(results.follow(&session));
            check(&results, &disk, &session);
            let again = run(&session);
            // File by file: without the ignored ones, a folder can be identical to another one, and have
            // its own block after a new check. Until then, the blocks stay as they are.
            let list = View {
                as_list: true,
                ..View::default()
            };
            let shown = |results: &Results| {
                let mut files = show(results, &session, &list, "");
                files.sort();
                files
            };
            assert_eq!(shown(&results), shown(&again), "{seed}");
            if random.below(2) == 0 {
                session = before;
                assert!(results.follow(&session));
                assert_eq!(results.duplicate_rows(&View::default(), ""), rows);
            }
        }

        // The same for what is always ignored. When a copy in Reference is left out too, only a new check
        // can answer.
        for _ in 0..3 {
            let rule = ["a", "*b", "y", "x/y", "z", ".h", "nothing"][random.below(7)];
            let before = session.clone();
            session.always.added.push(rule.into());
            let again = run(&session);
            check(&again, &disk, &session);
            let late = results.needs_check(&session);
            assert_eq!(results.follow(&session), late.is_none());
            if late.is_none() {
                check(&results, &disk, &session);
                assert_eq!(results.totals(), again.totals(), "{seed} {rule}");
                assert_eq!(
                    results.duplicates().gain,
                    again.duplicates().gain,
                    "{seed} {rule}"
                );
                followed += 1;
                session = before;
                assert!(results.follow(&session));
            } else {
                results = again;
            }
            check(&results, &disk, &session);
        }
    }
    assert!((40..140).contains(&followed), "{followed}");
}

/// On random folders: after a copy of some of the missing files, both windows say the same as after a new
/// check.
#[test]
fn copies_change_the_answers_like_a_new_check() {
    let mut copied = 0;
    for seed in 0..60 {
        let mut random = Random(seed);
        let disk = Disk::new(&[]);
        let folders = ["", "/x", "/x/y", "/z"];
        for side in ["Old", "New", "Photos"] {
            fs::create_dir_all(disk.path(side)).unwrap();
            for _ in 0..8 {
                let folder = folders[random.below(4)];
                let name = ["a", "b", "c", "d"][random.below(4)];
                let content = format!("content {}", random.below(14));
                disk.write(&format!("{side}{folder}/{name}"), content.as_bytes());
            }
        }
        let session = disk.session(&["Old", "New"], &["Photos"]);
        let mut results = run(&session);
        while !results.missing(None).is_empty() {
            let mut missing = results.missing(None);
            missing.retain(|_| random.below(3) == 0);
            let copies: Vec<NewCopy> = missing
                .into_iter()
                .map(|file| {
                    let path = &results.file(file).path;
                    let inside = path.strip_prefix(disk.path("")).unwrap();
                    let copy = disk.path("Photos/To sort").join(inside);
                    fs::create_dir_all(copy.parent().unwrap()).unwrap();
                    fs::copy(path, &copy).unwrap();
                    let modified = copy.metadata().unwrap().modified().ok();
                    (file, copy, modified)
                })
                .collect();
            results.add_copies(&copies);
            copied += copies.len();

            check(&results, &disk, &session);
            let again = run(&session);
            assert_eq!(results.totals(), again.totals(), "{seed}");
            assert_eq!(results.headline(), again.headline(), "{seed}");
            let list = View {
                as_list: true,
                ..View::default()
            };
            let shown = |results: &Results| {
                let mut files = show(results, &session, &list, "");
                files.sort();
                files
            };
            assert_eq!(shown(&results), shown(&again), "{seed}");
        }
    }
    assert!(copied > 100, "{copied}");
}

fn check(results: &Results, disk: &Disk, session: &Session) {
    let (duplicates, ground) = (results.duplicates(), results.ground());
    // Every content, found by reading everything.
    let mut contents: HashMap<Vec<u8>, Vec<PathBuf>> = HashMap::new();
    for (file, result) in results.report().files.iter().enumerate() {
        if !ground.ignored[file] && !matches!(result.status, Status::Ignored(_)) {
            let content = fs::read(&result.path).unwrap();
            contents
                .entry(content)
                .or_default()
                .push(result.path.clone());
        }
    }
    let mut left = vec![disk.path("Photos")];
    while let Some(path) = left.pop() {
        match path.is_dir() {
            true => left.extend(fs::read_dir(path).unwrap().map(|e| e.unwrap().path())),
            false => {
                let content = fs::read(&path).unwrap();
                contents.entry(content).or_default().push(path);
            }
        }
    }
    let photos = disk.path("Photos");
    let rules: Vec<Rule> = session.always.rules().collect();
    let is_ignored = |path: &PathBuf| rules.iter().any(|rule| rule.covers(path, &photos));
    let is_hidden = |path: &PathBuf| path.components().any(|part| part.as_os_str() == ".h");
    contents.retain(|_, files| {
        files.retain(|path| !path.starts_with(&photos) || !is_ignored(path));
        let is_listed = !session.always.hidden || !files.iter().all(is_hidden);
        files.len() > 1 && is_listed
    });
    let mut gain = 0;
    for (content, files) in &contents {
        let there = files.iter().filter(|f| f.starts_with(&photos)).count();
        let freed = files.len() - there.max(1);
        gain += if there == files.len() {
            0
        } else {
            content.len() * freed
        };
    }

    let list = View {
        as_list: true,
        ..View::default()
    };
    let mut shown: Vec<Vec<PathBuf>> = Vec::new();
    for row in results.duplicate_rows(&list, "") {
        if let Item::Set(set) = row.item {
            let copies = duplicates.copies(set, ground);
            let mut files: Vec<_> = copies.map(|(_, path, _)| path.to_path_buf()).collect();
            files.sort();
            shown.push(files);
            let safe = results.answer(row.item).0 == Tone::Safe;
            for (side, _, file) in duplicates.copies(set, ground) {
                // Both windows say the same thing of each file.
                if side == Side::Cleanup {
                    let (tone, _) = results.answer(Item::File(file.unwrap()));
                    assert_eq!(tone == Tone::Safe, safe);
                }
            }
        }
    }
    shown.sort();
    let mut expected: Vec<Vec<PathBuf>> = contents.into_values().collect();
    expected.iter_mut().for_each(|files| files.sort());
    expected.sort();
    assert_eq!(shown, expected);
    assert_eq!(duplicates.gain, gain as u64);

    // Each file is in one block only, where the block says it is.
    let mut in_blocks = 0;
    for row in results.duplicate_rows(&all_open(results), "") {
        match row.item {
            Item::Set(_) => in_blocks += 1,
            Item::Place(block, place) => {
                let place = &duplicates.content(block, ground).places[place];
                assert!(place.path.is_dir() && place.files <= place.total.max(place.files));
                // A whole folder can only go when the other window agrees.
                if results.answer(row.item).1 == "✓ Safe to delete" {
                    let folder = place.folder.unwrap();
                    assert_eq!(results.answer(Item::Folder(folder)).0, Tone::Safe);
                }
            }
            _ => {}
        }
    }
    assert_eq!(in_blocks, shown.len());
}
