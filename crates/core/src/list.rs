//! Lists the files of a folder. Nothing is left out silently: what cannot be listed or read as a file is
//! returned as a problem.

use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::time::SystemTime;

use walkdir::{DirEntry, WalkDir};

use crate::own_trash::OWN_TRASH;
use crate::{Error, Progress, Rule};

#[derive(Debug)]
pub struct Found {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// The content is not on this computer: reading it would download it.
    pub online_only: bool,
    /// In a hidden folder. The one that the user chose does not count.
    pub in_hidden: bool,
}

/// Something that could not be checked, and why.
#[derive(Clone, Debug)]
pub struct Problem {
    pub path: PathBuf,
    pub reason: String,
}

/// A file left out by a rule, and which one.
pub struct Ignored {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub rule: usize,
}

#[derive(Default)]
pub struct Listing {
    pub files: Vec<Found>,
    /// Only for Cleanup.
    pub ignored: Vec<Ignored>,
    pub problems: Vec<Problem>,
    /// The folders of the system, and their rule. Nothing inside them was listed.
    pub system: Vec<(PathBuf, usize)>,
}

pub enum Side<'a> {
    /// Everything is listed, even what is ignored.
    Cleanup,
    /// Recycle bins, the Cleanup folders and what is ignored are left out.
    Reference { cleanup: &'a [PathBuf] },
}

pub fn list(
    folders: &[PathBuf],
    side: Side,
    rules: &[Rule],
    progress: &Progress,
) -> Result<Listing, Error> {
    let mut listing = Listing::default();
    for folder in folders {
        list_one(folder, &side, rules, progress, &mut listing)?;
    }
    Ok(listing)
}

fn list_one(
    folder: &Path,
    side: &Side,
    rules: &[Rule],
    progress: &Progress,
    listing: &mut Listing,
) -> Result<(), Error> {
    // The ignored folder being listed, and the rule.
    let mut inside: Option<(PathBuf, usize)> = None;
    // The hidden folder being listed.
    let mut hidden: Option<PathBuf> = None;
    let mut entries = WalkDir::new(folder).follow_links(false).into_iter();
    while let Some(entry) = entries.next() {
        progress.stop_if_cancelled()?;
        // An error may come without a path. It then counts as a problem, never as ignored.
        let path = entry.as_ref().map_or_else(|e| e.path(), |e| Some(e.path()));
        if let Some(path) = path {
            inside = inside.filter(|(folder, _)| path.starts_with(folder));
            hidden = hidden.filter(|folder| path.starts_with(folder));
        }
        let ignored_by = inside.as_ref().filter(|_| path.is_some());
        let ignored_by = ignored_by.map(|&(_, rule)| rule);
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                let reason = match error.io_error() {
                    Some(error) => error.to_string(),
                    None => error.to_string(),
                };
                let path = error.path().unwrap_or(folder).to_path_buf();
                if let Some(rule) = ignored_by {
                    listing.ignored.push(Ignored {
                        path,
                        size: 0,
                        modified: None,
                        rule,
                    });
                    continue;
                }
                listing.problems.push(Problem { path, reason });
                continue;
            }
        };
        let kind = entry.file_type();
        // A folder chosen by the user is always listed, even a recycle bin or an ignored one.
        let is_chosen = entry.depth() == 0;
        let rule = ignored_by.or_else(|| {
            let matches = |rule: &Rule| rule.matches(entry.path(), kind.is_file());
            rules.iter().position(matches).filter(|_| !is_chosen)
        });
        if let Some(rule) = rule.filter(|&rule| rules[rule].is_system()) {
            if kind.is_dir() {
                entries.skip_current_dir();
            }
            listing.system.push((entry.into_path(), rule));
            continue;
        }
        if let Side::Reference { cleanup } = side
            && !is_chosen
            && (rule.is_some()
                || is_recycle_bin(entry.path())
                || cleanup.iter().any(|c| c == entry.path()))
        {
            if kind.is_dir() {
                entries.skip_current_dir();
            }
            continue;
        }
        if kind.is_dir() {
            if hidden.is_none() && !is_chosen && is_hidden(&entry) {
                hidden = Some(entry.path().to_path_buf());
            }
            if ignored_by.is_none() {
                inside = rule.map(|rule| (entry.into_path(), rule));
            }
            continue;
        }
        if let Some(rule) = rule {
            let metadata = entry.metadata().ok();
            listing.ignored.push(Ignored {
                size: metadata.as_ref().map_or(0, |m| m.len()),
                modified: metadata.and_then(|m| m.modified().ok()),
                path: entry.into_path(),
                rule,
            });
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
                        modified: metadata.modified().ok(),
                        online_only: is_online_only(&metadata),
                        in_hidden: hidden.is_some(),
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
pub(crate) fn is_recycle_bin(path: &Path) -> bool {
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
        || name == OWN_TRASH.to_ascii_lowercase()
}

/// With a name that starts with a dot, or hidden by Windows.
fn is_hidden(folder: &DirEntry) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN;
        let attributes = folder.metadata().map_or(0, |m| m.file_attributes());
        if attributes & FILE_ATTRIBUTE_HIDDEN != 0 {
            return true;
        }
    }
    folder.file_name().to_string_lossy().starts_with('.')
}

/// The reason given for a file that is not on this computer.
pub const ONLY_ONLINE: &str = "only online, not downloaded";

/// Reading such a file would download it.
#[cfg(windows)]
pub fn is_online_only(metadata: &Metadata) -> bool {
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
pub fn is_online_only(_: &Metadata) -> bool {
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
            "Backup/SleekTwin Trash",
        ] {
            assert!(is_recycle_bin(Path::new(name)), "{name}");
        }
        for name in [
            "Trash",
            "Recycle",
            "trashed.jpg",
            ".hidden",
            "share/Trash",
            "SleekTwin",
            "Old SleekTwin Trash",
        ] {
            assert!(!is_recycle_bin(Path::new(name)), "{name}");
        }
    }
}
