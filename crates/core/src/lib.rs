//! The engine of SleekTwin. It answers one question: does every file of the Cleanup folders already
//! exist, with the same content, somewhere in the Reference folders?
//!
//! Names and folders are ignored, only the content counts. A check never changes or deletes a file. In
//! doubt (unreadable file, link, file that changes during the check), the answer is "can't tell", never
//! "safe to delete".
//!
//! Only [`copy`] and [`delete`] write. They never replace anything, and nothing is deleted for good.

mod cache;
mod compare;
mod copy;
mod delete;
mod folders;
mod identity;
mod ignore;
mod list;
mod own_trash;
mod read;
mod recycle;
mod report;
mod synced;
pub mod text;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};

pub use compare::{End, News, check, watch};
pub use copy::{CopyProgress, Listed, NotCounted, ToCopy, copy, free_space};
pub use delete::{DeleteProgress, Deleted, Deletion, NotMoved, ToDelete, delete};
pub use folders::{cache_folder, create_private, settings_folder};
pub use ignore::Rule;
pub use list::{ONLY_ONLINE, Problem, is_online_only};
pub use own_trash::{Destination, Left, OWN_TRASH, destination, left_in};
pub use recycle::{BIN, InBin, has_recycle_bin};
pub use report::{
    Answer, Copies, Doubt, FileResult, NewCopy, Removed, Report, Status, Suspect, Totals, Twin,
    Twins,
};
pub use synced::{Service, synced_by};

pub struct Options {
    /// The folders you would like to empty.
    pub cleanup: Vec<PathBuf>,
    /// The folders where the files should already be.
    pub reference: Vec<PathBuf>,
    /// What is left out, on both sides. Usually starts with [`Rule::leftovers`].
    pub ignore: Vec<Rule>,
    /// How many files are read at the same time. 1 is best for a hard disk.
    pub threads: usize,
    /// Also looks for every file that exists more than once, whatever the side. Once the other answers are
    /// given: it does not delay them.
    pub duplicates: bool,
    /// Leaves out the files whose copies are all in hidden folders. Only for `duplicates`.
    pub skip_hidden: bool,
    /// The folder of the cache, usually [`cache_folder`]. Without it, every file is read again.
    pub cache: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Listing the folders.
    Listing,
    /// Reading the start and end of the files that have the same size.
    Comparing,
    /// Reading in full the files that still look identical.
    Confirming,
}

/// Shared with the caller, which can read it to show the progress, and cancel from another thread.
#[derive(Default)]
pub struct Progress {
    phase: AtomicU8,
    cancelled: AtomicBool,
    is_answered: AtomicBool,
    pub files_found: AtomicU64,
    /// Of the current phase, like the three below.
    pub files_done: AtomicU64,
    pub files_total: AtomicU64,
    pub bytes_done: AtomicU64,
    pub bytes_total: AtomicU64,
    /// The part of `bytes_done` that did not have to be read again.
    pub bytes_cached: AtomicU64,
    /// Known once they are all compared.
    pub files_compared: AtomicU64,
}

impl Progress {
    pub fn phase(&self) -> Phase {
        match self.phase.load(Relaxed) {
            0 => Phase::Listing,
            1 => Phase::Comparing,
            _ => Phase::Confirming,
        }
    }

    /// Whether the answer of every file of Cleanup is known. The phases then start again, for the files that
    /// only have copies on their own side.
    pub fn is_answered(&self) -> bool {
        self.is_answered.load(Relaxed)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Relaxed);
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Relaxed)
    }

    pub(crate) fn stop_if_cancelled(&self) -> Result<(), Error> {
        if self.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    pub(crate) fn start(&self, phase: Phase, files: u64, bytes: u64) {
        if phase == Phase::Confirming {
            let compared = self.files_total.load(Relaxed);
            self.files_compared.store(compared, Relaxed);
        }
        self.files_done.store(0, Relaxed);
        self.bytes_done.store(0, Relaxed);
        self.bytes_cached.store(0, Relaxed);
        self.files_total.store(files, Relaxed);
        self.bytes_total.store(bytes, Relaxed);
        self.phase.store(phase as u8, Relaxed);
    }
}

#[derive(Debug)]
pub enum Error {
    /// A folder chosen by the user cannot be used, and why.
    Folder(PathBuf, String),
    Cancelled,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Folder(path, why) => write!(f, "{}: {why}", display_path(path)),
            Error::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl std::error::Error for Error {}

/// The path as the user knows it, without the `\\?\` that Windows needs for long paths.
pub fn display_path(path: &Path) -> String {
    let text = path.display().to_string();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else if let Some(local) = text.strip_prefix(r"\\?\") {
        local.to_string()
    } else {
        text
    }
}
