//! Every rule of docs/decisions.md that protects files has a test here.

use std::fs;
use std::path::{Path, PathBuf};

use sleektwin_core::{Answer, Error, Options, Progress, Report, Status, check};
use tempfile::TempDir;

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

    fn check_folders(&self, cleanup: &[&str], reference: &[&str]) -> Result<Report, Error> {
        let paths = |names: &[&str]| names.iter().map(|name| self.path(name)).collect();
        run(paths(cleanup), paths(reference))
    }
}

fn run(cleanup: Vec<PathBuf>, reference: Vec<PathBuf>) -> Result<Report, Error> {
    let options = Options {
        cleanup,
        reference,
        threads: 4,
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
    let Status::Safe(copy) = status(&report, "IMG_1.jpg") else {
        panic!()
    };
    assert!(copy.ends_with("2024/Summer/beach.jpg"));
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
    for bin in ["$RECYCLE.BIN/S-1-5/$R1.jpg", "@Recycle/a.jpg"] {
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
    assert_eq!(report.reference_files, 1);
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
fn a_cancelled_check_gives_no_result() {
    let disk = Disk::new();
    disk.write("cleanup/a.jpg", "photo");
    let options = Options {
        cleanup: vec![disk.path("cleanup")],
        reference: vec![disk.path("reference")],
        threads: 1,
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
        assert!(matches!(status(&report, "a.jpg"), Status::CantTell(_)));
        assert_eq!(status(&report, "b.jpg"), &Status::Missing);
        assert_eq!(report.reference_problems.len(), 1);
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::process::Command;

    /// `C:\folder` seen through the network, as `\\localhost\C$\folder`.
    fn through_the_network(path: &Path) -> PathBuf {
        let path = path.display().to_string();
        PathBuf::from(format!(r"\\localhost\{}${}", &path[..1], &path[2..]))
    }

    #[test]
    fn the_same_file_through_the_network_is_not_a_copy() {
        let disk = Disk::new();
        disk.write("cleanup/a.jpg", "photo");
        disk.write("cleanup/large.mp4", large(0));
        let reference = through_the_network(&disk.path("cleanup"));
        assert!(reference.is_dir(), "{} is needed", reference.display());
        let report = run(vec![disk.path("cleanup")], vec![reference]).unwrap();
        assert!(matches!(status(&report, "a.jpg"), Status::SameFile(_)));
        assert!(matches!(status(&report, "large.mp4"), Status::SameFile(_)));
        assert_eq!(report.totals().answer(), Answer::Keep);
    }

    /// A small virtual disk, formatted like a memory card or a USB stick.
    struct Card(PathBuf);

    impl Card {
        const LETTER: char = 'S';

        fn new(folder: &Path, format: &str) -> Card {
            let card = Card(folder.join(format!("{format}.vhd")));
            let letter = Card::LETTER;
            let (done, text) = card.diskpart(&format!(
                "create vdisk file=\"{}\" maximum=64\nselect vdisk file=\"{0}\"\nattach vdisk\n\
                 create partition primary\nformat fs={format} quick\nassign letter={letter}\n",
                card.0.display()
            ));
            assert!(done, "{text}");
            card
        }

        /// Whether it worked, and what it said.
        fn diskpart(&self, commands: &str) -> (bool, String) {
            let script = self.0.with_extension("txt");
            fs::write(&script, commands).unwrap();
            let done = Command::new("diskpart").arg("/s").arg(&script).output();
            let done = done.unwrap();
            let text = String::from_utf8_lossy(&done.stdout).into_owned();
            (done.status.success(), text)
        }
    }

    impl Drop for Card {
        fn drop(&mut self) {
            let file = self.0.display();
            let (done, text) =
                self.diskpart(&format!("select vdisk file=\"{file}\"\ndetach vdisk\n"));
            if !done {
                eprintln!("{text}"); // A panic here would hide why the test failed.
            }
        }
    }

    #[test]
    #[ignore = "needs an administrator, and the drive letter S"]
    fn the_same_file_on_a_memory_card_is_not_a_copy() {
        for format in ["fat32", "exfat"] {
            let disk = Disk::new();
            let _card = Card::new(disk.0.path(), format);
            let photos = PathBuf::from(format!(r"{}:\photos", Card::LETTER));
            let copies = PathBuf::from(format!(r"{}:\copies", Card::LETTER));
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
        assert!(matches!(status(&report, "online.jpg"), Status::CantTell(_)));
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
