//! What exists more than once, on both sides or on one of them.

use std::fs;
use std::path::{Path, PathBuf};

use sleektwin_core::{Error, News, Options, Progress, Report, Status, Twins, check, watch};
use tempfile::TempDir;

/// Large enough to need a full reading after the start and the end.
const LARGE: usize = 300_000;

struct Disk(TempDir);

impl Disk {
    fn new() -> Disk {
        let disk = Disk(tempfile::tempdir().unwrap());
        fs::create_dir_all(disk.path("cleanup")).unwrap();
        fs::create_dir_all(disk.path("reference")).unwrap();
        disk
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().canonicalize().unwrap().join(name)
    }

    fn write(&self, names: &[&str], content: &[u8]) {
        for name in names {
            let path = self.path(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
    }

    fn options(&self) -> Options {
        Options {
            cleanup: vec![self.path("cleanup")],
            reference: vec![self.path("reference")],
            ignore: Vec::new(),
            threads: 1,
            duplicates: true,
            skip_hidden: false,
            cache: None,
        }
    }

    fn check(&self) -> Report {
        check(&self.options(), &Progress::default()).unwrap()
    }

    /// The names of all the files of each set.
    fn twins(&self) -> Vec<Vec<String>> {
        let report = self.check();
        let mut sets: Vec<_> = report.twins.concat();
        assert!(sets.iter().all(|set| set.is_sure));
        sets.sort_by_key(|set| self.names(&report, set));
        sets.iter().map(|set| self.names(&report, set)).collect()
    }

    fn names(&self, report: &Report, set: &Twins) -> Vec<String> {
        let ours = set.cleanup.iter().map(|&i| &report.files[i].path);
        let all = ours.chain(set.reference.iter().map(|twin| &twin.path));
        all.map(|path| self.name(path)).collect()
    }

    fn name(&self, path: &Path) -> String {
        let path = path.strip_prefix(self.path("")).unwrap();
        path.to_str().unwrap().replace('\\', "/")
    }
}

fn large(end: u8) -> Vec<u8> {
    let mut content = vec![7; LARGE];
    content[LARGE - 1] = end;
    content
}

/// The same size, start and end as the others: only a full reading shows the difference.
fn look_alike(middle: u8) -> Vec<u8> {
    let mut content = vec![7; LARGE];
    content[LARGE / 2] = middle;
    content
}

#[test]
fn copies_are_found_on_both_sides_and_on_each_side() {
    let disk = Disk::new();
    disk.write(&["cleanup/a", "cleanup/b/a", "reference/a"], &large(1));
    disk.write(&["cleanup/c", "cleanup/d"], &large(2));
    disk.write(&["reference/e", "reference/f"], &large(3));
    // Other sizes, which do not exist on the other side.
    disk.write(&["cleanup/g", "cleanup/h"], &[1; LARGE + 1]);
    disk.write(&["reference/i", "reference/j"], &[1; LARGE + 2]);
    disk.write(&["cleanup/k", "cleanup/l"], b"small");
    disk.write(&["reference/m", "reference/n"], b"tiny");
    disk.write(&["cleanup/alone", "reference/alone too"], b"");
    disk.write(&["cleanup/only here"], b"one of a kind");
    assert_eq!(
        disk.twins(),
        [
            vec!["cleanup/a", "cleanup/b/a", "reference/a"],
            vec!["cleanup/c", "cleanup/d"],
            vec!["cleanup/g", "cleanup/h"],
            vec!["cleanup/k", "cleanup/l"],
            vec!["reference/e", "reference/f"],
            vec!["reference/i", "reference/j"],
            vec!["reference/m", "reference/n"],
        ]
    );
}

#[test]
fn files_that_only_look_identical_are_not_twins() {
    let disk = Disk::new();
    disk.write(&["cleanup/a", "cleanup/b", "reference/a"], &look_alike(1));
    disk.write(&["cleanup/c", "cleanup/d"], &look_alike(2));
    disk.write(&["cleanup/e"], &look_alike(3));
    disk.write(&["reference/f"], &look_alike(4));
    let mut one_side = look_alike(5);
    one_side.push(0);
    disk.write(&["cleanup/g"], &one_side);
    one_side[LARGE / 2] = 6;
    disk.write(&["cleanup/h"], &one_side);
    let twins = disk.twins();
    assert_eq!(
        twins,
        [
            vec!["cleanup/a", "cleanup/b", "reference/a"],
            vec!["cleanup/c", "cleanup/d"]
        ]
    );
}

/// The answers of Missing files do not wait for the copies that are only on one side.
#[test]
fn the_other_answers_come_first() {
    let disk = Disk::new();
    disk.write(&["cleanup/a", "reference/a"], &large(1));
    disk.write(&["cleanup/b", "cleanup/c"], &large(2));
    disk.write(&["reference/d", "reference/e"], &[1; LARGE + 1]);
    let progress = Progress::default();
    let mut news = Vec::new();
    let mut report: Option<Report> = None;
    watch(&disk.options(), &progress, |more| {
        news.push(match &more {
            News::First(_) => "first",
            News::Files(_) => "answer",
            News::Twins(..) if progress.is_answered() => "later twins",
            News::Twins(..) => "twins",
        });
        match (&mut report, more) {
            (None, News::First(first)) => {
                // These look identical, and are not read in full yet.
                assert!(first.twins.concat().iter().all(|set| !set.is_sure));
                assert_eq!(first.twins.len(), 2);
                report = Some(*first);
            }
            (report, more) => report.as_mut().unwrap().learn(more),
        }
    })
    .unwrap();
    assert_eq!(
        news,
        [
            "first",
            "answer",
            "twins",
            "later twins",
            "later twins",
            "later twins"
        ]
    );
    let report = report.unwrap();
    assert_eq!(report.twins.len(), 3);
    assert!(
        report
            .twins
            .iter()
            .all(|sets| sets.len() == 1 && sets[0].is_sure)
    );
}

#[test]
fn the_answers_are_the_same_with_and_without_twins() {
    let disk = Disk::new();
    disk.write(&["cleanup/a", "cleanup/b", "reference/a"], &look_alike(1));
    disk.write(&["cleanup/c", "cleanup/d"], &look_alike(2));
    disk.write(&["cleanup/s", "cleanup/t", "reference/u"], b"small");
    disk.write(&["cleanup/v", "cleanup/w"], b"other");
    let with = disk.check();
    let mut options = disk.options();
    options.duplicates = false;
    let without = check(&options, &Progress::default()).unwrap();
    let statuses = |report: &Report| -> Vec<Status> {
        report
            .files
            .iter()
            .map(|file| file.status.clone())
            .collect()
    };
    assert_eq!(statuses(&with), statuses(&without));
    assert!(without.twins.is_empty());
}

#[test]
fn it_works_with_one_side_only() {
    let disk = Disk::new();
    disk.write(&["cleanup/a", "cleanup/b"], &large(1));
    disk.write(&["reference/a", "reference/b"], &large(1));
    let mut options = disk.options();
    options.reference.clear();
    let report = check(&options, &Progress::default()).unwrap();
    assert_eq!(report.twins.concat()[0].cleanup, [0, 1]);
    let mut options = disk.options();
    options.cleanup.clear();
    let report = check(&options, &Progress::default()).unwrap();
    assert!(report.files.is_empty());
    assert_eq!(report.twins.concat()[0].reference.len(), 2);
}

/// Hard links: deleting one keeps the other.
#[cfg(unix)]
#[test]
fn two_names_for_one_content_are_twins() {
    let disk = Disk::new();
    disk.write(&["cleanup/a", "cleanup/c", "cleanup/d"], &large(1));
    fs::hard_link(disk.path("cleanup/a"), disk.path("cleanup/link")).unwrap();
    assert_eq!(
        disk.twins(),
        [["cleanup/a", "cleanup/c", "cleanup/d", "cleanup/link"]]
    );
}

/// The same folder with another path: deleting one deletes the other.
#[cfg(windows)]
#[test]
fn the_same_file_through_the_network_is_not_a_twin() {
    let disk = Disk::new();
    disk.write(&["cleanup/a", "elsewhere/a"], b"small");
    disk.write(&["cleanup/b"], &large(1));
    let cleanup = disk.path("cleanup").display().to_string();
    let cleanup = cleanup.trim_start_matches(r"\\?\");
    let shared = format!(r"\\localhost\{}${}", &cleanup[..1], &cleanup[2..]);
    let mut options = disk.options();
    options.reference = vec![shared.into(), disk.path("elsewhere")];
    let twins = |options: &Options| {
        let report = check(options, &Progress::default()).unwrap();
        report.twins.concat()
    };
    let found = twins(&options);
    assert_eq!(found.len(), 1);
    let copies = found[0].cleanup.len() + found[0].reference.len();
    assert_eq!(copies, 2, "{found:?}");
    // The same between two folders of Cleanup.
    options.cleanup.append(&mut options.reference);
    let found = twins(&options);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].cleanup.len(), 2, "{found:?}");
}

#[test]
fn a_copy_that_changes_during_the_check_is_not_a_twin() {
    let disk = Disk::new();
    disk.write(&["cleanup/a", "cleanup/b"], &large(1));
    disk.write(&["reference/c", "reference/d"], &large(2));
    let mut report: Option<Report> = None;
    watch(
        &disk.options(),
        &Progress::default(),
        |news| match &mut report {
            None => {
                let News::First(first) = news else { panic!() };
                report = Some(*first);
                fs::write(disk.path("cleanup/b"), large(9)).unwrap();
                fs::remove_file(disk.path("reference/d")).unwrap();
            }
            Some(report) => report.learn(news),
        },
    )
    .unwrap();
    let report = report.unwrap();
    assert!(report.twins.concat().is_empty(), "{:?}", report.twins);
    // Nothing is wrong with Reference for the files of Cleanup.
    assert!(report.reference_problems.is_empty());
}

#[test]
fn a_cancelled_check_keeps_what_is_known() {
    let disk = Disk::new();
    disk.write(&["cleanup/a", "reference/a"], &large(1));
    disk.write(&["cleanup/b", "cleanup/c"], &large(2));
    let progress = Progress::default();
    let mut report: Option<Report> = None;
    let end = watch(&disk.options(), &progress, |news| match &mut report {
        None => {
            let News::First(first) = news else { panic!() };
            report = Some(*first);
        }
        Some(report) => {
            report.learn(news);
            if progress.is_answered() {
                progress.cancel();
            }
        }
    });
    assert!(matches!(end, Err(Error::Cancelled)));
    let sure: Vec<bool> = report
        .unwrap()
        .twins
        .concat()
        .iter()
        .map(|s| s.is_sure)
        .collect();
    assert_eq!(sure, [true, false]);
}

/// Without the files that are only in hidden folders, such as `.git`.
#[test]
fn hidden_folders_can_be_left_out() {
    let disk = Disk::new();
    disk.write(&["cleanup/old/.git/a", "cleanup/new/.git/a"], &large(1));
    disk.write(&["reference/.x/b", "reference/.y/z/b"], &large(2));
    // One copy in an ordinary folder is enough: this one is listed, with all its copies.
    disk.write(&["cleanup/c", "reference/.archive/c"], &large(3));
    disk.write(&["cleanup/d", "cleanup/.old/d"], &[4; LARGE + 1]);
    // On both sides, but only in hidden folders.
    disk.write(&["cleanup/.e/e", "reference/.e/e"], &[5; LARGE + 2]);
    disk.write(&["cleanup/.old/f", "cleanup/.git/f"], b"small");
    // The file itself can be hidden, that is not the same.
    disk.write(&["cleanup/.g", "cleanup/g/.g"], b"tiny");
    let everything = disk.check();
    assert_eq!(everything.twins.concat().len(), 7);
    assert_eq!(
        (everything.hidden_files, everything.skips_hidden),
        (10, false)
    );

    let mut options = disk.options();
    options.skip_hidden = true;
    let report = check(&options, &Progress::default()).unwrap();
    let mut sets: Vec<_> = report.twins.concat();
    sets.sort_by_key(|set| disk.names(&report, set));
    let names: Vec<_> = sets.iter().map(|set| disk.names(&report, set)).collect();
    assert_eq!(
        names,
        [
            vec!["cleanup/.g", "cleanup/g/.g"],
            vec!["cleanup/.old/d", "cleanup/d"],
            vec!["cleanup/c", "reference/.archive/c"],
        ]
    );
    assert!(sets[2].reference[0].in_hidden && !report.files[sets[2].cleanup[0]].in_hidden);
    assert_eq!((report.hidden_files, report.skips_hidden), (10, true));
    // The other question does not change, and there is less to read.
    let statuses = |report: &Report| -> Vec<Status> {
        let files = report.files.iter();
        files.map(|file| file.status.clone()).collect()
    };
    assert_eq!(statuses(&report), statuses(&everything));
    assert!(report.bytes_read + 4 * LARGE as u64 <= everything.bytes_read);
}

#[test]
fn a_hidden_folder_can_be_chosen() {
    let disk = Disk::new();
    disk.write(&["cleanup/.photos/a", "cleanup/.photos/b/a"], &large(1));
    let mut options = disk.options();
    options.cleanup = vec![disk.path("cleanup/.photos")];
    options.skip_hidden = true;
    let report = check(&options, &Progress::default()).unwrap();
    assert_eq!((report.twins.concat().len(), report.hidden_files), (1, 0));
}
