//! What only shows on other drives. The rest is tested next to the code, with a Recycle Bin of its own.
#![cfg(windows)]

use std::fs::{self, File, FileTimes};
use std::path::PathBuf;

use sleektwin_core::{
    DeleteProgress, Deletion, Left, NotMoved, OWN_TRASH, ToDelete, delete, left_in,
};

#[allow(dead_code)] // The other tests use the rest.
mod drives;
use drives::Card;

/// Their dates are not enough: they do not know when a program puts an old one back.
#[test]
#[ignore = "makes virtual disks, which only an administrator can do"]
fn a_copy_on_a_memory_card_is_read_again() {
    for (format, letter) in [("fat32", 'W'), ("exfat", 'X')] {
        let disk = tempfile::tempdir().unwrap();
        let card = Card::new(disk.path().join("card.vhd"), format, letter);
        let phone = disk.path().join("Phone");
        fs::create_dir(&phone).unwrap();
        let date = |path: &PathBuf| fs::metadata(path).unwrap().modified().ok();
        let files = ["same.jpg", "changed.jpg"].map(|name| {
            let (path, copy) = (
                phone.join(name),
                PathBuf::from(format!(r"{letter}:\{name}")),
            );
            fs::write(&path, "photo").unwrap();
            fs::write(&copy, "photo").unwrap();
            ToDelete {
                size: 5,
                modified: date(&path),
                copies: vec![(copy.clone(), date(&copy))],
                is_anyway: false,
                path,
            }
        });
        let (copy, modified) = &files[1].copies[0];
        fs::write(copy, "PHOTO").unwrap();
        let times = FileTimes::new().set_modified(modified.unwrap());
        File::options()
            .write(true)
            .open(copy)
            .unwrap()
            .set_times(times)
            .unwrap();
        assert_eq!(date(copy), *modified);

        let deletion = Deletion {
            files: files.to_vec(),
            folders: vec![phone],
            ..Deletion::default()
        };
        let mut said = Vec::new();
        delete(&deletion, &DeleteProgress::default(), |i, result| {
            said.push((i, result))
        });
        let why = "its copy has changed, or is not there any more";
        assert_eq!(
            said,
            [(1, Err(NotMoved::Changed(why.into()))), (0, Ok(()))],
            "{format}"
        );
        assert!(files[1].path.exists() && !files[0].path.exists());
        drop(card);
    }
}

/// As on a USB stick. Windows sees this disk as a fixed one, so the test says itself that there is no bin.
#[test]
#[ignore = "makes virtual disks, which only an administrator can do"]
fn deleted_files_stay_on_their_memory_card() {
    for (format, letter) in [("fat32", 'Q'), ("exfat", 'R')] {
        let disk = tempfile::tempdir().unwrap();
        let card = Card::new(disk.path().join("card.vhd"), format, letter);
        let drive = PathBuf::from(format!(r"{letter}:\"));
        let (phone, trash) = (drive.join("Phone"), drive.join(OWN_TRASH));
        let date = |path: &PathBuf| fs::metadata(path).unwrap().modified().ok();
        // The second time, the first files are already there.
        for time in 1..=2 {
            fs::create_dir_all(phone.join("Camera")).unwrap();
            let copy = disk.path().join("copy.jpg");
            fs::write(&copy, "photo").unwrap();
            let files = [r"Camera\a.jpg", "b.jpg"].map(|name| {
                let path = phone.join(name);
                fs::write(&path, "photo").unwrap();
                ToDelete {
                    size: 5,
                    modified: date(&path),
                    copies: vec![(copy.clone(), date(&copy))],
                    is_anyway: false,
                    path,
                }
            });
            let deletion = Deletion {
                files: files.to_vec(),
                folders: vec![phone.clone()],
                own_trash: vec![(phone.clone(), trash.clone())],
                ..Deletion::default()
            };
            let mut said = Vec::new();
            let deleted = delete(&deletion, &DeleteProgress::default(), |_, result| {
                said.push(result)
            });
            assert_eq!(said, [Ok(()), Ok(())], "{format}");
            assert_eq!(deleted.folders, std::slice::from_ref(&phone));
            let expected = Left {
                files: 2 * time,
                bytes: 10 * time,
            };
            assert_eq!(left_in(&trash), Some(expected), "{format}");
        }
        assert!(trash.join(r"Phone\Camera\a (2).jpg").exists());
        drop(card);
    }
}
