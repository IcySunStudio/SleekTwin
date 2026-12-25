//! Which file is behind a path. The same file can be reached through two paths, for example a network
//! drive and a local folder: that is not a copy, and deleting one deletes both.

use std::fs::File;
use std::io;
use std::path::Path;

/// What the system says about an open file, without its content.
#[derive(Clone, Copy, Debug)]
pub struct Identity {
    pub stamp: Stamp,
    /// Missing when the drive gives none.
    id: Option<FileId>,
}

/// Changes when the content changes. The change time is kept by the drive itself, so it also moves when
/// a program restores the date of a file after editing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    modified: i64,
    changed: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileId {
    volume: u64,
    file: u128,
    /// The volume number is made up by the system, so one network folder can have several.
    virtual_volume: bool,
}

impl Identity {
    fn is_same(&self, other: &Identity) -> bool {
        let (Some(a), Some(b)) = (self.id, other.id) else {
            return false;
        };
        a.file == b.file
            && (a.volume == b.volume
                || (a.virtual_volume && b.virtual_volume && self.stamp == other.stamp))
    }
}

/// Whether two paths lead to the very same place, so that deleting one deletes the other.
///
/// Two names for one content (hard links) are not the same place: deleting one keeps the other.
pub fn is_same_place(a: (&Path, &Identity), b: (&Path, &Identity)) -> bool {
    if a.0 == b.0 {
        return true;
    }
    if !a.1.is_same(b.1) {
        return false;
    }
    let folder = |path: &Path| open_folder(path.parent()?).and_then(|f| identify(&f)).ok();
    match (folder(a.0), folder(b.0)) {
        (Some(x), Some(y)) if x.id.is_some() && y.id.is_some() => {
            x.is_same(&y) && a.0.file_name() == b.0.file_name()
        }
        // In doubt, it is not a copy.
        _ => true,
    }
}

#[cfg(unix)]
fn open_folder(path: &Path) -> io::Result<File> {
    File::open(path)
}

#[cfg(windows)]
fn open_folder(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS) // Windows needs it to open a folder.
        .open(path)
}

#[cfg(unix)]
pub fn identify(file: &File) -> io::Result<Identity> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata()?;
    let nanoseconds = |s: i64, ns: i64| s.saturating_mul(1_000_000_000).saturating_add(ns);
    let volume = metadata.dev();
    let major = ((volume >> 8) & 0xfff) | ((volume >> 32) & !0xfff);
    Ok(Identity {
        stamp: Stamp {
            size: metadata.len(),
            modified: nanoseconds(metadata.mtime(), metadata.mtime_nsec()),
            changed: nanoseconds(metadata.ctime(), metadata.ctime_nsec()),
        },
        id: (metadata.ino() != 0).then_some(FileId {
            volume,
            file: metadata.ino().into(),
            virtual_volume: major == 0,
        }),
    })
}

#[cfg(windows)]
pub fn identify(file: &File) -> io::Result<Identity> {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_BASIC_INFO, FILE_ID_INFO, FileBasicInfo, FileIdInfo,
    };
    let times: FILE_BASIC_INFO = information(file, FileBasicInfo)?;
    let id = information::<FILE_ID_INFO>(file, FileIdInfo)
        .ok()
        .map(|id| FileId {
            volume: id.VolumeSerialNumber,
            file: u128::from_le_bytes(id.FileId.Identifier),
            virtual_volume: false,
        })
        .filter(|id| id.file != 0 && id.file != u128::MAX);
    Ok(Identity {
        stamp: Stamp {
            size: file.metadata()?.len(),
            modified: times.LastWriteTime,
            changed: times.ChangeTime,
        },
        id,
    })
}

#[cfg(windows)]
#[allow(unsafe_code)] // The standard library does not give this information.
fn information<T: Default>(file: &File, class: i32) -> io::Result<T> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::GetFileInformationByHandleEx;
    let mut out = T::default();
    // SAFETY: the handle is open as long as `file`, and `out` is a plain Windows structure of the size
    // given.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            class,
            (&raw mut out).cast(),
            size_of::<T>() as u32,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(volume: u64, file: u128, virtual_volume: bool, changed: i64) -> Identity {
        Identity {
            stamp: Stamp {
                size: 10,
                modified: 1,
                changed,
            },
            id: Some(FileId {
                volume,
                file,
                virtual_volume,
            }),
        }
    }

    #[test]
    fn a_file_is_known_by_its_volume_and_number() {
        let file = identity(1, 42, false, 5);
        assert!(file.is_same(&identity(1, 42, false, 5)));
        assert!(!file.is_same(&identity(1, 43, false, 5)));
        assert!(!file.is_same(&identity(2, 42, false, 5)), "a cloned disk");
    }

    #[test]
    fn a_network_folder_mounted_twice_is_one_folder() {
        let file = identity(1, 42, true, 5);
        assert!(file.is_same(&identity(2, 42, true, 5)));
        assert!(!file.is_same(&identity(2, 42, true, 6)));
        assert!(!file.is_same(&identity(2, 42, false, 5)));
    }
}
