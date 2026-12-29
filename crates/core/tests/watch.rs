//! The answers that come during a check. None of them may change later, except the unread ones.

use std::fs;
use std::path::{Path, PathBuf};

use sleektwin_core::{Answer, Doubt, Error, News, Options, Progress, Report, Status, check, watch};
use tempfile::TempDir;

/// Large enough to need a full reading after the start and the end.
const LARGE: usize = 300_000;

struct Disk(TempDir);

impl Disk {
    fn new() -> Disk {
        Disk(tempfile::tempdir().unwrap())
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().canonicalize().unwrap().join(name)
    }

    fn write(&self, name: &str, content: impl AsRef<[u8]>) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn options(&self) -> Options {
        Options {
            cleanup: vec![self.path("cleanup")],
            reference: vec![self.path("reference")],
            ignore: Vec::new(),
            threads: 1,
            duplicates: false,
            skip_hidden: false,
            cache: None,
        }
    }

    /// The first answers, then each of the others. `first` runs in between.
    fn watch(&self, mut first: impl FnMut(&Progress)) -> Watched {
        let progress = Progress::default();
        let (mut report, mut after) = (None, Vec::new());
        let end = watch(&self.options(), &progress, |news| match news {
            News::First(news) => {
                report = Some(news);
                first(&progress);
            }
            News::Files(files) => after.extend(files),
            News::Twins(..) => panic!("nobody asked for them"),
        });
        let report = report.unwrap();
        let named = |place: usize| name(&report.files[place].path);
        Watched {
            after: after.into_iter().map(|(i, s)| (named(i), s)).collect(),
            error: end.err(),
            report: *report,
        }
    }
}

struct Watched {
    report: Report,
    after: Vec<(String, Status)>,
    error: Option<Error>,
}

impl Watched {
    fn first(&self, file: &str) -> &Status {
        let mut files = self.report.files.iter();
        &files.find(|f| name(&f.path) == file).unwrap().status
    }
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_str().unwrap().into()
}

/// The same start and the same end, whatever the middle.
fn video(middle: u8) -> Vec<u8> {
    let mut video = vec![7; LARGE];
    video[LARGE / 2] = middle;
    video
}

#[test]
fn what_is_known_comes_first() {
    let disk = Disk::new();
    disk.write("cleanup/small.jpg", "photo");
    disk.write("cleanup/empty.txt", "");
    disk.write("cleanup/alone.jpg", "nowhere else");
    disk.write("cleanup/start.mp4", vec![8; LARGE]);
    disk.write("cleanup/same.mp4", video(1));
    disk.write("cleanup/middle.mp4", video(2));
    disk.write("reference/copy of small.jpg", "photo");
    disk.write("reference/copy of same.mp4", video(1));

    let watched = disk.watch(|_| ());
    assert!(matches!(watched.first("small.jpg"), Status::Safe(_)));
    assert_eq!(watched.first("empty.txt"), &Status::Empty);
    assert_eq!(watched.first("alone.jpg"), &Status::Missing);
    assert_eq!(watched.first("start.mp4"), &Status::Missing);
    // They look like the copy, and only one of them is.
    assert_eq!(watched.first("same.mp4"), &Status::Unread);
    assert_eq!(watched.first("middle.mp4"), &Status::Unread);
    let totals = watched.report.totals();
    assert_eq!((totals.files, totals.found(), totals.missing), (6, 2, 2));
    assert_eq!((totals.unread, totals.unread_bytes), (2, 2 * LARGE as u64));

    let [(a, middle), (b, same)] = &watched.after[..] else {
        panic!("{:?}", watched.after);
    };
    assert_eq!((&a[..], &b[..]), ("middle.mp4", "same.mp4"));
    assert_eq!(middle, &Status::Missing);
    assert!(
        matches!(same, Status::Safe(copies) if copies.closest() == disk.path("reference/copy of same.mp4"))
    );

    // The same answers in the end, for those who do not watch.
    let report = check(&disk.options(), &Progress::default()).unwrap();
    let totals = report.totals();
    assert_eq!((totals.found(), totals.missing, totals.unread), (3, 3, 0));
}

#[test]
fn an_unread_file_is_never_an_answer() {
    let disk = Disk::new();
    disk.write("cleanup/a.mp4", video(1));
    disk.write("reference/a.mp4", video(1));
    let report = disk.watch(|_| ()).report;
    assert_eq!(report.totals().answer(), Answer::Unread);
    assert!(report.safe_folders().is_empty());
}

#[test]
fn folders_are_read_one_after_the_other() {
    let disk = Disk::new();
    let files = ["a/3.mp4", "a/b/2.mp4", "c/1.mp4", "d/4.mp4"];
    for (i, file) in files.iter().enumerate() {
        // The largest ones are at the end.
        let content = vec![i as u8; LARGE * (i + 1)];
        disk.write(&format!("cleanup/{file}"), &content);
        disk.write(&format!("reference/{i}.mp4"), &content);
    }
    let after = disk.watch(|_| ()).after;
    let names: Vec<&str> = after.iter().map(|(name, _)| &name[..]).collect();
    assert_eq!(names, ["3.mp4", "2.mp4", "1.mp4", "4.mp4"]);
}

#[test]
fn a_stopped_check_leaves_right_answers() {
    let disk = Disk::new();
    disk.write("cleanup/a.mp4", video(1));
    disk.write("cleanup/b.jpg", "nowhere else");
    disk.write("reference/a.mp4", video(1));
    let watched = disk.watch(Progress::cancel);
    assert!(matches!(watched.error, Some(Error::Cancelled)));
    assert_eq!(watched.first("a.mp4"), &Status::Unread);
    assert_eq!(watched.first("b.jpg"), &Status::Missing);
    assert!(watched.after.is_empty());
}

/// Between the first answers and the full reading.
#[test]
fn a_copy_that_changes_or_goes_away_is_not_a_copy() {
    let disk = Disk::new();
    disk.write("cleanup/changed.mp4", video(1));
    disk.write("cleanup/gone.mp4", vec![9; LARGE]);
    disk.write("cleanup/other.mp4", vec![8; LARGE]);
    disk.write("reference/changed.mp4", video(1));
    disk.write("reference/gone.mp4", vec![9; LARGE]);
    let watched = disk.watch(|_| {
        disk.write("reference/changed.mp4", video(2));
        fs::remove_file(disk.path("reference/gone.mp4")).unwrap();
    });
    // It never looked like the one that is gone.
    assert_eq!(watched.first("other.mp4"), &Status::Missing);
    let [(_, changed), (_, gone)] = &watched.after[..] else {
        panic!("{:?}", watched.after);
    };
    assert_eq!(changed, &Status::Missing);
    assert!(
        matches!(gone, Status::CantTell(Doubt::CouldBe(file)) if file.path.ends_with("gone.mp4")),
        "{gone:?}"
    );
}
