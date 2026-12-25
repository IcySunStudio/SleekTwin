use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::list::Problem;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// The same content is here in Reference. Both files were read in full, now or in an earlier check.
    Safe(PathBuf),
    /// Zero bytes: there is no content to lose.
    Empty,
    /// This content is nowhere in Reference.
    Missing,
    /// Reference only shows this very file, through another path. Deleting it deletes both.
    SameFile(PathBuf),
    /// It could not be compared, and why.
    CantTell(String),
}

#[derive(Clone, Debug)]
pub struct FileResult {
    pub path: PathBuf,
    pub size: u64,
    pub status: Status,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Safe,
    /// At least one file exists nowhere else.
    Keep,
    /// Nothing is known to be missing, but something could not be compared.
    CantTell,
    /// There is no file at all.
    Nothing,
}

/// A folder and everything inside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub files: usize,
    pub bytes: u64,
    /// Files that only exist here.
    pub missing: usize,
    pub cant_tell: usize,
}

impl Totals {
    fn add(&mut self, file: &FileResult) {
        self.files += 1;
        self.bytes += file.size;
        match file.status {
            Status::Safe(_) | Status::Empty => {}
            Status::Missing | Status::SameFile(_) => self.missing += 1,
            Status::CantTell(_) => self.cant_tell += 1,
        }
    }

    pub fn answer(&self) -> Answer {
        if self.missing > 0 {
            Answer::Keep
        } else if self.cant_tell > 0 {
            Answer::CantTell
        } else if self.files == 0 {
            Answer::Nothing
        } else {
            Answer::Safe
        }
    }
}

#[derive(Debug)]
pub struct Report {
    pub cleanup: Vec<PathBuf>,
    /// Everything in Cleanup, sorted by path.
    pub files: Vec<FileResult>,
    pub reference_files: usize,
    /// What could not be read in Reference. It can only make a file look missing, never safe.
    pub reference_problems: Vec<Problem>,
    /// Read during this check, on both sides.
    pub bytes_read: u64,
    /// Not read again, because the files have not changed since an earlier check.
    pub bytes_cached: u64,
    /// Why the cache could not be used. The answers are right all the same.
    pub cache_problem: Option<String>,
}

impl Report {
    pub fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        self.files.iter().for_each(|file| totals.add(file));
        totals
    }

    /// The totals of every folder of Cleanup, at every level.
    pub fn folders(&self) -> BTreeMap<&Path, Totals> {
        let mut folders: BTreeMap<&Path, Totals> = BTreeMap::new();
        for file in &self.files {
            // What could not be listed can be a folder: it counts against itself too.
            let unknown = matches!(file.status, Status::CantTell(_));
            for folder in file.path.ancestors().skip(usize::from(!unknown)) {
                folders.entry(folder).or_default().add(file);
                if self.cleanup.iter().any(|root| root == folder) {
                    break;
                }
            }
        }
        folders
    }

    /// The folders that are safe to delete, without those inside another one of the list.
    pub fn safe_folders(&self) -> Vec<(&Path, Totals)> {
        let folders = self.folders();
        let is_safe = |path: &Path| {
            folders
                .get(path)
                .is_some_and(|t| t.answer() == Answer::Safe)
        };
        let covered = |path: &Path| {
            let is_root = self.cleanup.iter().any(|root| root == path);
            !is_root && path.parent().is_some_and(is_safe)
        };
        folders
            .iter()
            .filter(|(path, _)| is_safe(path) && !covered(path))
            .map(|(path, totals)| (*path, *totals))
            .collect()
    }
}
