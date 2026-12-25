//! Lists the files of a folder. Nothing is left out silently: what cannot be listed or read as a file is
//! returned as a problem.

use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

use walkdir::WalkDir;

use crate::{Error, Progress};

#[derive(Debug)]
pub struct Found {
    pub path: PathBuf,
    pub size: u64,
    /// The content is not on this computer: reading it would download it.
    pub online_only: bool,
}

/// Something that could not be checked, and why.
#[derive(Clone, Debug)]
pub struct Problem {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Default)]
pub struct Listing {
    pub files: Vec<Found>,
    pub problems: Vec<Problem>,
}

pub enum Side<'a> {
    /// Everything is listed.
    Cleanup,
    /// Recycle bins and the Cleanup folders are left out.
    Reference { cleanup: &'a [PathBuf] },
}

pub fn list(folders: &[PathBuf], side: Side, progress: &Progress) -> Result<Listing, Error> {
    let mut listing = Listing::default();
    for folder in folders {
        list_one(folder, &side, progress, &mut listing)?;
    }
    Ok(listing)
}

fn list_one(
    folder: &Path,
    side: &Side,
    progress: &Progress,
    listing: &mut Listing,
) -> Result<(), Error> {
    let mut entries = WalkDir::new(folder).follow_links(false).into_iter();
    while let Some(entry) = entries.next() {
        progress.stop_if_cancelled()?;
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                let reason = match error.io_error() {
                    Some(error) => error.to_string(),
                    None => error.to_string(),
                };
                let path = error.path().unwrap_or(folder).to_path_buf();
                listing.problems.push(Problem { path, reason });
                continue;
            }
        };
        let kind = entry.file_type();
        // A folder chosen by the user is always listed, even inside a recycle bin.
        if let Side::Reference { cleanup } = side
            && entry.depth() > 0
            && (is_recycle_bin(entry.path()) || cleanup.iter().any(|c| c == entry.path()))
        {
            if kind.is_dir() {
                entries.skip_current_dir();
            }
            continue;
        }
        if kind.is_dir() {
            continue;
        }
        let problem = if kind.is_symlink() {
            "a link, which is never followed".to_string()
        } else if !kind.is_file() {
            "not a regular file".to_string()
        } else {
            match entry.metadata() {
                Ok(metadata) => {
                    progress.files_found.fetch_add(1, Relaxed);
                    listing.files.push(Found {
                        size: metadata.len(),
                        online_only: is_online_only(&metadata),
                        path: entry.into_path(),
                    });
                    continue;
                }
                Err(error) => error.to_string(),
            }
        };
        listing.problems.push(Problem {
            path: entry.into_path(),
            reason: problem,
        });
    }
    Ok(())
}

/// A copy in a recycle bin is about to disappear, so it does not count.
fn is_recycle_bin(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_ascii_lowercase();
    matches!(
        name.as_str(),
        "$recycle.bin" | "recycler" // Windows
        | "@recycle" | "#recycle" | ".recycle" // NAS
        | ".trash" | ".trashes" // Linux, macOS
    ) || name.starts_with(".trash-") // Linux, on other drives
        || name.starts_with(".trashed-") // Android, one per file
        || path.ends_with(".local/share/Trash")
}

#[cfg(windows)]
fn is_online_only(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    };
    let online = FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
        | FILE_ATTRIBUTE_RECALL_ON_OPEN;
    metadata.file_attributes() & online != 0
}

#[cfg(not(windows))]
fn is_online_only(_: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recycle_bins_are_recognized() {
        for name in [
            "$RECYCLE.BIN",
            "@Recycle",
            "#recycle",
            ".Trash-1000",
            ".trashed-1700000000-IMG_1.jpg",
            "home/me/.local/share/Trash",
        ] {
            assert!(is_recycle_bin(Path::new(name)), "{name}");
        }
        for name in ["Trash", "Recycle", "trashed.jpg", ".hidden", "share/Trash"] {
            assert!(!is_recycle_bin(Path::new(name)), "{name}");
        }
    }
}
