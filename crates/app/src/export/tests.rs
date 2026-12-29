use std::fs;

use sleektwin_core::{Doubt, FileResult, Options, Progress, Report, Suspect, check, display_path};
use tempfile::TempDir;

use super::*;
use crate::results::Sort;
use crate::session::{How, Place};

/// The way the user writes it. On Windows, the real path starts with more.
fn root_of(disk: &TempDir) -> PathBuf {
    display_path(&disk.path().canonicalize().unwrap()).into()
}

/// Each file is a path in Phone (Cleanup) or Photos (Reference), with its content.
fn results(files: &[(&str, &str)], rules: &[&str]) -> (TempDir, Session, Results) {
    let disk = tempfile::tempdir().unwrap();
    let root = root_of(&disk);
    for (path, content) in files {
        let path = root.join(path.split('/').collect::<PathBuf>());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    let mut session = Session::default();
    session.always.added = rules.iter().map(|rule| rule.to_string()).collect();
    for (side, folder) in [(Side::Cleanup, "Phone"), (Side::Reference, "Photos")] {
        let place = Place::find(&root.join(folder)).unwrap();
        session.add(side, place, How::Button);
    }
    let folders = |side| session.folders(side).iter().map(|f| f.real.clone());
    let options = Options {
        cleanup: folders(Side::Cleanup).collect(),
        reference: folders(Side::Reference).collect(),
        ignore: session.rules(),
        threads: 2,
        duplicates: true,
        skip_hidden: false,
        cache: None,
    };
    let report = check(&options, &Progress::default()).unwrap();
    let results = Results::new(session.clone(), report);
    (disk, session, results)
}

/// Reads the text the way a spreadsheet does.
fn read(text: &str, separator: char) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap();
    let (mut lines, mut line, mut cell) = (Vec::new(), Vec::new(), String::new());
    let mut is_quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if is_quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' => is_quoted = !is_quoted,
            _ if is_quoted => cell.push(c),
            '\r' => {}
            '\n' => {
                line.push(std::mem::take(&mut cell));
                lines.push(std::mem::take(&mut line));
            }
            _ if c == separator => line.push(std::mem::take(&mut cell)),
            _ => cell.push(c),
        }
    }
    assert!(cell.is_empty() && line.is_empty() && !is_quoted);
    lines
}

/// The lines after the titles, with the paths from the folder of the test.
fn lines(
    (disk, session, results): &(TempDir, Session, Results),
    shown: &Shown,
) -> Vec<Vec<String>> {
    let table = Table::new(results, session, shown, ';');
    let lines = read(&table.text, ';');
    assert!(lines.iter().all(|line| line.len() == lines[0].len()));
    assert_eq!(table.rows, lines.len() - 1);
    let root = root_of(disk).join("").display().to_string();
    let cell = |cell: String| cell.replace(&root, "").replace('\\', "/");
    let lines = lines.into_iter().skip(1);
    lines
        .map(|line| line.into_iter().map(cell).collect())
        .collect()
}

fn shown(mode: Mode, view: View) -> Shown {
    Shown {
        mode,
        view,
        duplicates: duplicates::View::default(),
    }
}

/// Some of the columns, side by side.
fn columns(lines: &[Vec<String>], columns: &[usize]) -> Vec<String> {
    let line = |line: &Vec<String>| {
        let cells = columns.iter().map(|column| line[*column].as_str());
        cells.collect::<Vec<_>>().join(" | ")
    };
    lines.iter().map(line).collect()
}

const FILES: [(&str, &str); 8] = [
    ("Phone/Camera/a.jpg", "nowhere else"),
    ("Phone/Camera/b.jpg", "sorted"),
    ("Phone/Camera/part.tmp", "not needed"),
    ("Phone/Thumbs.db", "made by Windows"),
    ("Phone/empty.txt", ""),
    ("Photos/2026/b.jpg", "sorted"),
    ("Photos/Best of/sunset.jpg", "sorted"),
    ("Photos/2026/other.jpg", "not in Cleanup"),
];

#[test]
fn the_table_is_what_the_list_shows() {
    let results = results(&FILES, &["*.tmp"]);
    let by_name = View {
        sort: Sort::Name,
        ..View::default()
    };
    let all = lines(&results, &shown(Mode::Missing, by_name.clone()));
    assert_eq!(
        columns(&all, &[0, 1, 2, 4, 5, 6]),
        [
            "Missing | Phone/Camera/a.jpg | 12 |  |  | ",
            "Safe to delete | Phone/Camera/b.jpg | 6 | Photos/2026/b.jpg | 1 | ",
            "Safe to delete | Phone/empty.txt | 0 |  |  | Empty, nothing to lose",
        ]
    );
    // The date is in a form that spreadsheets understand.
    let date = &all[0][3];
    assert!(jiff::civil::DateTime::strptime("%Y-%m-%d %H:%M:%S", date).is_ok());

    let ignored = View {
        filter: Filter::Ignored,
        ..by_name.clone()
    };
    assert_eq!(
        columns(&lines(&results, &shown(Mode::Missing, ignored)), &[0, 1, 6]),
        [
            "Ignored by you | Phone/Camera/part.tmp | *.tmp",
            "System leftover | Phone/Thumbs.db | Goes with its folder",
        ]
    );
    let missing = View {
        filter: Filter::Missing,
        ..View::default()
    };
    let missing = shown(Mode::Missing, missing);
    assert_eq!(missing.file_name(), "Missing files.csv");
    assert_eq!(
        columns(&lines(&results, &missing), &[1]),
        ["Phone/Camera/a.jpg"]
    );
    let named = View {
        name: "B.jp".into(),
        ..View::default()
    };
    assert_eq!(
        columns(&lines(&results, &shown(Mode::Missing, named)), &[1]),
        ["Phone/Camera/b.jpg"]
    );
    let from_the_end = View {
        reversed: true,
        ..by_name
    };
    assert_eq!(
        columns(&lines(&results, &shown(Mode::Missing, from_the_end)), &[1]),
        [
            "Phone/empty.txt",
            "Phone/Camera/b.jpg",
            "Phone/Camera/a.jpg"
        ]
    );
}

#[test]
fn a_file_ignored_since_the_scan_leaves_the_table() {
    let (disk, mut session, mut results) = results(&FILES, &[]);
    session.always.added = vec!["a.jpg".into()];
    assert!(results.follow(&session));
    let all = (disk, session, results);
    let ignored = View {
        filter: Filter::Ignored,
        name: "a.jpg".into(),
        ..View::default()
    };
    assert_eq!(
        columns(&lines(&all, &shown(Mode::Missing, ignored)), &[0, 1, 6]),
        ["Ignored by you | Phone/Camera/a.jpg | a.jpg"]
    );
    let left = lines(&all, &shown(Mode::Missing, View::default()));
    assert!(left.iter().all(|line| line[1] != "Phone/Camera/a.jpg"));
}

#[test]
fn each_copy_has_a_line() {
    let results = results(
        &[
            ("Phone/large 1.mp4", "a much longer content"),
            ("Phone/large 2.mp4", "a much longer content"),
            ("Phone/b.jpg", "sorted"),
            ("Phone/alone.jpg", "nowhere else"),
            ("Photos/b.jpg", "sorted"),
            ("Photos/old.jpg", "twice"),
            ("Photos/older.jpg", "twice"),
        ],
        &[],
    );
    let duplicates = shown(Mode::Duplicates, View::default());
    assert_eq!(duplicates.file_name(), "Duplicates.csv");
    assert_eq!(
        columns(&lines(&results, &duplicates), &[0, 1, 2, 3, 5]),
        [
            "1 | Cleanup | Phone/large 1.mp4 | 21 | Keep one",
            "1 | Cleanup | Phone/large 2.mp4 | 21 | Keep one",
            "2 | Reference | Photos/b.jpg | 6 | Always kept",
            "2 | Cleanup | Phone/b.jpg | 6 | Safe to delete",
            "3 | Reference | Photos/old.jpg | 5 | Always kept",
            "3 | Reference | Photos/older.jpg | 5 | Always kept",
        ]
    );
    // With the filters of that window.
    let both = Shown {
        duplicates: duplicates::View {
            kind: Some(duplicates::Kind::Both),
            ..duplicates::View::default()
        },
        ..duplicates.clone()
    };
    assert_eq!(lines(&results, &both).len(), 2);
    let named = Shown {
        view: View {
            name: "large".into(),
            ..View::default()
        },
        ..duplicates
    };
    assert_eq!(lines(&results, &named).len(), 2);
}

/// A name can contain almost anything, and must stay in its own cell.
#[test]
fn special_names_stay_in_their_cell() {
    let mut files = vec![("Phone/été; plage, 2026.jpg", "1")];
    if cfg!(unix) {
        files.extend([
            ("Phone/a \"quoted\" name", "22"),
            ("Phone/two\nlines;", "333"),
        ]);
    }
    let with_photos = [&files[..], &[("Photos/other.jpg", "4444")]].concat();
    let results = results(&with_photos, &[]);
    let by_size = View {
        sort: Sort::Size,
        reversed: true,
        ..View::default()
    };
    let paths = columns(&lines(&results, &shown(Mode::Missing, by_size)), &[1]);
    let names: Vec<&str> = files.iter().map(|(name, _)| *name).collect();
    assert_eq!(paths, names);

    // LibreOffice cuts at both, whatever the separator is.
    let (_, session, results) = &results;
    let shown = shown(Mode::Missing, View::default());
    for separator in [',', ';'] {
        let table = Table::new(results, session, &shown, separator);
        assert!(table.text.contains("été; plage, 2026.jpg\""));
    }
}

#[test]
fn a_file_is_never_replaced_without_a_warning() {
    let disk = tempfile::tempdir().unwrap();
    let mut table = Table {
        rows: 0,
        text: String::new(),
        separator: ',',
        zone: TimeZone::system(),
    };
    table.line(&["new"]);
    let read = |name: &str| fs::read_to_string(disk.path().join(name)).unwrap();

    // The window that asks for a name has already asked for this one.
    fs::write(disk.path().join("list.csv"), "old, and longer").unwrap();
    let path = table.save(disk.path().join("list.csv")).unwrap();
    assert_eq!(path, disk.path().join("list.csv"));
    assert_eq!(read("list.csv"), "new\r\n");

    // It could not know about this one.
    fs::write(disk.path().join("other.csv"), "old").unwrap();
    assert!(table.save(disk.path().join("other")).is_err());
    assert_eq!(read("other.csv"), "old");
    let path = table.save(disk.path().join("list 2")).unwrap();
    assert_eq!(path, disk.path().join("list 2.csv"));
    assert_eq!(read("list 2.csv"), "new\r\n");
}

#[test]
fn the_separator_fits_the_computer() {
    assert!([',', ';', '\t', '|'].contains(&separator()));
}

#[cfg(not(windows))]
#[test]
fn a_comma_is_for_decimals_in_some_languages() {
    for locale in ["fr_FR.UTF-8", "fr", "de_DE@euro", "pt_BR.UTF-8"] {
        assert_eq!(separator_of(locale), ';', "{locale}");
    }
    for locale in ["en_US.UTF-8", "C.UTF-8", "POSIX", "ja_JP", ""] {
        assert_eq!(separator_of(locale), ',', "{locale}");
    }
}

/// The window shows it in the details, and the table has no other place for it.
#[test]
fn the_file_that_could_be_a_copy_is_in_the_note() {
    let (disk, session, _) = results(&[("Phone/a.jpg", "photo"), ("Photos/b.jpg", "other")], &[]);
    let suspect = Suspect {
        path: "b.jpg".into(),
        reason: "denied".into(),
        others: 0,
    };
    let folder = session.folders(Side::Cleanup)[0].real.clone();
    let file = FileResult {
        path: folder.join("a.jpg"),
        size: 5,
        modified: None,
        status: Status::CantTell(Doubt::CouldBe(suspect.into())),
        in_hidden: false,
    };
    let report = Report {
        cleanup: vec![folder],
        files: vec![file],
        ..Report::default()
    };
    let results = (disk, session.clone(), Results::new(session, report));
    let lines = lines(&results, &shown(Mode::Missing, View::default()));
    assert_eq!(
        columns(&lines, &[4, 6]),
        [" | it could be this one, which cannot be read: b.jpg, denied"]
    );
}
