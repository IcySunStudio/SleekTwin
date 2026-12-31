//! The folders of the system: they are not even listed, on both sides.

use std::fs;
use std::path::PathBuf;

use sleektwin_core::{Answer, Options, Progress, Report, Rule, Status, check};
use tempfile::TempDir;

/// Every drive has one, whatever its other folders.
const SYSTEM: &str = match cfg!(windows) {
    true => "System Volume Information",
    false => "lost+found",
};

struct Disk(TempDir);

impl Disk {
    fn new(files: &[(&str, &str)]) -> Disk {
        let disk = Disk(tempfile::tempdir().unwrap());
        fs::create_dir(disk.path("cleanup")).unwrap();
        fs::create_dir(disk.path("reference")).unwrap();
        for (path, content) in files {
            let path = disk.path(&path.replace("SYSTEM", SYSTEM));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        disk
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().canonicalize().unwrap().join(name)
    }

    fn check(&self, cleanup: &str) -> Report {
        let options = Options {
            cleanup: vec![self.path(&cleanup.replace("SYSTEM", SYSTEM))],
            reference: vec![self.path("reference")],
            ignore: Rule::system(),
            threads: 1,
            duplicates: true,
            skip_hidden: false,
            cache: None,
        };
        check(&options, &Progress::default()).unwrap()
    }
}

#[test]
fn system_folders_are_not_listed() {
    let disk = Disk::new(&[
        ("cleanup/a.jpg", "photo"),
        ("cleanup/backup/SYSTEM/only here", "unknown"),
        ("reference/a.jpg", "photo"),
        ("reference/SYSTEM/copy of a.jpg", "photo"),
    ]);
    let report = disk.check("cleanup");
    let names: Vec<_> = report
        .files
        .iter()
        .map(|file| file.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(names, ["a.jpg", SYSTEM]);
    assert!(matches!(report.files[1].status, Status::System(_)));
    assert_eq!((report.system_folders, report.reference_files()), (2, 1));

    // It can go, but not as a whole: something in it was not checked.
    let totals = report.totals();
    assert_eq!((totals.files, totals.system), (1, 1));
    assert!(totals.answer() == Answer::Safe && totals.is_partial());
    let folders = report.folders();
    let backup = folders[disk.path("cleanup").join("backup").as_path()];
    assert_eq!(backup.answer(), Answer::Nothing);
    // The one of Reference is not a second copy.
    assert!(matches!(&report.files[0].status, Status::Safe(copies) if copies.count_others() == 0));
}

/// What the user has deleted on a USB stick is still there, until its folder is deleted by hand.
#[test]
fn what_is_already_deleted_does_not_count() {
    let disk = Disk::new(&[
        ("cleanup/a.jpg", "photo"),
        ("cleanup/SleekTwin Trash/Phone/a.jpg", "photo"),
        ("cleanup/SleekTwin Trash/Phone/b.jpg", "only here"),
        ("reference/SleekTwin Trash/a.jpg", "photo"),
    ]);
    let report = disk.check("cleanup");
    let totals = report.totals();
    assert_eq!((totals.files, totals.missing, totals.system), (1, 1, 1));
    assert!(report.twins.concat().is_empty());
}

/// An update could delete it.
#[test]
fn a_copy_in_a_system_folder_does_not_count() {
    let disk = Disk::new(&[
        ("cleanup/a.jpg", "photo"),
        ("reference/SYSTEM/a.jpg", "photo"),
    ]);
    let report = disk.check("cleanup");
    assert_eq!(report.files[0].status, Status::Missing);
    assert!(report.twins.concat().is_empty());
}

#[test]
fn a_system_folder_can_be_chosen() {
    let disk = Disk::new(&[
        ("cleanup/SYSTEM/a.jpg", "photo"),
        ("cleanup/SYSTEM/b/c.jpg", "only here"),
        ("reference/a.jpg", "photo"),
    ]);
    let report = disk.check("cleanup/SYSTEM");
    assert_eq!((report.files.len(), report.totals().missing), (2, 1));
    assert_eq!(report.system_folders, 0);
}
