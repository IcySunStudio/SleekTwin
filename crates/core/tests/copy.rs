//! Copying the missing files. The user deletes the originals afterwards, so a wrong copy is a lost file.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, SystemTime};

use sleektwin_core::{
    CopyProgress, Listed, News, NotCounted, Options, Progress, Report, Rule, Status, ToCopy, Twins,
    check, copy, free_space, watch,
};
use tempfile::TempDir;

#[cfg(windows)]
mod drives;

struct Disk(TempDir);

impl Disk {
    fn new(files: &[(&str, &str)]) -> Disk {
        let disk = Disk(tempfile::tempdir().unwrap());
        fs::create_dir_all(disk.0.path().join("Phone")).unwrap();
        fs::create_dir_all(disk.0.path().join("Photos")).unwrap();
        for (name, content) in files {
            disk.write(name, content);
        }
        disk
    }

    fn path(&self, name: &str) -> PathBuf {
        let root = self.0.path().canonicalize().unwrap();
        root.join(name.split('/').collect::<PathBuf>())
    }

    fn write(&self, name: &str, content: impl AsRef<[u8]>) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    fn options(&self, rules: &[&str]) -> Options {
        Options {
            cleanup: vec![self.path("Phone")],
            reference: vec![self.path("Photos")],
            ignore: rules.iter().map(|rule| Rule::new(rule).unwrap()).collect(),
            threads: 2,
            duplicates: true,
            skip_hidden: false,
            cache: None,
        }
    }

    fn check(&self, rules: &[&str]) -> Report {
        check(&self.options(rules), &Progress::default()).unwrap()
    }

    /// Everything in a folder, at any level.
    fn list(&self, folder: &str) -> Vec<String> {
        let mut names = Vec::new();
        let mut left = vec![self.path(folder)];
        while let Some(folder) = left.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                match path.is_dir() {
                    true => left.push(path),
                    false => names.push(self.name(&path)),
                }
            }
        }
        names.sort();
        names
    }

    fn name(&self, path: &Path) -> String {
        let inside = path.strip_prefix(self.path("")).unwrap();
        inside.display().to_string().replace('\\', "/")
    }

    /// Copies the missing files to `Photos/To sort`, at the same place as in Phone.
    fn copy_missing(&self, report: &Report) -> Vec<(String, Result<String, String>)> {
        let files = self.missing(report);
        let files: Vec<ToCopy> = files.into_iter().map(|(_, file)| file).collect();
        self.copy(&files)
    }

    fn missing(&self, report: &Report) -> Vec<(usize, ToCopy)> {
        let files = report.files.iter().enumerate();
        let missing = files.filter(|(_, file)| file.status == Status::Missing);
        let to_copy = missing.map(|(i, file)| {
            let inside = file.path.strip_prefix(self.path("Phone")).unwrap();
            let file = ToCopy {
                from: file.path.clone(),
                size: file.size,
                modified: file.modified,
                to: report.reference[0].join("To sort").join(inside),
            };
            (i, file)
        });
        to_copy.collect()
    }

    fn copy(&self, files: &[ToCopy]) -> Vec<(String, Result<String, String>)> {
        let mut told = Vec::new();
        let progress = CopyProgress::default();
        copy(files, &progress, |i, result| {
            let from = self.name(&files[i].from);
            told.push((from, result.map(|path| self.name(&path))));
        });
        let bytes: u64 = files.iter().map(|file| 2 * file.size).sum();
        assert_eq!(progress.bytes_done.load(Relaxed), bytes);
        assert_eq!(progress.files_done.load(Relaxed), files.len() as u64);
        told
    }
}

fn is_ok(told: &[(String, Result<String, String>)]) -> bool {
    told.iter().all(|(_, result)| result.is_ok())
}

#[test]
fn everything_is_in_reference_after_a_copy() {
    // Larger than what is read at once.
    let large = "large ".repeat(400_000);
    let disk = Disk::new(&[
        ("Phone/Camera/a.jpg", "only here"),
        ("Phone/Camera/b.jpg", "sorted"),
        ("Phone/video.mp4", &large),
        ("Photos/2026/other.jpg", "sorted"),
    ]);
    let old = SystemTime::now() - Duration::from_secs(400 * 24 * 3600);
    let photo = fs::File::options()
        .write(true)
        .open(disk.path("Phone/Camera/a.jpg"));
    photo.unwrap().set_modified(old).unwrap();

    let report = disk.check(&[]);
    assert_eq!(report.totals().missing, 2);
    let told = disk.copy_missing(&report);
    assert_eq!(
        told,
        [
            (
                "Phone/Camera/a.jpg".into(),
                Ok("Photos/To sort/Camera/a.jpg".into())
            ),
            (
                "Phone/video.mp4".into(),
                Ok("Photos/To sort/video.mp4".into())
            ),
        ]
    );
    assert_eq!(disk.read("Photos/To sort/Camera/a.jpg"), "only here");
    assert_eq!(disk.read("Photos/To sort/video.mp4"), large);
    // Nothing else is left there, and the originals have not moved.
    assert_eq!(
        disk.list("Photos"),
        [
            "Photos/2026/other.jpg",
            "Photos/To sort/Camera/a.jpg",
            "Photos/To sort/video.mp4"
        ]
    );
    assert_eq!(disk.list("Phone").len(), 3);
    // Photos are sorted by date.
    let date = |name: &str| fs::metadata(disk.path(name)).unwrap().modified().unwrap();
    assert_eq!(
        date("Photos/To sort/Camera/a.jpg"),
        date("Phone/Camera/a.jpg")
    );
    let again = disk.check(&[]);
    assert_eq!((again.totals().missing, again.totals().found()), (0, 3));
}

#[test]
fn nothing_is_replaced() {
    let disk = Disk::new(&[
        ("Phone/a.jpg", "new"),
        ("Phone/folder.jpg", "a file"),
        ("Photos/To sort/a.jpg", "another photo"),
        ("Photos/To sort/a (2).jpg", "a third one"),
        (
            "Photos/To sort/folder.jpg/inside.jpg",
            "a folder has this name",
        ),
    ]);
    let told = disk.copy_missing(&disk.check(&[]));
    assert_eq!(told[0].1, Ok("Photos/To sort/a (3).jpg".into()));
    assert_eq!(told[1].1, Ok("Photos/To sort/folder (2).jpg".into()));
    assert_eq!(disk.read("Photos/To sort/a.jpg"), "another photo");
    assert_eq!(disk.read("Photos/To sort/a (2).jpg"), "a third one");
    assert_eq!(disk.read("Photos/To sort/a (3).jpg"), "new");
    assert_eq!(disk.list("Photos").len(), 5);
}

#[test]
fn a_file_in_the_way_of_a_folder_is_a_problem() {
    let disk = Disk::new(&[
        ("Phone/Camera/a.jpg", "a"),
        ("Phone/b.jpg", "b"),
        ("Photos/To sort/Camera", "a file, not a folder"),
    ]);
    let told = disk.copy_missing(&disk.check(&[]));
    assert!(told[0].1.is_err() && told[1].1.is_ok());
    assert_eq!(disk.read("Photos/To sort/Camera"), "a file, not a folder");
}

#[test]
fn a_file_that_has_changed_since_the_check_is_not_copied() {
    let disk = Disk::new(&[
        ("Phone/gone.jpg", "gone"),
        ("Phone/longer.jpg", "short"),
        ("Phone/newer.jpg", "newer"),
        ("Phone/same.jpg", "same"),
    ]);
    let report = disk.check(&[]);
    fs::remove_file(disk.path("Phone/gone.jpg")).unwrap();
    disk.write("Phone/longer.jpg", "not short any more");
    let newer = fs::File::options()
        .write(true)
        .open(disk.path("Phone/newer.jpg"));
    let later = SystemTime::now() + Duration::from_secs(60);
    newer.unwrap().set_modified(later).unwrap();

    let told = disk.copy_missing(&report);
    let changed = Err("it has changed since the scan".to_string());
    assert!(told[0].1.is_err());
    assert_eq!((&told[1].1, &told[2].1), (&changed, &changed));
    assert!(told[3].1.is_ok());
    assert_eq!(disk.list("Photos"), ["Photos/To sort/same.jpg"]);
}

#[test]
fn a_stopped_copy_leaves_no_part_of_a_file() {
    let large = "large ".repeat(1_000_000);
    let disk = Disk::new(&[
        ("Phone/a.jpg", "small"),
        ("Phone/b.mp4", &large),
        ("Phone/c.jpg", "after"),
    ]);
    let files = disk.missing(&disk.check(&[]));
    let files: Vec<ToCopy> = files.into_iter().map(|(_, file)| file).collect();
    // While it writes, then while it reads again.
    for share in [0.3, 1.5] {
        let progress = CopyProgress::default();
        let mut told = Vec::new();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let from = files[0].size as f64 * 2. + files[1].size as f64 * share;
                while (progress.bytes_done.load(Relaxed) as f64) < from {
                    std::hint::spin_loop();
                }
                progress.cancel();
            });
            copy(&files, &progress, |i, result| {
                told.push((i, result.is_ok()));
            });
        });
        // It can be too late to stop the large one, but never the last one: there is time in between.
        assert_eq!(told[0], (0, true));
        for name in disk.list("Photos") {
            let is_whole = match name.ends_with(".mp4") {
                true => disk.read(&name) == large,
                false => ["small", "after"].contains(&disk.read(&name).as_str()),
            };
            assert!(is_whole, "{name}");
        }
        fs::remove_dir_all(disk.path("Photos/To sort")).unwrap();
    }

    let progress = CopyProgress::default();
    progress.cancel();
    copy(&files, &progress, |_, _| panic!("nothing is copied"));
    assert!(disk.list("Photos").is_empty());
}

/// The user can copy anywhere. What is said of the copy has to be what the next check finds.
#[test]
fn a_copy_counts_when_the_next_check_finds_it() {
    let backup = "Photos/Backup";
    for (to, expected) in [
        ("Photos", None),
        ("Photos/Family/New", None),
        ("Elsewhere", Some(NotCounted::Outside)),
        ("Photos 2", Some(NotCounted::Outside)),
        ("Phone", Some(NotCounted::InCleanup)),
        ("Phone/New", Some(NotCounted::InCleanup)),
        ("Photos/Backup/New", Some(NotCounted::InCleanup)),
        ("Photos/#recycle/New", Some(NotCounted::InRecycleBin)),
        (
            "Photos/.trashed-1799020800-New",
            Some(NotCounted::InRecycleBin),
        ),
        ("Elsewhere/$RECYCLE.BIN", Some(NotCounted::InRecycleBin)),
        ("Photos/Private/New", Some(NotCounted::Ignored)),
        ("Photos/New.tmp", Some(NotCounted::Ignored)),
    ] {
        let disk = Disk::new(&[("Phone/a.jpg", "a"), ("Photos/Backup/b.jpg", "b")]);
        let options = Options {
            cleanup: vec![disk.path("Phone"), disk.path(backup)],
            ..disk.options(&["*.tmp", "Private"])
        };
        let answer = |report: Report| {
            let mut files = report.files.into_iter();
            files.find(|f| f.path == disk.path("Phone/a.jpg")).unwrap()
        };
        let file = answer(check(&options, &Progress::default()).unwrap());
        assert_eq!(file.status, Status::Missing);
        let told = disk.copy(&[ToCopy {
            from: file.path,
            size: file.size,
            modified: file.modified,
            to: disk.path(to).join("a.jpg"),
        }]);
        let copy = disk.path(told[0].1.as_ref().unwrap());
        let listed = Listed::new(&options.cleanup, &options.reference, &options.ignore);
        assert_eq!(listed.why_not(&copy, true), expected, "{to}");
        assert_eq!(listed.why_not(&disk.path(to), false), expected, "{to}");
        let again = answer(check(&options, &Progress::default()).unwrap());
        let is_found = matches!(again.status, Status::Safe(_));
        assert_eq!(is_found, expected.is_none(), "{to}: {:?}", again.status);
    }
}

/// What the check would answer, without doing it again.
fn learned(mut report: Report, files: &[(usize, ToCopy)]) -> Report {
    let to_copy: Vec<ToCopy> = files.iter().map(|(_, file)| file.clone()).collect();
    let mut copies = Vec::new();
    let progress = CopyProgress::default();
    copy(&to_copy, &progress, |i, result| {
        let copy = result.unwrap();
        let modified = copy.metadata().unwrap().modified().ok();
        copies.push((files[i].0, copy, modified));
    });
    let news = report.copied(&copies);
    report.count_copies(&copies);
    for news in news {
        assert!(!matches!(news, News::First(_)));
        report.learn(news);
    }
    report
}

/// In an order that does not depend on when they were found.
fn sets(report: &Report) -> Vec<&Twins> {
    let mut sets: Vec<&Twins> = report.twins.iter().flatten().collect();
    sets.sort_by_key(|set| (&set.cleanup, set.reference.first().map(|twin| &twin.path)));
    sets
}

#[test]
fn the_answers_after_a_copy_are_those_of_a_new_check() {
    let files = [
        ("Phone/a.jpg", "alone"),
        ("Phone/b.jpg", "twice in Phone"),
        ("Phone/Old/b.jpg", "twice in Phone"),
        ("Phone/c.jpg", "sorted"),
        ("Phone/d.jpg", "alone too"),
        ("Photos/c.jpg", "sorted"),
        ("Photos/Best of/c.jpg", "sorted"),
        ("Photos/other.jpg", "only in Photos"),
    ];
    let everything: &[&str] = &["a.jpg", "b.jpg", "Old/b.jpg", "d.jpg"];
    for names in [everything, &["a.jpg"], &["b.jpg"], &["Old/b.jpg", "d.jpg"]] {
        let disk = Disk::new(&files);
        let report = disk.check(&[]);
        let mut missing = disk.missing(&report);
        missing.retain(|(_, file)| {
            let name = disk.name(&file.from);
            names.contains(&name.strip_prefix("Phone/").unwrap())
        });
        assert_eq!(missing.len(), names.len());
        let learned = learned(report, &missing);
        let again = disk.check(&[]);
        assert_eq!(learned.totals(), again.totals(), "{names:?}");
        assert_eq!(sets(&learned), sets(&again), "{names:?}");
        assert_eq!(learned.reference_totals, again.reference_totals);
        assert_eq!(learned.reference_folders, again.reference_folders);
        for (ours, theirs) in learned.files.iter().zip(&again.files) {
            let places = |status: &Status| match status {
                Status::Safe(copies) => {
                    let mut places = vec![copies.closest().to_path_buf()];
                    places.extend(copies.others().map(Path::to_path_buf));
                    places.sort();
                    Some(places)
                }
                _ => None,
            };
            assert_eq!(places(&ours.status), places(&theirs.status), "{names:?}");
        }
    }
}

#[test]
fn a_folder_can_join_reference_with_the_copies() {
    for (folder, count) in [("Elsewhere", 3), ("Phone/z", 3), ("Above", 2)] {
        let disk = Disk::new(&[
            ("Phone/a.jpg", "a"),
            ("Phone/b.jpg", "b"),
            ("Above/Photos/b.jpg", "b"),
        ]);
        let mut options = Options {
            reference: vec![disk.path("Photos"), disk.path("Above/Photos")],
            ..disk.options(&[])
        };
        let mut report = check(&options, &Progress::default()).unwrap();
        let mut missing = disk.missing(&report);
        assert_eq!(missing.len(), 1);
        missing[0].1.to = disk.path(folder).join("a.jpg");
        report.add_reference(&disk.path(folder));
        let learned = learned(report, &missing);

        options.reference.push(disk.path(folder));
        // In Cleanup, it has to be ignored. The app does it.
        options.ignore = vec![Rule::path(&disk.path("Phone/z"))];
        let again = check(&options, &Progress::default()).unwrap();
        assert_eq!(learned.reference.len(), count, "{folder}");
        assert_eq!(learned.totals().missing, 0);
        assert_eq!(again.totals().missing, 0);
        assert_eq!(sets(&learned), sets(&again), "{folder}");
        for (path, totals) in learned.reference.iter().zip(&learned.reference_totals) {
            let place = again.reference.iter().position(|r| r == path).unwrap();
            assert_eq!(*totals, again.reference_totals[place], "{folder}");
        }
        assert_eq!(learned.reference_folders, again.reference_folders);
        // Deleting the whole Cleanup folder by hand would delete the copies.
        let inside = usize::from(folder == "Phone/z");
        assert_eq!(learned.reference_in_cleanup().count(), inside);
    }
}

/// When the scan is paused, files can look the same without having been read in full.
#[test]
fn a_file_that_only_looks_like_a_copied_one_stays_missing() {
    let mut content = vec![0; 400_000];
    let disk = Disk::new(&[]);
    disk.write("Phone/a.mp4", &content);
    content[200_000] = 1;
    disk.write("Phone/b.mp4", &content);
    let mut known: Option<Report> = None;
    let progress = Progress::default();
    let _stopped = watch(&disk.options(&[]), &progress, |news| {
        match (news, &mut known) {
            (News::First(report), known) => *known = Some(*report),
            (news, Some(report)) => report.learn(news),
            _ => unreachable!(),
        }
        if known.iter().any(|report| !report.twins.is_empty()) {
            progress.cancel();
        }
    });
    let report = known.unwrap();
    assert_eq!(report.twins.len(), 1);
    let copied = &disk.missing(&report)[..1];
    let report = learned(report, copied);
    assert!(matches!(report.files[0].status, Status::Safe(_)));
    assert_eq!(report.files[1].status, Status::Missing);
    assert!(!report.twins[0][0].is_sure);
}

#[test]
fn the_free_space_is_known_before_the_folder_exists() {
    let disk = Disk::new(&[]);
    let free = free_space(&disk.path("Photos/To sort/Phone")).unwrap();
    assert!(free > 0);
}

#[cfg(unix)]
mod on_linux {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    #[test]
    fn a_link_leads_the_copy_elsewhere_and_this_is_said() {
        let disk = Disk::new(&[("Phone/a.jpg", "a"), ("Phone/link.jpg", "b")]);
        fs::create_dir(disk.path("Elsewhere")).unwrap();
        let report = disk.check(&[]);
        symlink(disk.path("Elsewhere"), disk.path("Photos/To sort")).unwrap();
        let told = disk.copy_missing(&report);
        assert_eq!(told[0].1, Ok("Elsewhere/a.jpg".into()));
        let listed = Listed::new(&report.cleanup, &report.reference, &[]);
        let why = listed.why_not(&disk.path("Elsewhere/a.jpg"), true);
        assert_eq!(why, Some(NotCounted::Outside));
        assert_eq!(disk.check(&[]).totals().missing, 2);

        // A file replaced by a link since the check is not followed.
        fs::remove_file(disk.path("Photos/To sort")).unwrap();
        fs::rename(disk.path("Phone/link.jpg"), disk.path("Elsewhere/b.jpg")).unwrap();
        symlink(disk.path("Elsewhere/b.jpg"), disk.path("Phone/link.jpg")).unwrap();
        let told = disk.copy_missing(&report);
        assert!(told[0].1.is_ok() && told[1].1.is_err());
    }

    /// `/dev/full` always says that there is no room left, but it is not a folder: a small drive is.
    #[test]
    #[ignore = "needs the rights to mount a drive"]
    fn a_full_drive_stops_the_copy() {
        let large = "large ".repeat(300_000);
        let disk = Disk::new(&[
            ("Phone/a.jpg", "small"),
            ("Phone/b.mp4", &large),
            ("Phone/c.jpg", "after"),
        ]);
        let report = disk.check(&[]);
        let mount = std::process::Command::new("mount")
            .args(["-t", "tmpfs", "-o", "size=1m", "tmpfs"])
            .arg(disk.path("Photos"))
            .status();
        assert!(mount.unwrap().success());
        assert!(free_space(&disk.path("Photos")).unwrap() <= 1024 * 1024);
        let told = disk.copy_missing(&report);
        let left = disk.list("Photos");
        let status = std::process::Command::new("umount")
            .arg(disk.path("Photos"))
            .status();
        assert!(status.unwrap().success());
        assert!(told[0].1.is_ok());
        assert_eq!(told[1].1, told[2].1);
        assert!(told[1].1.as_ref().unwrap_err().contains("No space left"));
        assert_eq!(left, ["Photos/To sort/a.jpg"]);
    }

    #[test]
    fn a_folder_without_the_right_to_write() {
        let disk = Disk::new(&[("Phone/a.jpg", "a")]);
        let report = disk.check(&[]);
        let photos = disk.path("Photos");
        fs::set_permissions(&photos, fs::Permissions::from_mode(0o555)).unwrap();
        // The administrator can write everywhere.
        let is_refused = fs::write(photos.join("try"), "").is_err();
        let told = disk.copy_missing(&report);
        fs::set_permissions(&photos, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(is_ok(&told), !is_refused);
    }
}

#[cfg(windows)]
mod on_windows {
    use sleektwin_core::display_path;

    use super::*;
    use crate::drives::{Card, through_the_network};

    /// Copies everything that is missing, and gives the answer of each file, then of a new check.
    fn copy_all(disk: &Disk, photos: &Path) -> (Vec<Result<PathBuf, String>>, Report) {
        let options = Options {
            reference: vec![photos.to_path_buf()],
            ..disk.options(&[])
        };
        let report = check(&options, &Progress::default()).unwrap();
        let files = disk.missing(&report).into_iter();
        let files: Vec<ToCopy> = files.map(|(_, file)| file).collect();
        assert_eq!(files.len(), report.files.len());
        let mut told = Vec::new();
        copy(&files, &CopyProgress::default(), |_, result| {
            told.push(result);
        });
        (told, check(&options, &Progress::default()).unwrap())
    }

    /// Around the size of the blocks of a drive, because the copy is read without the memory of Windows.
    fn photos_of_all_sizes() -> Disk {
        let disk = Disk::new(&[]);
        for size in [1, 4095, 4096, 4097, 3_000_001] {
            disk.write(&format!("Phone/Camera/{size}.jpg"), vec![7; size]);
        }
        disk
    }

    #[test]
    fn a_copy_through_the_network() {
        let disk = photos_of_all_sizes();
        let photos = through_the_network(Path::new(&display_path(&disk.path("Photos"))));
        let (told, again) = copy_all(&disk, &photos);
        assert!(told.iter().all(Result::is_ok), "{told:?}");
        assert_eq!(again.totals().missing, 0);
        assert_eq!(disk.list("Photos").len(), 5);
    }

    #[test]
    #[ignore = "needs an administrator, and the drive letters U and V"]
    fn a_copy_to_a_memory_card() {
        for (format, letter) in [("fat32", 'U'), ("exfat", 'V')] {
            let disk = photos_of_all_sizes();
            let _card = Card::new(display_path(&disk.path("card.vhd")).into(), format, letter);
            let photos = PathBuf::from(format!(r"{letter}:\photos"));
            fs::create_dir(&photos).unwrap();
            let (told, again) = copy_all(&disk, &photos);
            assert!(told.iter().all(Result::is_ok), "{format}: {told:?}");
            assert_eq!(again.totals().missing, 0, "{format}");

            // Then more than there is room for.
            let free = free_space(&photos).unwrap();
            assert!(free < 64 * 1024 * 1024, "{format}: {free}");
            disk.write("Phone/Large/a.jpg", "small");
            disk.write("Phone/Large/b.mp4", vec![1; free as usize + 1]);
            disk.write("Phone/Large/c.jpg", "after");
            let phone = disk.path("Phone/Large");
            let options = Options {
                cleanup: vec![phone.clone()],
                reference: vec![photos.clone()],
                ..disk.options(&[])
            };
            let report = check(&options, &Progress::default()).unwrap();
            let to = |name: &str| photos.canonicalize().unwrap().join("Large").join(name);
            let files: Vec<ToCopy> = report
                .files
                .iter()
                .map(|file| ToCopy {
                    from: file.path.clone(),
                    size: file.size,
                    modified: file.modified,
                    to: to(file.path.file_name().unwrap().to_str().unwrap()),
                })
                .collect();
            let mut told = Vec::new();
            copy(&files, &CopyProgress::default(), |_, result| {
                told.push(result);
            });
            assert_eq!(told[0], Ok(to("a.jpg")), "{format}");
            assert!(told[1].is_err() && told[1] == told[2], "{format}: {told:?}");
            assert_eq!(fs::read_dir(photos.join("Large")).unwrap().count(), 1);
        }
    }
}

#[test]
fn a_copy_of_nothing() {
    let disk = Disk::new(&[]);
    assert!(is_ok(&disk.copy(&[])));
}
