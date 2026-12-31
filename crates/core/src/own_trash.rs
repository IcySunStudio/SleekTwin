//! What takes the place of the Recycle Bin on a drive that has none, such as a USB stick: a folder next to the
//! one that the user empties. Its files keep their subfolders, so that moving them out puts them back.
//!
//! The space is only freed once the user deletes this folder.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::Rule;
use crate::copy::numbered;
use crate::recycle::{has_recycle_bin, rename_without_replacing};

/// Its name, which is always the same: this is how a scan knows it.
pub const OWN_TRASH: &str = "SleekTwin Trash";

/// Where the files of a folder go when the user deletes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    RecycleBin,
    /// The folder of SleekTwin. It is only made when something goes there.
    OwnTrash(PathBuf),
    /// Nothing can be written there.
    Nowhere,
}

/// Asks the drive, so it can take some time. The path has to be the real one.
pub fn destination(folder: &Path) -> Destination {
    if has_recycle_bin(&folder.join("file")) {
        return Destination::RecycleBin;
    }
    let beside = folder.parent().filter(|p| is_same_drive(p, folder));
    trash_for(folder, beside, can_write).map_or(Destination::Nowhere, Destination::OwnTrash)
}

/// Next to the folder, so that the folder itself can go too. Inside for a whole drive, or when the folder around
/// belongs to someone else.
///
/// Never at the root of the drive: on Linux, a drive has no bin precisely when its root cannot be written.
fn trash_for(
    folder: &Path,
    beside: Option<&Path>,
    can_write: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let around = beside.into_iter().chain([folder]);
    let mut places = around.map(|around| (around, around.join(OWN_TRASH)));
    let place = places.find(|(around, trash)| match fs::symlink_metadata(trash) {
        // A link could lead anywhere.
        Ok(metadata) => metadata.is_dir() && can_write(trash),
        Err(error) => error.kind() == ErrorKind::NotFound && can_write(around),
    });
    place.map(|(_, trash)| trash)
}

/// What is left to delete by hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Left {
    /// Without those of the system, such as `Thumbs.db`: they are not in the numbers of the deletion either.
    pub files: u64,
    pub bytes: u64,
}

/// Counts what is in this folder. Nothing when it is not there any more.
pub fn left_in(trash: &Path) -> Option<Left> {
    fs::symlink_metadata(trash).ok().filter(|m| m.is_dir())?;
    let mut left = Left::default();
    let leftovers = Rule::leftovers();
    for entry in WalkDir::new(trash).into_iter().flatten() {
        if !entry.file_type().is_dir() {
            let is_leftover = leftovers
                .iter()
                .any(|rule| rule.matches(entry.path(), true));
            left.files += u64::from(!is_leftover);
            left.bytes += entry.metadata().map_or(0, |m| m.len());
        }
    }
    Some(left)
}

/// Moves a file or a folder there, and gives back where it is now. A folder is refused when there is already one
/// with its name.
pub(crate) fn take(trash: &Path, path: &Path) -> io::Result<PathBuf> {
    let elsewhere = || io::Error::other("it is not in the folder that was chosen");
    let around = trash.parent().ok_or_else(elsewhere)?;
    let inside = path.strip_prefix(around).map_err(|_| elsewhere())?;
    let is_folder = fs::symlink_metadata(path)?.is_dir();
    // There is no name for the folder around the trash itself.
    let name = inside.file_name().ok_or_else(elsewhere)?;
    let folder = &trash.join(inside.parent().unwrap_or(Path::new("")));
    make_folder(trash, folder)?;
    let mut result = Err(ErrorKind::AlreadyExists.into());
    for n in 1..100_000 {
        let place = folder.join(numbered(name, n));
        result = rename_without_replacing(path, &place).map(|()| place);
        let is_taken = matches!(&result, Err(error) if error.kind() == ErrorKind::AlreadyExists);
        if is_folder || !is_taken {
            break;
        }
    }
    if result.is_err() {
        remove_empty(folder, trash);
    }
    result.map_err(|error| match error.kind() {
        ErrorKind::CrossesDevices => {
            io::Error::other(format!("it is on another drive than {OWN_TRASH}"))
        }
        _ => error,
    })
}

fn make_folder(trash: &Path, folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        // Nobody else may see what is in there.
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    if fs::symlink_metadata(trash).is_ok_and(|m| !m.is_dir()) {
        return Err(io::Error::other(format!(
            "something else is named {OWN_TRASH} there"
        )));
    }
    builder.create(folder)
}

/// Removes this folder and those around it, as long as they are empty. The trash too: nothing is left to delete.
pub(crate) fn remove_empty(folder: &Path, trash: &Path) {
    let folders = folder.ancestors().take_while(|f| f.starts_with(trash));
    for folder in folders {
        // Only possible for an empty one, so nothing can be lost.
        if fs::remove_dir(folder).is_err() {
            break;
        }
    }
}

#[cfg(unix)]
fn is_same_drive(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let drive = |path: &Path| fs::metadata(path).map(|m| m.dev()).ok();
    drive(a).is_some_and(|a| drive(b) == Some(a))
}

#[cfg(windows)]
use crate::recycle::is_same_drive;

#[cfg(unix)]
fn can_write(folder: &Path) -> bool {
    use rustix::fs::{Access, access};
    access(folder, Access::WRITE_OK | Access::EXEC_OK).is_ok()
}

/// Asks for the right to add a folder there, without adding any.
#[cfg(windows)]
fn can_write(folder: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ADD_SUBDIRECTORY, FILE_FLAG_BACKUP_SEMANTICS,
    };
    let folder = fs::OpenOptions::new()
        .access_mode(FILE_ADD_SUBDIRECTORY)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS) // Windows needs it to open a folder.
        .open(folder);
    folder.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Disk(tempfile::TempDir);

    impl Disk {
        fn new() -> Disk {
            Disk(tempfile::tempdir().unwrap())
        }

        fn path(&self, name: &str) -> PathBuf {
            let folder = self.0.path().canonicalize().unwrap();
            folder.join(name.split('/').collect::<PathBuf>())
        }

        fn write(&self, name: &str, content: &str) -> PathBuf {
            let path = self.path(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, content).unwrap();
            path
        }

        fn read(&self, name: &str) -> String {
            fs::read_to_string(self.path(name)).unwrap()
        }
    }

    #[test]
    fn it_is_next_to_the_folder_when_possible() {
        let disk = Disk::new();
        disk.write("Backup/Phone/a.jpg", "photo");
        let (around, phone) = (disk.path("Backup"), disk.path("Backup/Phone"));
        let (beside, inside) = (around.join(OWN_TRASH), phone.join(OWN_TRASH));
        let find = |beside, can_write: &dyn Fn(&Path) -> bool| trash_for(&phone, beside, can_write);
        assert_eq!(find(Some(&around), &|_| true), Some(beside.clone()));
        // A whole drive.
        assert_eq!(find(None, &|_| true), Some(inside.clone()));
        // The folder around belongs to someone else.
        assert_eq!(find(Some(&around), &|p| p == phone), Some(inside.clone()));
        assert_eq!(find(Some(&around), &|_| false), None);
        // Looking does not make it.
        assert!(!beside.exists() && !inside.exists());

        // The one that is already there may belong to someone else too.
        fs::create_dir(&beside).unwrap();
        assert_eq!(find(Some(&around), &|_| true), Some(beside.clone()));
        assert_eq!(find(Some(&around), &|p| p != beside), Some(inside.clone()));
        fs::remove_dir(&beside).unwrap();
        fs::write(&beside, "a file with this name").unwrap();
        assert_eq!(find(Some(&around), &|_| true), Some(inside));
    }

    #[test]
    fn this_computer_can_be_written() {
        let disk = Disk::new();
        let file = disk.write("Phone/a.jpg", "photo");
        assert!(can_write(&disk.path("Phone")) && !can_write(&disk.path("Not there")));
        assert!(is_same_drive(&disk.path("Phone"), &disk.path("")));
        assert!(file.exists());
    }

    #[test]
    fn the_files_keep_their_subfolders() {
        let disk = Disk::new();
        let trash = disk.path(OWN_TRASH);
        let file = disk.write("Phone/Camera/a.jpg", "photo");
        let folder = disk.write("Phone/Ski/b.jpg", "ski");
        let folder = folder.parent().unwrap();
        let place = take(&trash, &file).unwrap();
        assert_eq!(place, disk.path("SleekTwin Trash/Phone/Camera/a.jpg"));
        assert_eq!(fs::read_to_string(&place).unwrap(), "photo");
        take(&trash, folder).unwrap();
        assert_eq!(disk.read("SleekTwin Trash/Phone/Ski/b.jpg"), "ski");
        assert!(!file.exists() && !folder.exists());
        assert_eq!(left_in(&trash), Some(Left { files: 2, bytes: 8 }));
        // It takes some space, but the user has never heard of it.
        disk.write("SleekTwin Trash/Phone/Ski/Thumbs.db", "12");
        let left = left_in(&trash).unwrap();
        assert_eq!((left.files, left.bytes), (2, 10));
        assert_eq!(left_in(&disk.path("Not there")), None);
    }

    #[test]
    fn nothing_is_replaced_there() {
        let disk = Disk::new();
        let trash = disk.path(OWN_TRASH);
        for content in ["first", "second"] {
            take(&trash, &disk.write("Phone/Camera/a.jpg", content)).unwrap();
        }
        assert_eq!(disk.read("SleekTwin Trash/Phone/Camera/a.jpg"), "first");
        assert_eq!(
            disk.read("SleekTwin Trash/Phone/Camera/a (2).jpg"),
            "second"
        );
        // The files of a folder that is already there have to go one by one.
        let third = disk.write("Phone/Camera/c.jpg", "third");
        let error = take(&trash, third.parent().unwrap()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::AlreadyExists);
        assert!(third.exists());
    }

    #[test]
    fn what_cannot_be_moved_leaves_nothing_there() {
        let disk = Disk::new();
        let trash = disk.path(OWN_TRASH);
        let gone = take(&trash, &disk.path("Phone/a.jpg")).unwrap_err();
        assert_eq!(gone.kind(), ErrorKind::NotFound);
        assert!(!trash.exists());
        let elsewhere = tempfile::tempdir().unwrap();
        assert!(take(&trash, elsewhere.path()).is_err() && !trash.exists());
        assert!(take(&trash, &disk.path("")).is_err() && !trash.exists());

        let file = disk.write("Phone/a.jpg", "photo");
        fs::write(&trash, "a file with this name").unwrap();
        let error = take(&trash, &file).unwrap_err().to_string();
        assert!(error.contains("something else is named"), "{error}");
        assert!(file.exists());
    }

    #[cfg(unix)]
    #[test]
    fn nobody_else_can_look_there() {
        use std::os::unix::fs::PermissionsExt;
        let disk = Disk::new();
        let trash = disk.path(OWN_TRASH);
        take(&trash, &disk.write("Phone/a.jpg", "photo")).unwrap();
        let mode = fs::metadata(&trash).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_has_to_stay_leaves_no_empty_folder() {
        use std::os::unix::fs::PermissionsExt;
        let disk = Disk::new();
        let trash = disk.path(OWN_TRASH);
        let file = disk.write("Phone/Camera/a.jpg", "photo");
        let folder = file.parent().unwrap();
        fs::set_permissions(folder, fs::Permissions::from_mode(0o555)).unwrap();
        // The administrator can do anything.
        if !can_write(folder) {
            let error = take(&trash, &file).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::PermissionDenied);
            assert!(file.exists() && !trash.exists());
        }
        fs::set_permissions(folder, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Following it would move the files to another place than the one shown.
    #[cfg(unix)]
    #[test]
    fn a_link_with_this_name_is_not_used() {
        let disk = Disk::new();
        let trash = disk.path(OWN_TRASH);
        let file = disk.write("Phone/a.jpg", "photo");
        fs::create_dir(disk.path("Photos")).unwrap();
        std::os::unix::fs::symlink(disk.path("Photos"), &trash).unwrap();
        assert!(take(&trash, &file).is_err() && file.exists());
        let phone = disk.path("Phone");
        let place = trash_for(&phone, Some(&disk.path("")), |_| true);
        assert_eq!(place, Some(phone.join(OWN_TRASH)));
        assert_eq!(left_in(&trash), None);
    }
}
