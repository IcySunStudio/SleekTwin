//! The cache may only save time: a wrong answer because of it could lose a file.

use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::thread::sleep;
use std::time::Duration;

use rusqlite::Connection;
use sleektwin_core::{Answer, Error, Options, Progress, Report, check};
use tempfile::TempDir;

/// Large enough to be compared in three steps.
const LARGE: usize = 300_000;

struct Disk(TempDir);

impl Disk {
    /// A small and a large file, that Cleanup and Reference both have.
    fn new() -> Disk {
        let disk = Disk(tempfile::tempdir().unwrap());
        for folder in ["cleanup", "reference"] {
            fs::create_dir(disk.path(folder)).unwrap();
            fs::write(disk.path(folder).join("small.jpg"), "photo").unwrap();
            fs::write(disk.path(folder).join("large.mp4"), vec![7; LARGE]).unwrap();
        }
        disk
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn options(&self) -> Options {
        Options {
            cleanup: vec![self.path("cleanup")],
            reference: vec![self.path("reference")],
            ignore: Vec::new(),
            threads: 4,
            duplicates: false,
            skip_hidden: false,
            cache: Some(self.path("cache")),
        }
    }

    fn check(&self) -> Report {
        check(&self.options(), &Progress::default()).unwrap()
    }

    fn cached_files(&self) -> i64 {
        let cache = Connection::open(self.path("cache").join("cache.db")).unwrap();
        cache
            .query_row("SELECT count(*) FROM files", [], |row| row.get(0))
            .unwrap()
    }
}

/// A file that has just changed is never kept in the cache.
fn wait() {
    sleep(Duration::from_millis(3200));
}

/// Changes one byte, and puts the date back as some photo programs do.
fn edit(path: &Path, position: u64) {
    let date = fs::metadata(path).unwrap().modified().unwrap();
    let mut file = fs::OpenOptions::new().write(true).open(path).unwrap();
    file.seek(SeekFrom::Start(position)).unwrap();
    file.write_all(b"!").unwrap();
    file.set_modified(date).unwrap();
}

fn answer(report: &Report) -> Answer {
    report.totals().answer()
}

#[test]
fn unchanged_files_are_not_read_again() {
    let disk = Disk::new();
    wait();
    let first = disk.check();
    assert_eq!(first.cache_problem, None);
    assert_eq!(answer(&first), Answer::Safe);
    assert!(first.bytes_read > 2 * LARGE as u64);
    assert_eq!(first.bytes_cached, 0);

    let progress = Progress::default();
    let second = check(&disk.options(), &progress).unwrap();
    assert_eq!(answer(&second), Answer::Safe);
    assert_eq!(second.bytes_read, 0);
    assert_eq!(second.bytes_cached, first.bytes_read);
    // These bytes say nothing about the speed of the disk.
    assert_eq!(progress.files_compared.load(Relaxed), 4);
    assert_eq!(progress.bytes_done.load(Relaxed), 2 * LARGE as u64);
    assert_eq!(progress.bytes_cached.load(Relaxed), 2 * LARGE as u64);
}

#[test]
fn an_edited_file_is_read_again_even_with_its_old_date() {
    let disk = Disk::new();
    wait();
    assert_eq!(answer(&disk.check()), Answer::Safe);

    // In the middle of the large file, where only a full reading sees it.
    edit(&disk.path("reference/large.mp4"), LARGE as u64 / 2);
    edit(&disk.path("cleanup/small.jpg"), 2);
    assert_eq!(disk.check().totals().missing, 2);

    // Now that the new content is kept, the old one must be forgotten.
    wait();
    assert_eq!(disk.check().totals().missing, 2);
    let report = disk.check();
    assert_eq!(report.totals().missing, 2);
    assert_eq!(report.bytes_read, 0);
}

#[test]
fn a_file_that_has_just_changed_is_not_kept() {
    let disk = Disk::new();
    disk.check();
    let report = disk.check();
    assert_eq!(answer(&report), Answer::Safe);
    assert_eq!(report.bytes_cached, 0);
}

#[test]
fn files_that_are_gone_are_forgotten() {
    let disk = Disk::new();
    wait();
    disk.check();
    assert_eq!(disk.cached_files(), 4);

    fs::remove_file(disk.path("cleanup/small.jpg")).unwrap();
    fs::remove_file(disk.path("reference/large.mp4")).unwrap();
    disk.check();
    assert_eq!(disk.cached_files(), 2);
}

#[test]
fn a_neighbour_with_a_similar_name_is_not_forgotten() {
    let disk = Disk::new();
    fs::create_dir(disk.path("cleanup 2")).unwrap();
    fs::write(disk.path("cleanup 2/small.jpg"), "photo").unwrap();
    wait();
    let mut options = disk.options();
    options.cleanup.push(disk.path("cleanup 2"));
    check(&options, &Progress::default()).unwrap();
    assert_eq!(disk.cached_files(), 5);
    disk.check();
    assert_eq!(disk.cached_files(), 5);
}

#[test]
fn a_damaged_cache_starts_again() {
    let disk = Disk::new();
    wait();
    fs::create_dir(disk.path("cache")).unwrap();
    let file = disk.path("cache/cache.db");
    fs::write(&file, "this is not a cache").unwrap();
    let report = disk.check();
    assert_eq!(answer(&report), Answer::Safe);
    assert_eq!(report.cache_problem, None);
    assert_eq!(disk.check().bytes_read, 0);

    // Damaged after its first page, so it still opens.
    let mut content = fs::read(&file).unwrap();
    content[4096..].fill(0xff);
    fs::write(&file, content).unwrap();
    let report = disk.check();
    assert_eq!(answer(&report), Answer::Safe);
    assert!(report.cache_problem.is_some());
    assert!(report.bytes_read > 0);

    disk.check();
    assert_eq!(disk.check().bytes_read, 0);
}

#[test]
fn a_cache_of_another_version_starts_again() {
    let disk = Disk::new();
    wait();
    disk.check();
    let cache = Connection::open(disk.path("cache/cache.db")).unwrap();
    let other = "ALTER TABLE files DROP COLUMN whole; PRAGMA user_version = 999;";
    cache.execute_batch(other).unwrap();
    drop(cache);

    let report = disk.check();
    assert_eq!(answer(&report), Answer::Safe);
    assert_eq!(report.cache_problem, None);
    assert_eq!(report.bytes_cached, 0);
    assert_eq!(disk.check().bytes_read, 0);
}

#[test]
fn the_check_goes_on_without_a_cache() {
    let disk = Disk::new();
    fs::write(disk.path("cache"), "a file where the folder should be").unwrap();
    let report = disk.check();
    assert_eq!(answer(&report), Answer::Safe);
    assert!(report.cache_problem.is_some());
}

#[test]
fn a_cancelled_check_keeps_what_it_has_read() {
    let disk = Disk::new();
    for i in 0..30 {
        for folder in ["cleanup", "reference"] {
            let content = vec![i; 2_000_000 + i as usize];
            fs::write(disk.path(folder).join(format!("{i}.mp4")), content).unwrap();
        }
    }
    wait();
    let (options, progress) = (disk.options(), Progress::default());
    let result = std::thread::scope(|scope| {
        let check = scope.spawn(|| check(&options, &progress));
        // At least one file is read, and most are not.
        while progress.files_done.load(Relaxed) == 0 {
            std::hint::spin_loop();
        }
        progress.cancel();
        check.join().unwrap()
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    let report = disk.check();
    assert_eq!(answer(&report), Answer::Safe);
    assert!(report.bytes_cached > 0);
}

#[test]
fn two_checks_can_run_at_the_same_time() {
    let disk = Disk::new();
    wait();
    std::thread::scope(|scope| {
        let checks: Vec<_> = (0..4).map(|_| scope.spawn(|| disk.check())).collect();
        for check in checks {
            let report = check.join().unwrap();
            assert_eq!(answer(&report), Answer::Safe);
            assert_eq!(report.cache_problem, None);
        }
    });
    assert_eq!(disk.check().bytes_read, 0);
}

#[cfg(unix)]
#[test]
fn other_users_cannot_open_the_cache() {
    use std::os::unix::fs::PermissionsExt;
    let disk = Disk::new();
    disk.check();
    let cache = fs::metadata(disk.path("cache")).unwrap();
    assert_eq!(cache.permissions().mode() & 0o777, 0o700);
}

#[cfg(windows)]
#[test]
fn an_edited_file_is_seen_through_the_network() {
    let disk = Disk::new();
    let reference = disk.path("reference").display().to_string();
    let mut options = disk.options();
    options.reference = vec![PathBuf::from(format!(
        r"\\localhost\{}${}",
        &reference[..1],
        &reference[2..]
    ))];
    let check = || check(&options, &Progress::default()).unwrap();
    wait();
    check();
    let report = check();
    assert_eq!((answer(&report), report.bytes_read), (Answer::Safe, 0));

    edit(&disk.path("reference/large.mp4"), LARGE as u64 / 2);
    assert_eq!(check().totals().missing, 1);
}
