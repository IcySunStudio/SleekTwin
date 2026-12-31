//! Moves files of Cleanup to the Recycle Bin, or to what takes its place, once it is sure again that each one has
//! a copy that stays.
//!
//! A folder goes in one piece when nothing would be left in it, so that it can be put back in one piece.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::SystemTime;

use crate::Rule;
use crate::identity::{identify, is_same_place};
use crate::list::{ONLY_ONLINE, is_online_only, is_recycle_bin};
use crate::own_trash;
use crate::recycle::{BIN, Bin, InBin};

/// How many files are moved at once. The system is much faster that way, but cannot be stopped in between.
const TOGETHER: usize = 50;
const BUFFER: usize = 1024 * 1024;

/// A file, as it was during the check.
#[derive(Clone, Debug)]
pub struct ToDelete {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// Some of its copies, with their dates. One of them is enough. None are needed for an empty file.
    pub copies: Vec<(PathBuf, Option<SystemTime>)>,
    /// The user knows that it has no copy, and does not want to keep it.
    pub is_anyway: bool,
}

/// What goes, and what has to stay.
#[derive(Clone, Debug, Default)]
pub struct Deletion {
    pub files: Vec<ToDelete>,
    /// The chosen folders around them. Those that are inside go when nothing is left in them.
    pub folders: Vec<PathBuf>,
    /// Folders that stay even when they are empty, such as those of Reference.
    pub keep: Vec<PathBuf>,
    /// The files that go with their folder, because the system made them.
    pub leftovers: Vec<Rule>,
    /// The folders of the system and of the programs. Nothing in them ever goes.
    pub system: Vec<Rule>,
    /// For the chosen folders on a drive without a bin: where their files go, as in
    /// [`Destination::OwnTrash`](crate::Destination::OwnTrash). Without it, their files stay.
    pub own_trash: Vec<(PathBuf, PathBuf)>,
    /// Another bin than the one of the user, for the tests. Windows has no other one.
    pub bin: Option<PathBuf>,
}

/// What is not there any more.
#[derive(Debug, Default)]
pub struct Deleted {
    /// The chosen folders that are gone, with all that was inside.
    pub folders: Vec<PathBuf>,
    /// Where the rest is now, to put it back. Without those that the system says nothing of.
    pub in_bin: Vec<InBin>,
}

/// Why a file is still there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotMoved {
    /// It was removed or renamed since the check.
    Gone,
    /// The file or its copies are not as they were during the check: its answer is not certain any more.
    Changed(String),
    /// It cannot go. Its answer is still right.
    Refused(String),
}

impl fmt::Display for NotMoved {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            NotMoved::Gone => write!(f, "it is not there any more"),
            NotMoved::Changed(why) | NotMoved::Refused(why) => write!(f, "{why}"),
        }
    }
}

/// Shared with the caller, which can read it to show the progress, and cancel from another thread.
#[derive(Default)]
pub struct DeleteProgress {
    cancelled: AtomicBool,
    pub files_done: AtomicU64,
    pub bytes_done: AtomicU64,
    current: Mutex<PathBuf>,
}

impl DeleteProgress {
    pub fn cancel(&self) {
        self.cancelled.store(true, Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Relaxed)
    }

    pub fn current(&self) -> PathBuf {
        self.current
            .lock()
            .map_or_else(|_| PathBuf::new(), |path| path.clone())
    }
}

/// Moves these files away, and tells for each one whether it is gone, or why it is still
/// there. After [`DeleteProgress::cancel`], nothing is said of the files that are left.
pub fn delete(
    deletion: &Deletion,
    progress: &DeleteProgress,
    tell: impl FnMut(usize, Result<(), NotMoved>),
) -> Deleted {
    #[cfg(unix)]
    let bin = match &deletion.bin {
        Some(bin) => Ok(Bin::at(bin.clone())),
        None => Bin::new(),
    };
    #[cfg(windows)]
    let bin = Bin::new();
    match bin {
        Ok(bin) => Work::new(deletion, &bin, progress, tell).run(),
        Err(error) => {
            let mut tell = tell;
            let why = NotMoved::Refused(error.to_string());
            (0..deletion.files.len()).for_each(|i| tell(i, Err(why.clone())));
            Deleted::default()
        }
    }
}

struct Work<'a, T> {
    deletion: &'a Deletion,
    bin: &'a Bin,
    progress: &'a DeleteProgress,
    tell: T,
    /// Those that are left to move, by path.
    planned: HashSet<&'a Path>,
    keep: HashSet<&'a Path>,
    in_bin: Vec<InBin>,
    buffers: [Vec<u8>; 2],
}

/// What is moved in one piece.
enum Piece {
    /// With the files that it contains.
    Folder(PathBuf, Vec<usize>),
    File(usize),
}

impl<'a, T: FnMut(usize, Result<(), NotMoved>)> Work<'a, T> {
    fn new(
        deletion: &'a Deletion,
        bin: &'a Bin,
        progress: &'a DeleteProgress,
        tell: T,
    ) -> Work<'a, T> {
        Work {
            deletion,
            bin,
            progress,
            tell,
            planned: deletion
                .files
                .iter()
                .map(|file| file.path.as_path())
                .collect(),
            keep: deletion.keep.iter().map(PathBuf::as_path).collect(),
            in_bin: Vec::new(),
            buffers: [vec![0; BUFFER], vec![0; BUFFER]],
        }
    }

    fn run(mut self) -> Deleted {
        let mut order: Vec<usize> = (0..self.deletion.files.len()).collect();
        order.sort_by_key(|i| &self.deletion.files[*i].path);
        let mut together = Vec::new();
        for piece in self.pieces(&order) {
            if self.progress.is_cancelled() {
                break;
            }
            match piece {
                Piece::File(i) => {
                    if self.check(i) {
                        together.push(i);
                    }
                    if together.len() == TOGETHER {
                        self.move_files(&std::mem::take(&mut together));
                    }
                }
                Piece::Folder(folder, files) => self.move_folder(&folder, &files),
            }
        }
        // They were checked before the stop, and nothing was said of them yet.
        if !self.progress.is_cancelled() {
            self.move_files(&together);
        }
        let folders = self.deletion.folders.iter();
        let is_gone = |folder: &&PathBuf| {
            fs::symlink_metadata(folder).is_err_and(|error| error.kind() == ErrorKind::NotFound)
        };
        Deleted {
            folders: folders.filter(is_gone).cloned().collect(),
            in_bin: self.in_bin,
        }
    }

    /// The largest folders that would be empty, and the files that are left. The files are in order.
    fn pieces(&self, files: &[usize]) -> Vec<Piece> {
        // Only for now: something can appear in a folder later.
        let mut known = HashMap::new();
        let mut pieces = Vec::new();
        let mut left = files;
        while let Some(&first) = left.first() {
            let path = &self.deletion.files[first].path;
            let whole = self.whole_around(path, &mut known);
            let count = match &whole {
                None => 1,
                Some(folder) => {
                    let is_inside = |i: &&usize| self.deletion.files[**i].path.starts_with(folder);
                    left.iter().take_while(is_inside).count()
                }
            };
            let (inside, after) = left.split_at(count);
            pieces.push(match whole {
                None => Piece::File(first),
                Some(folder) => Piece::Folder(folder, inside.to_vec()),
            });
            left = after;
        }
        pieces
    }

    fn whole_around(&self, file: &Path, known: &mut HashMap<PathBuf, bool>) -> Option<PathBuf> {
        let folders = &self.deletion.folders;
        let chosen = folders.iter().filter(|folder| file.starts_with(folder));
        let chosen = chosen.min_by_key(|folder| folder.as_os_str().len())?;
        let around = file
            .ancestors()
            .skip(1)
            .take_while(|f| f.starts_with(chosen));
        let whole = around.take_while(|folder| self.would_be_empty(folder, known));
        whole.last().map(Path::to_path_buf)
    }

    /// Whether everything in this folder is about to go.
    fn would_be_empty(&self, folder: &Path, known: &mut HashMap<PathBuf, bool>) -> bool {
        if let Some(answer) = known.get(folder) {
            return *answer;
        }
        let answer = !self.keep.contains(folder)
            && !self
                .deletion
                .system
                .iter()
                .any(|rule| rule.matches(folder, false))
            && self.has_only_what_goes(folder, known);
        known.insert(folder.to_path_buf(), answer);
        answer
    }

    fn has_only_what_goes(&self, folder: &Path, known: &mut HashMap<PathBuf, bool>) -> bool {
        let Ok(entries) = fs::read_dir(folder) else {
            return false;
        };
        let mut inside = Vec::new();
        for entry in entries {
            let Ok((path, kind)) = entry.and_then(|e| Ok((e.path(), e.file_type()?))) else {
                return false;
            };
            // A link is neither.
            if kind.is_dir() {
                inside.push(path);
            } else if !kind.is_file() || !(self.planned.contains(&*path) || self.is_leftover(&path))
            {
                return false;
            }
        }
        inside
            .iter()
            .all(|folder| self.would_be_empty(folder, known))
    }

    fn is_leftover(&self, path: &Path) -> bool {
        self.deletion
            .leftovers
            .iter()
            .any(|rule| rule.matches(path, true))
    }

    /// Says why if it cannot go.
    fn check(&mut self, i: usize) -> bool {
        let file = &self.deletion.files[i];
        if let Ok(mut current) = self.progress.current.lock() {
            current.clone_from(&file.path);
        }
        let result = self.still_has_a_copy(file);
        if self.progress.is_cancelled() {
            return false;
        }
        match result {
            Ok(()) => true,
            Err(error) => {
                self.planned.remove(&*file.path);
                self.done(i, Err(error));
                false
            }
        }
    }

    fn done(&mut self, i: usize, result: Result<(), NotMoved>) {
        self.progress.files_done.fetch_add(1, Relaxed);
        self.progress
            .bytes_done
            .fetch_add(self.deletion.files[i].size, Relaxed);
        (self.tell)(i, result);
    }

    /// The file and one copy at least are as they were during the check.
    fn still_has_a_copy(&mut self, file: &ToDelete) -> Result<(), NotMoved> {
        let metadata = fs::symlink_metadata(&file.path).map_err(|error| match error.kind() {
            ErrorKind::NotFound => NotMoved::Gone,
            _ => NotMoved::Changed(error.to_string()),
        })?;
        if !is_as_before(&metadata, file.size, file.modified) {
            return Err(NotMoved::Changed("it has changed since the scan".into()));
        }
        let is_system = |folder: &Path| {
            let mut rules = self.deletion.system.iter();
            rules.any(|rule| rule.matches(folder, false))
        };
        if file.path.ancestors().skip(1).any(is_system) {
            return Err(NotMoved::Refused("it is in a system folder".into()));
        }
        if file.path.ancestors().skip(1).any(is_recycle_bin) {
            return Err(NotMoved::Refused("it is already in a recycle bin".into()));
        }
        // Windows would remove it from this computer without the bin, and warn that it is for good.
        if is_online_only(&metadata) {
            let why = format!("it is only online, so the {BIN} cannot keep it");
            return Err(NotMoved::Refused(why));
        }
        if file.size == 0 || file.is_anyway {
            return Ok(());
        }
        let mut why = "it has no copy any more".to_string();
        for (copy, modified) in &file.copies {
            match self.is_a_copy(file, copy, *modified) {
                Ok(()) => return Ok(()),
                Err(error) => why = error.to_string(),
            }
            if self.progress.is_cancelled() {
                break;
            }
        }
        Err(NotMoved::Changed(why))
    }

    fn is_a_copy(
        &mut self,
        file: &ToDelete,
        copy: &Path,
        modified: Option<SystemTime>,
    ) -> io::Result<()> {
        let changed = || io::Error::other("its copy has changed, or is not there any more");
        // It has to be one that stays.
        if self.planned.contains(copy) {
            return Err(io::Error::other("its copy is about to be deleted too"));
        }
        let metadata = fs::symlink_metadata(copy).map_err(|_| changed())?;
        if !is_as_before(&metadata, file.size, modified) {
            return Err(changed());
        }
        if is_online_only(&metadata) {
            return Err(io::Error::other(format!("its copy is {ONLY_ONLINE}")));
        }
        let (ours, theirs) = (File::open(&file.path)?, File::open(copy)?);
        let identities = (identify(&ours)?, identify(&theirs)?);
        if is_same_place((&file.path, &identities.0), (copy, &identities.1)) {
            return Err(io::Error::other(
                "its copy is the same file, through another path",
            ));
        }
        // Their dates are not enough: they can stay the same after a change.
        if (has_rough_dates(&ours) || has_rough_dates(&theirs))
            && !self.has_same_content(ours, theirs)?
        {
            return Err(changed());
        }
        Ok(())
    }

    fn has_same_content(&mut self, mut a: File, mut b: File) -> io::Result<bool> {
        let [ours, theirs] = &mut self.buffers;
        loop {
            if self.progress.is_cancelled() {
                return Ok(false);
            }
            let n = read_all(&mut a, ours)?;
            if read_all(&mut b, theirs)? != n || ours[..n] != theirs[..n] {
                return Ok(false);
            }
            if n < ours.len() {
                return Ok(true);
            }
        }
    }

    /// The folder that takes the place of the bin for this path, if its drive has none.
    fn own_trash(&self, path: &Path) -> Option<&'a Path> {
        let mut folders = self.deletion.own_trash.iter();
        let (_, trash) = folders.find(|(folder, _)| path.starts_with(folder))?;
        Some(trash)
    }

    /// Moves each of them, or says why it is still there.
    fn take(&mut self, paths: &[PathBuf]) -> Vec<io::Result<()>> {
        let own: Vec<_> = paths.iter().map(|path| self.own_trash(path)).collect();
        let others = paths.iter().zip(&own).filter(|(_, own)| own.is_none());
        let others: Vec<PathBuf> = others.map(|(path, _)| path.clone()).collect();
        let mut others = match others.is_empty() {
            true => Vec::new(),
            false => self.bin.take(&others),
        }
        .into_iter();
        let mut results = Vec::with_capacity(paths.len());
        for (path, own) in paths.iter().zip(own) {
            let place = match own {
                Some(trash) => own_trash::take(trash, path).map(Some),
                None => others.next().unwrap_or(Ok(None)),
            };
            results.push(place.map(|place| {
                self.in_bin.extend(place.map(|place| InBin {
                    path: path.clone(),
                    place,
                    own_trash: own.map(Path::to_path_buf),
                }));
            }));
        }
        results
    }

    fn move_files(&mut self, files: &[usize]) {
        let paths: Vec<PathBuf> = files
            .iter()
            .map(|i| self.deletion.files[*i].path.clone())
            .collect();
        let results = self.take(&paths);
        for ((&i, path), result) in files.iter().zip(&paths).zip(results) {
            self.planned.remove(path.as_path());
            self.done(
                i,
                result.map_err(|error| NotMoved::Refused(error.to_string())),
            );
        }
    }

    fn move_folder(&mut self, folder: &Path, files: &[usize]) {
        let mut good = Vec::new();
        for &i in files {
            if self.progress.is_cancelled() {
                return;
            }
            if self.check(i) {
                good.push(i);
            }
        }
        if self.progress.is_cancelled() {
            return;
        }
        // The folder may have to stay now, because of one of its files or of something new.
        for piece in self.pieces(&good) {
            if self.progress.is_cancelled() {
                break;
            }
            match piece {
                Piece::File(i) => self.move_files(&[i]),
                Piece::Folder(folder, files) => {
                    let result = self.take(std::slice::from_ref(&folder)).pop();
                    if let Some(Ok(())) = result {
                        for i in files {
                            self.planned.remove(&*self.deletion.files[i].path);
                            self.done(i, Ok(()));
                        }
                    } else {
                        // One of its files may be in use. The others can still go. Or the folder that takes the
                        // place of the bin has already some of its files, and gets the others.
                        for files in files.chunks(TOGETHER) {
                            if self.progress.is_cancelled() {
                                break;
                            }
                            self.move_files(files);
                        }
                        let trash = self.own_trash(&folder);
                        if let Some(trash) = trash.filter(|_| !self.progress.is_cancelled()) {
                            self.move_leftovers(&folder, trash);
                        }
                    }
                }
            }
        }
        self.tidy(folder);
    }

    /// Once the files of a folder have gone one by one. Nothing happens when something else is left in it.
    fn move_leftovers(&mut self, folder: &Path, trash: &Path) {
        if !self.would_be_empty(folder, &mut HashMap::new()) {
            return;
        }
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                self.move_leftovers(&path, trash);
            } else if self.is_leftover(&path) {
                // It has no content to lose: if it stays, its folder does too, and that is all.
                let _ = own_trash::take(trash, &path);
            }
        }
    }

    /// Removes the folders that are empty after all. Only possible for an empty one, so nothing can be lost.
    fn tidy(&self, folder: &Path) {
        if self.keep.contains(folder) {
            return;
        }
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        let entries = entries.flatten();
        let folders = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
        folders.for_each(|inside| self.tidy(&inside.path()));
        let _ = fs::remove_dir(folder);
    }
}

fn is_as_before(metadata: &fs::Metadata, size: u64, modified: Option<SystemTime>) -> bool {
    metadata.is_file() && metadata.len() == size && metadata.modified().ok() == modified
}

fn read_all(file: &mut File, buffer: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buffer.len() {
        match file.read(&mut buffer[n..]) {
            Ok(0) => break,
            Ok(more) => n += more,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(n)
}

/// Memory cards and USB sticks count their dates in steps of two seconds, and do not know when a program puts
/// an old date back.
#[cfg(unix)]
fn has_rough_dates(file: &File) -> bool {
    const FAT: u64 = 0x4d44;
    const EXFAT: u64 = 0x2011_bab0;
    // In doubt, the files are read again.
    rustix::fs::fstatfs(file).map_or(true, |drive| [FAT, EXFAT].contains(&(drive.f_type as u64)))
}

#[cfg(windows)]
#[allow(unsafe_code)] // The standard library does not give this information.
fn has_rough_dates(file: &File) -> bool {
    use std::os::windows::io::AsRawHandle;
    use std::ptr::null_mut;
    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationByHandleW;
    let mut format = [0_u16; 64];
    // SAFETY: the file is open, and the text has the size that is given. The rest is not asked for.
    let ok = unsafe {
        GetVolumeInformationByHandleW(
            file.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            format.as_mut_ptr(),
            format.len() as u32,
        )
    };
    // FAT, FAT32 and exFAT. In doubt, the files are read again.
    let end = format.iter().position(|c| *c == 0).unwrap_or_default();
    ok == 0
        || String::from_utf16_lossy(&format[..end])
            .to_ascii_uppercase()
            .contains("FAT")
}

#[cfg(test)]
mod tests;
