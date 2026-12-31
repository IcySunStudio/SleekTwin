//! Every rule of docs/decisions.md that protects files has a test here.

use std::fs;
use std::path::{Path, PathBuf};

use sleektwin_core::{Answer, Doubt, Error, Options, Progress, Report, Rule, Status, check};
use tempfile::TempDir;

#[cfg(windows)]
mod drives;

/// Large enough to be compared in three steps.
const LARGE: usize = 300_000;

struct Disk(TempDir);

impl Disk {
    fn new() -> Disk {
        let disk = Disk(tempfile::tempdir().unwrap());
        fs::create_dir(disk.path("cleanup")).unwrap();
        fs::create_dir(disk.path("reference")).unwrap();
        disk
    }

    fn path(&self, name: &str) -> PathBuf {
        // One part at a time, for the Windows commands that refuse `/`.
        self.0.path().join(name.split('/').collect::<PathBuf>())
    }

    fn write(&self, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    fn check(&self) -> Report {
        self.check_folders(&["cleanup"], &["reference"]).unwrap()
    }

    fn check_without(&self, rules: &[&str]) -> Report {
        let folders = (vec![self.path("cleanup")], vec![self.path("reference")]);
        run_without(rules, folders.0, folders.1).unwrap()
    }

    fn check_folders(&self, cleanup: &[&str], reference: &[&str]) -> Result<Report, Error> {
        let paths = |names: &[&str]| names.iter().map(|name| self.path(name)).collect();
        run(paths(cleanup), paths(reference))
    }
}

fn run(cleanup: Vec<PathBuf>, reference: Vec<PathBuf>) -> Result<Report, Error> {
    run_without(&[], cleanup, reference)
}

fn run_without(
    rules: &[&str],
    cleanup: Vec<PathBuf>,
    reference: Vec<PathBuf>,
) -> Result<Report, Error> {
    let added = rules.iter().map(|rule| Rule::new(rule).unwrap());
    let options = Options {
        cleanup,
        reference,
        ignore: Rule::leftovers().into_iter().chain(added).collect(),
        threads: 4,
        duplicates: false,
        skip_hidden: false,
        cache: None,
    };
    check(&options, &Progress::default())
}

fn status<'a>(report: &'a Report, end: &str) -> &'a Status {
    let mut files = report.files.iter().filter(|f| f.path.ends_with(end));
    let file = files
        .next()
        .unwrap_or_else(|| panic!("{end} is not in the report"));
    assert!(files.next().is_none(), "{end} is there twice");
    &file.status
}

fn is_safe(report: &Report, end: &str) -> bool {
    matches!(status(report, end), Status::Safe(_))
}

fn safe_folders(report: &Report) -> Vec<String> {
    let folders = report.safe_folders();
    let name = |path: &Path| path.file_name().unwrap().to_string_lossy().into_owned();
    folders.iter().map(|(path, _)| name(path)).collect()
}

fn large(byte: usize) -> Vec<u8> {
    let mut content: Vec<u8> = (0..LARGE).map(|i| (i % 251) as u8).collect();
    content[byte] ^= 0xff;
    content
}

#[test]
fn renamed_and_moved_files_are_found() {
    let disk = Disk::new();
    disk.write("cleanup/DCIM/IMG_1.jpg", "photo 1");
    disk.write("cleanup/DCIM/video.mp4", large(0));
    disk.write("reference/2024/Summer/beach.jpg", "photo 1");
    disk.write("reference/videos/a/b/c/first steps.mp4", large(0));

    let report = disk.check();
    assert_eq!(report.totals().answer(), Answer::Safe);
    let Status::Safe(copies) = status(&report, "IMG_1.jpg") else {
        panic!()
    };
    assert!(copies.closest().ends_with("2024/Summer/beach.jpg"));
    assert_eq!(copies.count_others(), 0);
}

#[test]
fn a_missing_file_only_keeps_its_own_folders() {
    let disk = Disk::new();
    disk.write("cleanup/2023/jan/a.jpg", "aa");
    disk.write("cleanup/2023/feb/b.jpg", "bb");
    disk.write("cleanup/2024/c.jpg", "cc");
    disk.write("cleanup/2024/only here.jpg", "dd");
    disk.write("reference/x", "aa");
    disk.write("reference/y", "bb");
    disk.write("reference/z", "cc");

    let report = disk.check();
    assert_eq!(report.totals().answer(), Answer::Keep);
    assert_eq!(status(&report, "only here.jpg"), &Status::Missing);
    assert!(is_safe(&report, "c.jpg"));
    // 2023 covers jan and feb.
    assert_eq!(safe_folders(&report), ["2023"]);
}

#[test]
fn a_folder_is_safe_when_its_files_are_scattered() {
    let disk = Disk::new();
    for i in 0..10 {
        disk.write(&format!("cleanup/trip/{i}.jpg"), format!("photo {i}"));
        disk.write(&format!("sorted {i}/{i}/new name"), format!("photo {i}"));
    }
    let reference: Vec<String> = (0..10).map(|i| format!("sorted {i}")).collect();
    let reference: Vec<&str> = reference.iter().map(String::as_str).collect();

    let report = disk.check_folders(&["cleanup"], &reference).unwrap();
    assert_eq!(report.totals().answer(), Answer::Safe);
    assert_eq!(safe_folders(&report), ["cleanup"]);
}

#[test]
fn the_same_name_and_size_prove_nothing() {
    let disk = Disk::new();
    disk.write("cleanup/a.jpg", "photo A");
    disk.write("reference/a.jpg", "photo B");
    assert_eq!(status(&disk.check(), "a.jpg"), &Status::Missing);
}

#[test]
fn one_different_byte_is_enough_wherever_it_is() {
    let edge = 64 * 1024;
    let places = [
        0,
        edge - 1,
        edge,
        LARGE / 2,
        LARGE - edge - 1,
        LARGE - edge,
        LARGE - 1,
    ];
    for place in places {
        let disk = Disk::new();
        disk.write("cleanup/changed", large(place));
        disk.write("cleanup/identical", large(7));
        disk.write("reference/original", large(7));
        let report = disk.check();
        assert_eq!(status(&report, "changed"), &Status::Missing, "byte {place}");
        assert!(is_safe(&report, "identical"));
    }
}

#[test]
fn sizes_around_the_limit_between_small_and_large_files() {
    let limit = 128 * 1024;
    for size in [1, limit - 1, limit, limit + 1] {
        let disk = Disk::new();
        let original = vec![1; size];
        let mut changed = original.clone();
        changed[size / 2] = 2;
        disk.write("cleanup/identical", &original);
        disk.write("cleanup/changed", &changed);
        disk.write("reference/original", &original);
        let report = disk.check();
        assert!(is_safe(&report, "identical"), "{size} bytes");
        assert_eq!(status(&report, "changed"), &Status::Missing, "{size} bytes");
    }
}

#[test]
fn empty_files_never_keep_a_folder() {
    let disk = Disk::new();
    disk.write("cleanup/a/empty", "");
    disk.write("cleanup/a/photo.jpg", "photo");
    disk.write("reference/photo.jpg", "photo");
    let report = disk.check();
    assert_eq!(status(&report, "empty"), &Status::Empty);
    assert_eq!(report.totals().answer(), Answer::Safe);
}

#[test]
fn hidden_files_are_checked() {
    let disk = Disk::new();
    disk.write("cleanup/.hidden/.secret", "only here");
    let report = disk.check();
    assert_eq!(status(&report, ".secret"), &Status::Missing);
}

#[test]
fn copies_in_a_recycle_bin_do_not_count() {
    for bin in [
        "$RECYCLE.BIN/S-1-5/$R1.jpg",
        "@Recycle/a.jpg",
        "SleekTwin Trash/Phone/a.jpg",
    ] {
        let disk = Disk::new();
        disk.write("cleanup/a.jpg", "photo");
        disk.write(&format!("reference/{bin}"), "photo");
        assert_eq!(status(&disk.check(), "a.jpg"), &Status::Missing, "{bin}");
    }
    // But a recycle bin in Cleanup is checked like the rest.
    let disk = Disk::new();
    disk.write("cleanup/$RECYCLE.BIN/a.jpg", "photo");
    assert_eq!(status(&disk.check(), "a.jpg"), &Status::Missing);
}

#[test]
fn several_folders_on_each_side() {
    let disk = Disk::new();
    disk.write("phone/a.jpg", "aa");
    disk.write("usb/b.jpg", "bb");
    disk.write("usb/c.jpg", "cc");
    disk.write("photos/1", "aa");
    disk.write("archive/2", "bb");
    let report = disk
        .check_folders(&["phone", "usb"], &["photos", "archive"])
        .unwrap();
    assert_eq!(report.totals().files, 3);
    assert_eq!(status(&report, "c.jpg"), &Status::Missing);
    assert_eq!(safe_folders(&report), ["phone"]);
}

#[test]
fn a_folder_given_twice_is_counted_once() {
    let disk = Disk::new();
    disk.write("cleanup/sub/a.jpg", "aa");
    let folders = ["cleanup", "cleanup/sub", "cleanup"];
    let report = disk.check_folders(&folders, &["reference"]).unwrap();
    assert_eq!(report.totals().files, 1);
}

#[test]
fn a_folder_cannot_be_its_own_reference() {
    let disk = Disk::new();
    disk.write("cleanup/a.jpg", "photo");
    disk.write("cleanup/sorted/a.jpg", "photo");
    for reference in ["cleanup", "cleanup/sorted"] {
        let result = disk.check_folders(&["cleanup"], &[reference]);
        assert!(matches!(result, Err(Error::Folder(..))), "{reference}");
    }
}

#[test]
fn cleanup_inside_reference_does_not_match_itself() {
    let disk = Disk::new();
    disk.write("reference/old phone/a.jpg", "in both");
    disk.write("reference/old phone/b.jpg", "only here");
    disk.write("reference/2024/a.jpg", "in both");
    let report = disk
        .check_folders(&["reference/old phone"], &["reference"])
        .unwrap();
    assert!(is_safe(&report, "old phone/a.jpg"));
    assert_eq!(status(&report, "b.jpg"), &Status::Missing);
    assert_eq!(report.reference_files(), 1);
}

/// For example, to empty a whole drive and keep `Photos`, which is on it.
#[test]
fn a_reference_inside_cleanup_is_accepted_when_it_is_ignored() {
    let disk = Disk::new();
    disk.write("drive/old/a.jpg", "photo");
    disk.write("drive/sorted/photos/2024/renamed.jpg", "photo");
    disk.write("drive/sorted/photos/2024/c.jpg", "only in reference");
    let (drive, photos) = (disk.path("drive"), disk.path("drive/sorted/photos"));
    let run = |rule: &str| run_without(&[rule], vec![drive.clone()], vec![photos.clone()]);

    let full_path = photos.display().to_string();
    for rule in [&full_path, "photos", "sorted", "sorted/photos"] {
        let report = run(rule).unwrap();
        assert!(is_safe(&report, "a.jpg"), "{rule}");
        let totals = report.totals();
        assert_eq!((totals.files, totals.ignored), (1, 2), "{rule}");
        let kept: Vec<_> = report.reference_in_cleanup().collect();
        assert_eq!(kept, [photos.canonicalize().unwrap()], "{rule}");
    }
    // The rule has to cover the whole Reference folder, not only what is inside.
    for rule in ["old", "2024", "*.jpg", "drive"] {
        assert!(matches!(run(rule), Err(Error::Folder(..))), "{rule}");
    }

    disk.write("drive/old/b.jpg", "only here");
    let report = run(&full_path).unwrap();
    assert_eq!(status(&report, "b.jpg"), &Status::Missing);
}

#[test]
fn a_folder_is_never_its_own_reference_even_when_ignored() {
    let disk = Disk::new();
    disk.write("cleanup/a.jpg", "photo");
    let cleanup = disk.path("cleanup");
    for rule in ["cleanup", &cleanup.display().to_string()] {
        let result = run_without(&[rule], vec![cleanup.clone()], vec![cleanup.clone()]);
        assert!(matches!(result, Err(Error::Folder(..))), "{rule}");
    }
}

/// Such a folder would not be checked, and nothing would say so.
#[test]
fn a_chosen_folder_that_another_one_ignores_is_refused() {
    let disk = Disk::new();
    disk.write("phone/camera/a.jpg", "only here");
    disk.write("photos/a.jpg", "other");
    let (phone, camera) = (disk.path("phone"), disk.path("phone/camera"));
    let photos = disk.path("photos");
    let both = vec![phone, camera];
    let result = run_without(&["camera"], both.clone(), vec![photos.clone()]);
    assert!(matches!(result, Err(Error::Folder(..))));
    let result = run_without(&["camera"], vec![photos.clone()], both.clone());
    assert!(matches!(result, Err(Error::Folder(..))));
    assert!(run_without(&["*.tmp"], both, vec![photos]).is_ok());
}

#[test]
fn a_folder_that_does_not_exist_is_an_error() {
    let disk = Disk::new();
    let result = disk.check_folders(&["cleanup"], &["nowhere"]);
    assert!(matches!(result, Err(Error::Folder(..))));
}

#[test]
fn a_second_name_for_the_same_content_is_a_copy() {
    let disk = Disk::new();
    let file = disk.write("cleanup/a.jpg", "photo");
    fs::hard_link(file, disk.path("reference/a.jpg")).unwrap();
    assert!(is_safe(&disk.check(), "a.jpg"));
}

#[test]
fn system_leftovers_are_never_missing() {
    let disk = Disk::new();
    disk.write("cleanup/trip/a.jpg", "photo");
    disk.write("cleanup/trip/Thumbs.db", "thumbnails");
    disk.write("cleanup/trip/Desktop.ini", "icon");
    disk.write("reference/a.jpg", "photo");
    let totals = disk.check().totals();
    assert_eq!(totals.answer(), Answer::Safe);
    assert_eq!((totals.files, totals.leftovers, totals.ignored), (1, 2, 0));

    // A folder with such a name can hold anything.
    disk.write("cleanup/thumbs.db/b.jpg", "only here");
    assert_eq!(status(&disk.check(), "b.jpg"), &Status::Missing);
}

#[test]
fn a_folder_with_only_system_leftovers_is_safe() {
    let disk = Disk::new();
    disk.write("cleanup/old/Thumbs.db", "thumbnails");
    assert_eq!(disk.check().totals().answer(), Answer::Safe);

    // Not with something that the user chose to ignore: nobody checked it.
    disk.write("cleanup/old/film.mov", "only here");
    let report = disk.check_without(&["*.mov"]);
    assert_eq!(report.totals().answer(), Answer::Nothing);
    assert!(safe_folders(&report).is_empty());
    assert_eq!(disk.check().totals().answer(), Answer::Keep);
}

#[test]
fn ignored_files_are_counted_but_not_checked() {
    let disk = Disk::new();
    disk.write("cleanup/camera/a.jpg", "photo");
    disk.write("cleanup/camera/.thumbnails/deep/1.jpg", "one");
    disk.write("cleanup/camera/.thumbnails/2.jpg", "two");
    disk.write("cleanup/notes.tmp", "draft");
    disk.write("reference/a.jpg", "photo");
    assert_eq!(disk.check().totals().missing, 3);

    let report = disk.check_without(&[".thumbnails", "*.tmp", "nothing"]);
    let totals = report.totals();
    assert_eq!(totals.answer(), Answer::Safe);
    assert_eq!((totals.files, totals.ignored), (1, 3));
    let ignored = report.ignored().into_iter().skip(Rule::leftovers().len());
    let ignored: Vec<_> = ignored.map(|(r, n, size)| (r.text(), n, size)).collect();
    let expected = [(".thumbnails", 2, 6), ("*.tmp", 1, 5), ("nothing", 0, 0)];
    assert_eq!(ignored, expected);
}

#[test]
fn what_comes_after_an_ignored_folder_is_checked() {
    let disk = Disk::new();
    // Several folders, because the disk gives them in any order.
    for i in 0..5 {
        disk.write(&format!("cleanup/{i}/cache/deep/ignored.jpg"), "ignored");
        disk.write(&format!("cleanup/{i}/a.jpg"), "only here");
    }
    let totals = disk.check_without(&["cache"]).totals();
    assert_eq!((totals.missing, totals.ignored), (5, 5));
}

#[test]
fn a_missing_file_stays_missing_next_to_ignored_ones() {
    let disk = Disk::new();
    disk.write("cleanup/camera/a.jpg", "only here");
    disk.write("cleanup/camera/b.tmp", "draft");
    let report = disk.check_without(&["*.tmp"]);
    assert_eq!(report.totals().answer(), Answer::Keep);
    assert!(safe_folders(&report).is_empty());
}

#[test]
fn a_folder_with_only_ignored_files_is_not_called_safe() {
    let disk = Disk::new();
    disk.write("cleanup/drafts/b.tmp", "draft");
    let report = disk.check_without(&["*.tmp"]);
    assert_eq!(report.totals().answer(), Answer::Nothing);
    assert!(safe_folders(&report).is_empty());
}

#[test]
fn an_ignored_copy_does_not_count() {
    let disk = Disk::new();
    disk.write("cleanup/a.jpg", "photo");
    disk.write("reference/to sort/a.jpg", "photo");
    assert!(is_safe(&disk.check(), "a.jpg"));
    assert_eq!(
        status(&disk.check_without(&["to sort"]), "a.jpg"),
        &Status::Missing
    );

    let there = disk.path("reference/to sort").display().to_string();
    assert_eq!(
        status(&disk.check_without(&[&there]), "a.jpg"),
        &Status::Missing
    );
    let elsewhere = disk.path("to sort").display().to_string();
    assert!(is_safe(&disk.check_without(&[&elsewhere]), "a.jpg"));
}

#[test]
fn a_chosen_folder_is_always_checked() {
    let disk = Disk::new();
    disk.write("cleanup/a.jpg", "only here");
    let rules = [
        "cleanup",
        "reference",
        &disk.path("cleanup").display().to_string(),
    ];
    assert_eq!(
        status(&disk.check_without(&rules), "a.jpg"),
        &Status::Missing
    );
}

#[test]
fn a_cancelled_check_gives_no_result() {
    let disk = Disk::new();
    disk.write("cleanup/a.jpg", "photo");
    let options = Options {
        cleanup: vec![disk.path("cleanup")],
        reference: vec![disk.path("reference")],
        ignore: Vec::new(),
        threads: 1,
        duplicates: false,
        skip_hidden: false,
        cache: None,
    };
    let progress = Progress::default();
    progress.cancel();
    assert!(matches!(check(&options, &progress), Err(Error::Cancelled)));
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn block(path: &Path) -> bool {
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        // The administrator can read everything.
        fs::File::open(path).is_err()
    }

    #[test]
    fn a_full_path_can_go_through_a_link() {
        let disk = Disk::new();
        disk.write("cleanup/old/a.jpg", "only here");
        symlink(disk.path("cleanup"), disk.path("shortcut")).unwrap();
        for rule in ["shortcut/old", "shortcut/old/a.jpg", "shortcut/o*"] {
            let rule = disk.path(rule).display().to_string();
            assert_eq!(disk.check_without(&[&rule]).totals().ignored, 1, "{rule}");
        }
    }

    #[test]
    fn an_ignored_folder_that_cannot_be_read_is_ignored() {
        let disk = Disk::new();
        disk.write("cleanup/a.jpg", "photo");
        disk.write("reference/a.jpg", "photo");
        disk.write("cleanup/private/b.jpg", "only here");
        if !block(&disk.path("cleanup/private")) {
            return;
        }
        assert_eq!(disk.check().totals().answer(), Answer::CantTell);
        let report = disk.check_without(&["private"]);
        assert_eq!(report.totals().answer(), Answer::Safe);
        assert_eq!(report.totals().ignored, 1);
        // Another folder that cannot be read stays a problem, whatever comes first.
        for i in 0..5 {
            disk.write(&format!("cleanup/{i}/b.jpg"), "only here");
            block(&disk.path(&format!("cleanup/{i}")));
        }
        assert_eq!(disk.check_without(&["private"]).totals().cant_tell, 5);
        for name in ["private", "0", "1", "2", "3", "4"] {
            let folder = disk.path("cleanup").join(name);
            fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
        }
    }

    #[test]
    fn links_are_not_followed() {
        let disk = Disk::new();
        let outside = disk.write("outside/a.jpg", "photo");
        disk.write("reference/a.jpg", "photo");
        symlink(outside, disk.path("cleanup/link.jpg")).unwrap();
        symlink(disk.path("outside"), disk.path("cleanup/folder")).unwrap();
        let report = disk.check();
        assert!(matches!(status(&report, "link.jpg"), Status::CantTell(_)));
        assert!(matches!(status(&report, "folder"), Status::CantTell(_)));
        assert_eq!(report.files.len(), 2);
        assert_eq!(report.totals().answer(), Answer::CantTell);
    }

    #[test]
    fn what_cannot_be_read_is_never_safe() {
        let disk = Disk::new();
        let file = disk.write("cleanup/a.jpg", "photo");
        disk.write("cleanup/locked/b.jpg", "photo");
        disk.write("reference/a.jpg", "photo");
        if !block(&file) || !block(&disk.path("cleanup/locked")) {
            return;
        }
        let report = disk.check();
        assert!(matches!(status(&report, "a.jpg"), Status::CantTell(_)));
        assert!(matches!(status(&report, "locked"), Status::CantTell(_)));
        fs::set_permissions(
            disk.path("cleanup/locked"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }

    #[test]
    fn a_reference_file_that_cannot_be_read_is_not_called_missing() {
        let disk = Disk::new();
        disk.write("cleanup/a.jpg", "photo");
        disk.write("cleanup/b.jpg", "another size");
        if !block(&disk.write("reference/a.jpg", "photo")) {
            return;
        }
        let report = disk.check();
        let Status::CantTell(Doubt::CouldBe(file)) = status(&report, "a.jpg") else {
            panic!("{:?}", status(&report, "a.jpg"));
        };
        assert_eq!(
            (&file.path, file.others),
            (&report.reference_problems[0].path, 0)
        );
        assert_eq!(file.reason, report.reference_problems[0].reason);
        assert_eq!(status(&report, "b.jpg"), &Status::Missing);
        assert_eq!(report.reference_problems.len(), 1);
    }
}

#[test]
fn the_copy_shown_is_the_one_that_looks_like_the_original() {
    let disk = Disk::new();
    disk.write("cleanup/Ski/a.jpg", "same");
    disk.write("reference/2026/Ski/a.jpg", "same");
    disk.write("reference/2025/Ski 2/a.jpg", "same");
    disk.write("reference/2025/b.jpg", "same");
    disk.write("reference/2027/Ski/c.jpg", "same");
    let Status::Safe(copies) = status(&disk.check(), "a.jpg").clone() else {
        panic!("it is in Reference");
    };
    let closest = copies.closest();
    assert!(closest.ends_with("2026/Ski/a.jpg"), "{closest:?}");
    // The others are known too.
    let others: Vec<_> = copies.others().collect();
    assert_eq!((others.len(), copies.count_others()), (3, 3));
    for end in ["2025/Ski 2/a.jpg", "2025/b.jpg", "2027/Ski/c.jpg"] {
        assert!(others.iter().any(|path| path.ends_with(end)), "{others:?}");
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::drives::{Card, through_the_network};
    use sleektwin_core::ONLY_ONLINE;
    use std::process::Command;

    #[test]
    fn the_same_file_through_the_network_is_not_a_copy() {
        let disk = Disk::new();
        disk.write("cleanup/a.jpg", "photo");
        disk.write("cleanup/large.mp4", large(0));
        // Each of them must not be the copy of another one either.
        disk.write("cleanup/a again.jpg", "photo");
        disk.write("cleanup/large again.mp4", large(0));
        let reference = through_the_network(&disk.path("cleanup"));
        assert!(reference.is_dir(), "{} is needed", reference.display());
        let report = run(vec![disk.path("cleanup")], vec![reference]).unwrap();
        for name in ["a.jpg", "a again.jpg", "large.mp4", "large again.mp4"] {
            let found = status(&report, name);
            assert!(matches!(found, Status::SameFile(_)), "{name}: {found:?}");
        }
        assert_eq!(report.totals().answer(), Answer::Keep);

        // With a real copy, the file itself still does not count.
        disk.write("reference/b.jpg", "photo");
        let reference = vec![
            through_the_network(&disk.path("cleanup")),
            disk.path("reference"),
        ];
        let report = run(vec![disk.path("cleanup")], reference).unwrap();
        for name in ["a.jpg", "a again.jpg"] {
            let Status::Safe(copies) = status(&report, name) else {
                panic!("there is a copy of {name}");
            };
            assert!(copies.closest().ends_with("reference/b.jpg"));
            assert_eq!(copies.count_others(), 0);
        }
    }

    #[test]
    fn a_folder_is_ignored_through_the_network() {
        let disk = Disk::new();
        disk.write("cleanup/a.jpg", "photo");
        disk.write("reference/to sort/a.jpg", "photo");
        let reference = through_the_network(&disk.path("reference"));
        let rule = reference.join("TO SORT").display().to_string();
        let report = run_without(&[&rule], vec![disk.path("cleanup")], vec![reference]).unwrap();
        assert_eq!(status(&report, "a.jpg"), &Status::Missing);
    }

    #[test]
    #[ignore = "needs the drive letter Q"]
    fn a_folder_is_ignored_through_another_drive_letter() {
        let disk = Disk::new();
        disk.write("cleanup/old/a.jpg", "only here");
        let subst = |what: &[&std::ffi::OsStr]| Command::new("subst").args(what).status();
        let folder = disk.path("cleanup");
        assert!(subst(&["Q:".as_ref(), folder.as_ref()]).unwrap().success());
        let report = disk.check_without(&[r"Q:\old"]);
        subst(&["Q:".as_ref(), "/D".as_ref()]).unwrap();
        assert_eq!(report.totals().ignored, 1);
    }

    #[test]
    #[ignore = "needs an administrator, and the drive letters S and T"]
    fn the_same_file_on_a_memory_card_is_not_a_copy() {
        for (format, letter) in [("fat32", 'S'), ("exfat", 'T')] {
            let disk = Disk::new();
            let _card = Card::new(disk.path("card.vhd"), format, letter);
            let photos = PathBuf::from(format!(r"{letter}:\photos"));
            let copies = PathBuf::from(format!(r"{letter}:\copies"));
            for folder in [&photos, &copies] {
                fs::create_dir(folder).unwrap();
                fs::write(folder.join("a.jpg"), "photo").unwrap();
            }
            let shared = through_the_network(&photos);
            assert!(shared.is_dir(), "{} is needed", shared.display());

            let report = run(vec![photos.clone()], vec![shared]).unwrap();
            let found = status(&report, "a.jpg");
            assert!(matches!(found, Status::SameFile(_)), "{format}: {found:?}");

            let report = run(vec![photos], vec![copies]).unwrap();
            assert!(is_safe(&report, "a.jpg"), "{format}");
        }
    }

    #[test]
    fn a_real_copy_through_the_network_counts() {
        let disk = Disk::new();
        disk.write("cleanup/a.jpg", "photo");
        disk.write("reference/a.jpg", "photo");
        let reference = through_the_network(&disk.path("reference"));
        let report = run(vec![disk.path("cleanup")], vec![reference]).unwrap();
        assert!(is_safe(&report, "a.jpg"));
    }

    #[test]
    fn online_files_are_never_downloaded() {
        let disk = Disk::new();
        let online = disk.write("cleanup/online.jpg", "photo");
        disk.write("reference/a.jpg", "photo");
        let done = Command::new("attrib").arg("+O").arg(&online).status();
        assert!(done.unwrap().success());
        let report = disk.check();
        let doubt = Doubt::NotRead(ONLY_ONLINE.into());
        assert_eq!(status(&report, "online.jpg"), &Status::CantTell(doubt));
    }

    #[test]
    fn an_online_copy_is_shown_with_its_reason() {
        let disk = Disk::new();
        disk.write("cleanup/a.jpg", "photo");
        disk.write("cleanup/b.jpg", "other");
        disk.write("reference/b.jpg", "other");
        for name in ["2.jpg", "1.jpg", "3.jpg"] {
            let online = disk.write(&format!("reference/{name}"), "12345");
            let done = Command::new("attrib").arg("+O").arg(&online).status();
            assert!(done.unwrap().success());
        }
        let report = disk.check();
        assert!(is_safe(&report, "b.jpg"));
        let Status::CantTell(Doubt::CouldBe(file)) = status(&report, "a.jpg") else {
            panic!("{:?}", status(&report, "a.jpg"));
        };
        assert!(file.path.ends_with("1.jpg"), "{file:?}");
        assert_eq!((&file.reason[..], file.others), (ONLY_ONLINE, 2));
    }

    #[test]
    fn folder_links_are_not_followed() {
        let disk = Disk::new();
        disk.write("outside/a.jpg", "photo");
        disk.write("reference/a.jpg", "photo");
        let done = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(disk.path("cleanup/link"))
            .arg(disk.path("outside"))
            .status();
        assert!(done.unwrap().success());
        let report = disk.check();
        assert!(matches!(status(&report, "link"), Status::CantTell(_)));
        assert_eq!(report.files.len(), 1);
    }

    #[test]
    fn very_long_paths_are_read() {
        let disk = Disk::new();
        let long = ["a long folder name to go over the limit"; 10].join(r"\");
        for side in ["cleanup", "reference"] {
            let folder = disk.path(side).canonicalize().unwrap().join(&long);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("a.jpg"), "photo").unwrap();
        }
        assert!(is_safe(&disk.check(), "a.jpg"));
    }
}
