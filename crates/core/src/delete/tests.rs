use std::cell::RefCell;
use std::fs::FileTimes;
use std::time::Duration;

use tempfile::TempDir;

use super::*;
use crate::own_trash::OWN_TRASH;

struct Disk {
    folder: TempDir,
    bin: Bin,
    /// What the last deletion gave back.
    in_bin: RefCell<Vec<InBin>>,
}

impl Disk {
    fn new() -> Disk {
        let folder = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        let bin = Bin::at(folder.path().join("data/Trash"));
        #[cfg(windows)]
        let bin = Bin::new().unwrap();
        Disk {
            folder,
            bin,
            in_bin: RefCell::default(),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        let folder = self.folder.path().canonicalize().unwrap();
        folder.join(name.split('/').collect::<PathBuf>())
    }

    fn write(&self, name: &str, content: &str) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    /// Each file with its copies. All are written, with the same content.
    fn deletion(&self, files: &[(&str, &[&str])]) -> Deletion {
        let modified = |path: &Path| fs::metadata(path).unwrap().modified().ok();
        let files = files.iter().map(|(name, copies)| {
            let path = self.write(name, "photo");
            let copies = copies.iter().map(|copy| self.write(copy, "photo"));
            let copies: Vec<_> = copies.collect();
            ToDelete {
                modified: modified(&path),
                size: 5,
                copies: copies
                    .into_iter()
                    .map(|copy| (copy.clone(), modified(&copy)))
                    .collect(),
                is_anyway: false,
                path,
            }
        });
        let mut files: Vec<ToDelete> = files.collect();
        // A file written later can be the copy of one that comes before.
        for file in &mut files {
            file.modified = modified(&file.path);
            for (copy, date) in &mut file.copies {
                *date = modified(copy);
            }
        }
        Deletion {
            files,
            folders: vec![self.path("Phone")],
            leftovers: Rule::leftovers(),
            ..Deletion::default()
        }
    }

    /// What it says of each file, and the chosen folders that are gone.
    fn delete(&self, deletion: &Deletion) -> (Vec<Option<Result<(), String>>>, Vec<PathBuf>) {
        let progress = DeleteProgress::default();
        self.delete_until(deletion, &progress, |_| {})
    }

    fn delete_until(
        &self,
        deletion: &Deletion,
        progress: &DeleteProgress,
        mut each: impl FnMut(usize),
    ) -> (Vec<Option<Result<(), String>>>, Vec<PathBuf>) {
        let mut said = vec![None; deletion.files.len()];
        let tell = |i: usize, result: Result<(), NotMoved>| {
            assert!(said[i].is_none(), "said twice: {i}");
            said[i] = Some(result.map_err(|why| why.to_string()));
            each(i);
        };
        let deleted = Work::new(deletion, &self.bin, progress, tell).run();
        self.in_bin.replace(deleted.in_bin);
        for (file, said) in deletion.files.iter().zip(&said) {
            let is_gone = !file.path.exists();
            let is_missing = matches!(said, Some(Err(why)) if why == "it is not there any more");
            assert_eq!(
                is_gone,
                matches!(said, Some(Ok(()))) || is_missing,
                "{file:?} {said:?}"
            );
        }
        (said, deleted.folders)
    }

    /// How many times this very path went to the bin.
    #[cfg(unix)]
    fn in_bin(&self, name: &str) -> usize {
        let Ok(infos) = fs::read_dir(self.folder.path().join("data/Trash/info")) else {
            return 0;
        };
        let line = format!("Path={}", self.path(name).display());
        let texts = infos.map(|info| fs::read_to_string(info.unwrap().path()).unwrap());
        texts.filter(|text| text.lines().any(|l| l == line)).count()
    }

    #[cfg(windows)]
    fn in_bin(&self, name: &str) -> usize {
        let path = crate::display_path(&self.path(name));
        let words: Vec<u8> = path
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        let bin = PathBuf::from(format!(r"{}\$Recycle.Bin", &path[..2]));
        let users = fs::read_dir(bin).unwrap().flatten();
        let files = users
            .filter_map(|user| fs::read_dir(user.path()).ok())
            .flatten()
            .flatten();
        let infos = files.filter(|file| file.file_name().to_string_lossy().starts_with("$I"));
        let texts = infos.filter_map(|info| fs::read(info.path()).ok());
        texts
            .filter(|text| text.windows(words.len()).any(|part| part == words))
            .count()
    }
}

const GONE: Option<Result<(), String>> = Some(Ok(()));

fn stays(said: &Option<Result<(), String>>, why: &str) -> bool {
    matches!(said, Some(Err(words)) if words.contains(why))
}

#[test]
fn a_folder_goes_in_one_piece() {
    let disk = Disk::new();
    let deletion = disk.deletion(&[
        ("Phone/Camera/a.jpg", &["Photos/a.jpg"]),
        ("Phone/Camera/07/b.jpg", &["Photos/b.jpg"]),
        ("Phone/c.jpg", &["Photos/c.jpg"]),
    ]);
    disk.write("Phone/Camera/Thumbs.db", "made by Windows");
    fs::create_dir_all(disk.path("Phone/Empty/Very empty")).unwrap();
    let (said, gone) = disk.delete(&deletion);
    assert_eq!(said, [GONE, GONE, GONE]);
    assert_eq!(gone, [disk.path("Phone")]);
    assert_eq!((disk.in_bin("Phone"), disk.in_bin("Phone/c.jpg")), (1, 0));
    for name in ["a.jpg", "b.jpg", "c.jpg"] {
        assert!(disk.path("Photos").join(name).exists());
    }
}

#[test]
fn the_chosen_folder_can_stay() {
    let disk = Disk::new();
    let mut deletion = disk.deletion(&[
        ("Phone/Camera/a.jpg", &["Photos/a.jpg"]),
        ("Phone/b.jpg", &["Photos/b.jpg"]),
    ]);
    deletion.keep = vec![disk.path("Phone"), disk.path("Phone/Sorted")];
    fs::create_dir_all(disk.path("Phone/Sorted")).unwrap();
    let (said, gone) = disk.delete(&deletion);
    assert_eq!(said, [GONE, GONE]);
    assert!(gone.is_empty() && disk.path("Phone/Sorted").exists());
    assert!(!disk.path("Phone/Camera").exists());
    let count = |name| disk.in_bin(name);
    assert_eq!(
        (count("Phone/Camera"), count("Phone/b.jpg"), count("Phone")),
        (1, 1, 0)
    );
}

#[test]
fn what_is_not_known_keeps_its_folder() {
    let disk = Disk::new();
    let deletion = disk.deletion(&[
        ("Phone/Camera/a.jpg", &["Photos/a.jpg"]),
        ("Phone/Camera/07/b.jpg", &["Photos/b.jpg"]),
        ("Phone/Old/c.jpg", &["Photos/c.jpg"]),
    ]);
    // It can have appeared since the scan, or be missing in Reference.
    let new = disk.write("Phone/Camera/new.jpg", "only here");
    let (said, gone) = disk.delete(&deletion);
    assert_eq!(said, [GONE, GONE, GONE]);
    assert!(gone.is_empty() && new.exists());
    let count = |name| disk.in_bin(name);
    assert_eq!(
        (
            count("Phone/Camera/a.jpg"),
            count("Phone/Camera/07"),
            count("Phone/Old")
        ),
        (1, 1, 1)
    );
    assert_eq!(fs::read_dir(disk.path("Phone/Camera")).unwrap().count(), 1);
}

#[test]
fn it_appears_while_the_files_are_checked() {
    let disk = Disk::new();
    let deletion = disk.deletion(&[
        ("Phone/A/a.jpg", &["Photos/a.jpg"]),
        ("Phone/B/b.jpg", &["Photos/b.jpg"]),
        ("Phone/c.txt", &["Photos/c.txt"]),
    ]);
    let only_here = disk.write("Phone/only here.jpg", "only here");
    let progress = DeleteProgress::default();
    // `B` was going to go in one piece.
    let (said, _) = disk.delete_until(&deletion, &progress, |i| {
        if i == 0 {
            disk.write("Phone/B/new.jpg", "new");
        }
    });
    assert_eq!(said, [GONE, GONE, GONE]);
    assert!(only_here.exists() && disk.path("Phone/B/new.jpg").exists());
}

#[test]
fn a_file_or_a_copy_that_has_changed_stays() {
    let disk = Disk::new();
    let names = ["file", "copy", "gone", "second", "older", "good"];
    let files: Vec<_> = names
        .iter()
        .map(|n| (format!("Phone/{n}"), format!("Photos/{n}")))
        .collect();
    let copies: Vec<[&str; 1]> = files.iter().map(|(_, copy)| [copy.as_str()]).collect();
    let files: Vec<(&str, &[&str])> = files
        .iter()
        .zip(&copies)
        .map(|((file, _), copies)| (file.as_str(), &copies[..]))
        .collect();
    let mut deletion = disk.deletion(&files);
    disk.write("Phone/file", "longer than before");
    disk.write("Photos/copy", "longer than before");
    fs::remove_file(disk.path("Photos/gone")).unwrap();
    // One good copy is enough.
    fs::remove_file(disk.path("Photos/second")).unwrap();
    let other = disk.write("Photos/another one", "photo");
    let date = fs::metadata(&other).unwrap().modified().ok();
    deletion.files[3].copies.push((other, date));
    // The size is the same, only the date says it.
    let past = SystemTime::now() - Duration::from_secs(3600);
    let file = File::options()
        .write(true)
        .open(disk.path("Photos/older"))
        .unwrap();
    file.set_times(FileTimes::new().set_modified(past)).unwrap();
    drop(file);
    let (said, gone) = disk.delete(&deletion);
    assert!(stays(&said[0], "has changed since the scan"), "{said:?}");
    for i in [1, 2, 4] {
        assert!(
            stays(&said[i], "copy has changed, or is not there"),
            "{said:?}"
        );
    }
    assert_eq!((&said[3], &said[5]), (&GONE, &GONE));
    assert!(gone.is_empty());
}

#[test]
fn one_copy_always_stays() {
    let disk = Disk::new();
    let all = ["Phone/a", "Phone/b", "Phone/c"];
    let deletion = disk.deletion(&[
        (all[0], &[all[1], all[2]]),
        (all[1], &[all[0], all[2]]),
        (all[2], &[all[0], all[1]]),
    ]);
    let (said, _) = disk.delete(&deletion);
    assert!(stays(&said[0], "about to be deleted too"), "{said:?}");
    assert_eq!(said[1..], [GONE, GONE]);
    assert!(disk.path("Phone/a").exists());

    let deletion = disk.deletion(&[("Phone/alone", &[])]);
    assert!(stays(&disk.delete(&deletion).0[0], "no copy any more"));
}

#[test]
fn a_file_can_be_put_back() {
    let disk = Disk::new();
    let deletion = disk.deletion(&[
        ("Phone/a.jpg", &["Photos/a.jpg"]),
        ("Phone/B/b.jpg", &["Photos/b.jpg"]),
        ("Phone/B/Été 100%/c", &["Photos/c.jpg"]),
    ]);
    disk.write("Phone/only here.jpg", "only here");
    assert_eq!(disk.delete(&deletion).0, [GONE, GONE, GONE]);
    let in_bin = disk.in_bin.take();
    // The folder went in one piece.
    let paths: Vec<&PathBuf> = in_bin.iter().map(|item| &item.path).collect();
    let [file, folder] = ["Phone/a.jpg", "Phone/B"].map(|name| disk.path(name));
    assert_eq!(paths.len(), 2, "{paths:?}");
    assert!(paths.contains(&&file) && paths.contains(&&folder));
    assert_eq!(disk.in_bin("Phone/a.jpg") + disk.in_bin("Phone/B"), 2);
    for item in &in_bin {
        item.put_back().unwrap();
    }
    for file in &deletion.files {
        let metadata = fs::metadata(&file.path).unwrap();
        assert!(is_as_before(&metadata, file.size, file.modified));
        assert_eq!(fs::read_to_string(&file.path).unwrap(), "photo");
    }
    // The bin says nothing of them any more.
    assert_eq!(disk.in_bin("Phone/a.jpg") + disk.in_bin("Phone/B"), 0);
    let error = in_bin[0].put_back().unwrap_err().to_string();
    assert!(error.contains("not in the"), "{error}");
}

#[test]
fn nothing_is_replaced_by_what_is_put_back() {
    let disk = Disk::new();
    let deletion = disk.deletion(&[
        ("Phone/a.jpg", &["Photos/a.jpg"]),
        ("Phone/B/b.jpg", &["Photos/b.jpg"]),
    ]);
    disk.write("Phone/only here.jpg", "only here");
    assert_eq!(disk.delete(&deletion).0, [GONE, GONE]);
    let in_bin = disk.in_bin.take();
    let new = [
        disk.write("Phone/a.jpg", "new"),
        disk.write("Phone/B/new.jpg", "new"),
    ];
    for item in &in_bin {
        let error = item.put_back().unwrap_err().to_string();
        assert!(error.contains("something else has its name"), "{error}");
    }
    for new in new {
        assert_eq!(fs::read_to_string(new).unwrap(), "new");
    }
    assert_eq!(disk.in_bin("Phone/a.jpg") + disk.in_bin("Phone/B"), 2);

    // Its folder is not there any more either.
    fs::remove_dir_all(disk.path("Phone")).unwrap();
    for item in &in_bin {
        item.put_back().unwrap();
    }
    assert!(disk.path("Phone/a.jpg").exists() && disk.path("Phone/B/b.jpg").exists());
}

#[test]
fn a_file_without_a_copy_only_goes_when_the_user_knows() {
    let disk = Disk::new();
    let mut deletion = disk.deletion(&[
        ("Phone/a", &[]),
        ("Phone/b", &[]),
        ("Phone/changed", &[]),
        ("Phone/Windows/c", &[]),
    ]);
    for file in &mut deletion.files[1..] {
        file.is_anyway = true;
    }
    deletion.system = vec![Rule::path(&disk.path("Phone/Windows"))];
    disk.write("Phone/changed", "something else");
    let (said, _) = disk.delete(&deletion);
    assert!(stays(&said[0], "no copy any more"), "{said:?}");
    assert_eq!(said[1], GONE);
    assert!(stays(&said[2], "has changed since the scan"), "{said:?}");
    assert!(stays(&said[3], "in a system folder"), "{said:?}");
}

#[test]
fn a_file_that_is_gone_is_said() {
    let disk = Disk::new();
    let deletion = disk.deletion(&[("Phone/a", &["Photos/a"]), ("Phone/b", &["Photos/b"])]);
    fs::remove_file(disk.path("Phone/a")).unwrap();
    let (said, gone) = disk.delete(&deletion);
    assert!(stays(&said[0], "not there any more"), "{said:?}");
    assert_eq!((&said[1], gone.len()), (&GONE, 1));
}

#[test]
fn an_empty_file_needs_no_copy() {
    let disk = Disk::new();
    let mut deletion = disk.deletion(&[("Phone/empty.txt", &[])]);
    let path = disk.write("Phone/empty.txt", "");
    deletion.files[0].size = 0;
    deletion.files[0].modified = fs::metadata(&path).unwrap().modified().ok();
    assert_eq!(disk.delete(&deletion).0, [GONE]);
}

#[test]
fn system_folders_and_recycle_bins_stay() {
    let disk = Disk::new();
    let mut deletion = disk.deletion(&[
        ("Phone/Windows/System32/a.dll", &["Photos/a.dll"]),
        ("Phone/.Trash-1000/files/b.jpg", &["Photos/b.jpg"]),
        ("Phone/Windows.old/c.dll", &["Photos/c.dll"]),
    ]);
    deletion.system = vec![Rule::path(&disk.path("Phone/Windows"))];
    let (said, _) = disk.delete(&deletion);
    assert!(stays(&said[0], "in a system folder"), "{said:?}");
    assert!(stays(&said[1], "already in a recycle bin"), "{said:?}");
    assert_eq!(said[2], GONE);
}

#[test]
fn a_stop_leaves_the_rest() {
    let disk = Disk::new();
    let deletion = disk.deletion(&[
        ("Phone/A/a.jpg", &["Photos/a.jpg"]),
        ("Phone/B/b.jpg", &["Photos/b.jpg"]),
        ("Phone/c.jpg", &["Photos/c.jpg"]),
    ]);
    let kept = disk.write("Phone/only here.jpg", "only here");
    let progress = DeleteProgress::default();
    let (said, _) = disk.delete_until(&deletion, &progress, |_| progress.cancel());
    assert_eq!(said, [GONE, None, None]);
    assert!(kept.exists());
    assert_eq!(progress.files_done.load(Relaxed), 1);
    assert_eq!(progress.bytes_done.load(Relaxed), 5);

    // A file that was only checked.
    let deletion = disk.deletion(&[
        ("Phone/1.jpg", &["Photos/1.jpg"]),
        ("Phone/A/a.jpg", &["Photos/a.jpg"]),
    ]);
    let progress = DeleteProgress::default();
    let (said, _) = disk.delete_until(&deletion, &progress, |_| progress.cancel());
    assert_eq!(said, [None, GONE]);

    // Before anything has moved, even in the middle of a folder.
    let deletion = disk.deletion(&[("Phone/B/b.jpg", &["Photos/b.jpg"])]);
    let progress = DeleteProgress::default();
    progress.cancel();
    let (said, _) = disk.delete_until(&deletion, &progress, |_| {});
    assert_eq!(said, [None]);
}

#[test]
fn many_files_are_told_one_by_one() {
    let disk = Disk::new();
    let names: Vec<String> = (0..120).map(|i| format!("Phone/{i}.jpg")).collect();
    let files: Vec<(&str, &[&str])> = names
        .iter()
        .map(|name| (name.as_str(), &["Photos/a.jpg"][..]))
        .collect();
    let deletion = disk.deletion(&files);
    disk.write("Phone/only here.jpg", "only here");
    let (said, _) = disk.delete(&deletion);
    assert!(said.iter().all(|said| *said == GONE));
    assert_eq!(fs::read_dir(disk.path("Phone")).unwrap().count(), 1);
}

/// As on a USB stick: the files of `Phone` go to a folder next to it.
fn without_bin(disk: &Disk, mut deletion: Deletion) -> Deletion {
    deletion.own_trash = vec![(disk.path("Phone"), disk.path(OWN_TRASH))];
    deletion
}

#[test]
fn a_drive_without_a_bin_has_a_folder_instead() {
    let disk = Disk::new();
    let deletion = disk.deletion(&[
        ("Phone/Camera/a.jpg", &["Photos/a.jpg"]),
        ("Phone/Camera/07/b.jpg", &["Photos/b.jpg"]),
        ("Phone/c.jpg", &["Photos/c.jpg"]),
    ]);
    disk.write("Phone/Camera/Thumbs.db", "made by Windows");
    let (said, gone) = disk.delete(&without_bin(&disk, deletion));
    assert_eq!(said, [GONE, GONE, GONE]);
    assert_eq!(gone, [disk.path("Phone")]);
    let trash = disk.path("SleekTwin Trash/Phone");
    for name in ["Camera/a.jpg", "Camera/07/b.jpg", "c.jpg"] {
        assert_eq!(fs::read_to_string(trash.join(name)).unwrap(), "photo");
    }
    assert!(trash.join("Camera/Thumbs.db").exists());
    // It went in one piece, and not to the bin.
    assert_eq!((disk.in_bin.take().len(), disk.in_bin("Phone")), (1, 0));
}

/// Moving `Phone` out of the trash once is enough to put everything back.
#[test]
fn a_folder_joins_its_files_that_are_already_there() {
    let disk = Disk::new();
    let first = disk.deletion(&[("Phone/Camera/a.jpg", &["Photos/a.jpg"])]);
    disk.write("Phone/Camera/only here.jpg", "only here");
    assert_eq!(disk.delete(&without_bin(&disk, first)).0, [GONE]);
    fs::remove_file(disk.path("Phone/Camera/only here.jpg")).unwrap();

    let second = disk.deletion(&[
        ("Phone/Camera/a.jpg", &["Photos/a.jpg"]),
        ("Phone/Camera/b.jpg", &["Photos/b.jpg"]),
        ("Phone/Camera/07/c.jpg", &["Photos/c.jpg"]),
    ]);
    disk.write("Phone/Camera/07/Thumbs.db", "made by Windows");
    let (said, gone) = disk.delete(&without_bin(&disk, second));
    assert_eq!(said, [GONE, GONE, GONE]);
    assert_eq!(gone, [disk.path("Phone")]);
    let trash = disk.path("SleekTwin Trash/Phone/Camera");
    for name in ["a.jpg", "a (2).jpg", "b.jpg", "07/c.jpg", "07/Thumbs.db"] {
        assert!(trash.join(name).exists(), "{name}");
    }
    assert_eq!(
        fs::read_dir(disk.path("SleekTwin Trash")).unwrap().count(),
        1
    );
}

/// The same, when something in the folder has to stay.
#[test]
fn what_is_not_known_stays_out_of_the_trash() {
    let disk = Disk::new();
    let first = disk.deletion(&[("Phone/Camera/a.jpg", &["Photos/a.jpg"])]);
    let only_here = disk.write("Phone/Camera/only here.jpg", "only here");
    assert_eq!(disk.delete(&without_bin(&disk, first)).0, [GONE]);
    let second = disk.deletion(&[
        ("Phone/Camera/b.jpg", &["Photos/b.jpg"]),
        ("Phone/Camera/07/c.jpg", &["Photos/c.jpg"]),
    ]);
    let leftover = disk.write("Phone/Camera/Thumbs.db", "made by Windows");
    // It appears while the files are moved, one by one.
    let progress = DeleteProgress::default();
    let new = disk.path("Phone/Camera/07/new.jpg");
    fs::create_dir_all(disk.path("SleekTwin Trash/Phone/Camera/07")).unwrap();
    let (said, gone) = disk.delete_until(&without_bin(&disk, second), &progress, |i| {
        // `c.jpg` is the first one, and its folder is about to be tidied.
        if i == 1 {
            fs::write(&new, "new").unwrap();
        }
    });
    assert_eq!(said, [GONE, GONE]);
    assert!(gone.is_empty() && only_here.exists() && leftover.exists() && new.exists());
}

#[test]
fn files_that_go_one_by_one_can_be_stopped() {
    let disk = Disk::new();
    let names: Vec<String> = (0..120).map(|i| format!("Phone/A/{i:03}.jpg")).collect();
    let files: Vec<(&str, &[&str])> = names
        .iter()
        .map(|name| (name.as_str(), &["Photos/a.jpg"][..]))
        .collect();
    let deletion = without_bin(&disk, disk.deletion(&files));
    let leftover = disk.write("Phone/A/Thumbs.db", "made by Windows");
    // Its name is already taken there.
    fs::create_dir_all(disk.path("SleekTwin Trash/Phone/A")).unwrap();
    let progress = DeleteProgress::default();
    let (said, gone) = disk.delete_until(&deletion, &progress, |_| progress.cancel());
    let moved = said.iter().filter(|said| **said == GONE).count();
    assert_eq!((moved, gone.len()), (TOGETHER, 0));
    assert!(said[TOGETHER..].iter().all(Option::is_none) && leftover.exists());
}

#[test]
fn a_whole_drive_has_the_folder_inside() {
    let disk = Disk::new();
    let mut deletion = disk.deletion(&[
        ("Phone/Camera/a.jpg", &["Photos/a.jpg"]),
        ("Phone/b.jpg", &["Photos/b.jpg"]),
    ]);
    let trash = disk.path("Phone").join(OWN_TRASH);
    deletion.own_trash = vec![(disk.path("Phone"), trash.clone())];
    for _ in 0..2 {
        let (said, gone) = disk.delete(&deletion);
        assert_eq!(said, [GONE, GONE]);
        assert!(gone.is_empty());
        assert!(trash.join("Camera/a.jpg").exists() && trash.join("b.jpg").exists());
        assert_eq!(fs::read_dir(disk.path("Phone")).unwrap().count(), 1);
        // What is there never goes again, even when it was chosen with the rest.
        let files = [("Phone/SleekTwin Trash/b.jpg", &["Photos/b.jpg"][..])];
        let again = disk.deletion(&files);
        assert!(stays(&disk.delete(&again).0[0], "in a recycle bin"));
        deletion = Deletion {
            own_trash: deletion.own_trash,
            ..disk.deletion(&[
                ("Phone/Camera/a.jpg", &["Photos/a.jpg"]),
                ("Phone/b.jpg", &["Photos/b.jpg"]),
            ])
        };
    }
    assert!(trash.join("Camera/a (2).jpg").exists() && trash.join("b (2).jpg").exists());
}

#[test]
fn each_drive_has_its_own_way() {
    let disk = Disk::new();
    let mut deletion = disk.deletion(&[
        ("Laptop/a.jpg", &["Photos/a.jpg"]),
        ("Laptop/b.jpg", &["Photos/b.jpg"]),
        ("Phone/c.jpg", &["Photos/c.jpg"]),
        ("Phone/d.jpg", &["Photos/d.jpg"]),
    ]);
    // So that they go one by one, and all together.
    for name in ["Laptop", "Phone"] {
        disk.write(&format!("{name}/only here.jpg"), "only here");
    }
    deletion.folders.push(disk.path("Laptop"));
    let (said, _) = disk.delete(&without_bin(&disk, deletion));
    assert_eq!(said, [GONE, GONE, GONE, GONE]);
    assert_eq!(
        (disk.in_bin("Laptop/a.jpg"), disk.in_bin("Laptop/b.jpg")),
        (1, 1)
    );
    assert_eq!(
        (disk.in_bin("Phone/c.jpg"), disk.in_bin("Phone/d.jpg")),
        (0, 0)
    );
    let trash = disk.path("SleekTwin Trash");
    assert!(trash.join("Phone/c.jpg").exists() && trash.join("Phone/d.jpg").exists());
    assert!(!trash.join("Laptop").exists());
}

#[test]
fn a_file_comes_back_from_the_folder_too() {
    let disk = Disk::new();
    let deletion = disk.deletion(&[
        ("Phone/Camera/a.jpg", &["Photos/a.jpg"]),
        ("Phone/b.jpg", &["Photos/b.jpg"]),
    ]);
    disk.write("Phone/Camera/only here.jpg", "only here");
    disk.write("Phone/only here.jpg", "only here");
    let deletion = without_bin(&disk, deletion);
    assert_eq!(disk.delete(&deletion).0, [GONE, GONE]);
    let trash = disk.path("SleekTwin Trash");
    let in_bin = disk.in_bin.take();
    let new = disk.write("Phone/Camera/a.jpg", "new");
    let back = |name: &str| {
        let item = in_bin.iter().find(|item| item.path == disk.path(name));
        item.unwrap().put_back().map_err(|error| error.to_string())
    };
    assert!(
        back("Phone/Camera/a.jpg")
            .unwrap_err()
            .contains("something else has its name")
    );
    assert_eq!(fs::read_to_string(&new).unwrap(), "new");
    back("Phone/b.jpg").unwrap();
    assert!(disk.path("Phone/b.jpg").exists() && trash.join("Phone/Camera/a.jpg").exists());
    assert!(
        back("Phone/b.jpg")
            .unwrap_err()
            .contains("not in SleekTwin Trash any more")
    );
    // Nothing is left to delete by hand after the last one.
    fs::remove_file(new).unwrap();
    back("Phone/Camera/a.jpg").unwrap();
    assert!(!trash.exists());
}

#[cfg(unix)]
#[test]
fn a_link_keeps_its_folder() {
    let disk = Disk::new();
    let deletion = disk.deletion(&[
        ("Phone/A/a.jpg", &["Photos/a.jpg"]),
        ("Phone/B/b.jpg", &["Photos/b.jpg"]),
    ]);
    std::os::unix::fs::symlink(disk.path("Photos"), disk.path("Phone/A/link")).unwrap();
    // Whatever its name.
    std::os::unix::fs::symlink(disk.path("Photos"), disk.path("Phone/B/Thumbs.db")).unwrap();
    let (said, _) = disk.delete(&deletion);
    assert_eq!(said, [GONE, GONE]);
    assert!(disk.path("Phone/A/link").exists() && disk.path("Phone/B/Thumbs.db").exists());
    assert!(disk.path("Photos/a.jpg").exists() && disk.path("Photos/b.jpg").exists());
}

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::Destination;

    /// `C:\folder` seen through the network, as `\\localhost\C$\folder`.
    fn through_the_network(path: &Path) -> PathBuf {
        let path = crate::display_path(path);
        PathBuf::from(format!(r"\\localhost\{}${}", &path[..1], &path[2..]))
    }

    /// Windows would delete it for good.
    #[test]
    fn a_drive_without_a_bin_is_refused() {
        let disk = Disk::new();
        let mut deletion = disk.deletion(&[
            ("Phone/a.jpg", &["Photos/a.jpg"]),
            ("Phone/B/b.jpg", &["Photos/b.jpg"]),
        ]);
        for file in &mut deletion.files {
            file.path = through_the_network(&file.path);
            assert!(!crate::has_recycle_bin(&file.path));
        }
        deletion.folders = vec![through_the_network(&disk.path("Phone"))];
        let (said, _) = disk.delete(&deletion);
        for said in said {
            assert!(stays(&said, "no Recycle Bin"), "{said:?}");
        }
        assert!(crate::has_recycle_bin(&disk.path("Phone/a.jpg")));

        // With the folder that takes its place.
        let phone = &deletion.folders[0];
        let trash = through_the_network(&disk.path(OWN_TRASH));
        assert_eq!(
            crate::destination(phone),
            Destination::OwnTrash(trash.clone())
        );
        assert!(!trash.exists());
        deletion.own_trash = vec![(phone.clone(), trash.clone())];
        let (said, gone) = disk.delete(&deletion);
        assert_eq!((said, gone), (vec![GONE, GONE], deletion.folders.clone()));
        assert!(trash.join("Phone").join("B").join("b.jpg").exists());
        assert_eq!(disk.in_bin("Phone"), 0);
        for item in disk.in_bin.take() {
            item.put_back().unwrap();
        }
        assert!(!trash.exists() && deletion.files.iter().all(|file| file.path.exists()));
        // The whole share.
        let share = trash.ancestors().last().unwrap().to_path_buf();
        assert_ne!(crate::destination(&share), Destination::RecycleBin);
    }

    #[test]
    fn the_same_file_through_the_network_is_not_a_copy() {
        let disk = Disk::new();
        let mut deletion = disk.deletion(&[("Phone/a.jpg", &["Photos/a.jpg"])]);
        let modified = deletion.files[0].modified;
        deletion.files[0].copies = vec![(through_the_network(&disk.path("Phone/a.jpg")), modified)];
        assert!(stays(
            &disk.delete(&deletion).0[0],
            "the same file, through another path"
        ));
    }

    #[test]
    fn a_file_in_use_does_not_stop_the_others() {
        use std::os::windows::fs::OpenOptionsExt;
        let disk = Disk::new();
        let deletion = disk.deletion(&[
            ("Phone/a.jpg", &["Photos/a.jpg"]),
            ("Phone/b.jpg", &["Photos/b.jpg"]),
            ("Phone/c.jpg", &["Photos/c.jpg"]),
        ]);
        // Others can read it, but not delete it.
        const FILE_SHARE_READ: u32 = 1;
        let used = File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(disk.path("Phone/b.jpg"));
        let (said, gone) = disk.delete(&deletion);
        drop(used.unwrap());
        assert_eq!((&said[0], &said[2]), (&GONE, &GONE));
        assert!(matches!(&said[1], Some(Err(_))), "{said:?}");
        assert!(gone.is_empty());
        assert!(disk.in_bin("Phone/a.jpg") == 1 && disk.in_bin("Phone/b.jpg") == 0);
    }
}
