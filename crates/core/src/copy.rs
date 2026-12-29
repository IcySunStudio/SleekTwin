//! Copies the missing files, usually to Reference.
//!
//! The user will then delete the originals, so a copy only counts once it was read again and is identical.
//! Nothing is ever replaced, and a file that is not complete never has the name of the original.
//!
//! The user copies wherever they want. [`Listed`] says whether a check will find the copy there.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, FileTimes, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, SystemTime};

use crate::Rule;
use crate::identity::identify;
use crate::list::{ONLY_ONLINE, is_online_only, is_recycle_bin};
use crate::read::Hash;

const BUFFER: usize = 1024 * 1024;
/// How much is written before waiting for the drive. Otherwise a slow one would have gigabytes left to write
/// when everything looks written, and it would be too late to stop.
const WAIT_EVERY: u64 = 32 * 1024 * 1024;
/// To read a file without the memory of the system, Windows wants everything to be a multiple of this.
const BLOCK: usize = 4096;

/// A file, as it was during the check.
#[derive(Clone, Debug)]
pub struct ToCopy {
    pub from: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// If this name is already taken, the copy gets a number.
    pub to: PathBuf,
}

/// Shared with the caller, which can read it to show the progress, and cancel from another thread.
#[derive(Default)]
pub struct CopyProgress {
    cancelled: AtomicBool,
    pub files_done: AtomicU64,
    /// What was written, then what was read again. At the end, this is twice the size of the files.
    pub bytes_done: AtomicU64,
}

impl CopyProgress {
    pub fn cancel(&self) {
        self.cancelled.store(true, Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Relaxed)
    }
}

/// Why a check does not count a file as a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotCounted {
    /// It is not in a Reference folder.
    Outside,
    /// It is in a Cleanup folder.
    InCleanup,
    InRecycleBin,
    Ignored,
}

/// Which files a check lists in Reference.
pub struct Listed {
    cleanup: Vec<PathBuf>,
    reference: Vec<PathBuf>,
    rules: Vec<Rule>,
}

impl Listed {
    /// The folders are the real ones, as in a report.
    pub fn new(cleanup: &[PathBuf], reference: &[PathBuf], rules: &[Rule]) -> Listed {
        Listed {
            cleanup: cleanup.to_vec(),
            reference: reference.to_vec(),
            rules: rules.iter().map(Rule::resolved).collect(),
        }
    }

    /// The path has to be the real one: a link can lead somewhere else.
    pub fn why_not(&self, path: &Path, is_file: bool) -> Option<NotCounted> {
        // The largest one, as a check does when one is inside another.
        let around = self.reference.iter().filter(|r| path.starts_with(r));
        let Some(chosen) = around.min_by_key(|folder| folder.as_os_str().len()) else {
            return Some(if path.ancestors().any(is_recycle_bin) {
                NotCounted::InRecycleBin
            } else if self.cleanup.iter().any(|folder| path.starts_with(folder)) {
                NotCounted::InCleanup
            } else {
                NotCounted::Outside
            });
        };
        // A folder chosen by the user is always listed.
        for part in path.ancestors().take_while(|part| part != chosen) {
            if self.cleanup.iter().any(|folder| folder == part) {
                return Some(NotCounted::InCleanup);
            }
            if is_recycle_bin(part) {
                return Some(NotCounted::InRecycleBin);
            }
            let is_file = is_file && part == path;
            if self.rules.iter().any(|rule| rule.matches(part, is_file)) {
                return Some(NotCounted::Ignored);
            }
        }
        None
    }
}

/// Copies these files, one after the other, and tells the real path of each copy, or why there is none.
/// After [`CopyProgress::cancel`], nothing is said of the files that are left.
pub fn copy(
    files: &[ToCopy],
    progress: &CopyProgress,
    mut tell: impl FnMut(usize, Result<PathBuf, String>),
) {
    let mut buffer = Buffer::new();
    let mut before = 0;
    let mut is_full = None;
    for (i, file) in files.iter().enumerate() {
        let result = match &is_full {
            Some(why) => Err(String::clone(why)),
            None => {
                let copied = copy_one(file, &mut buffer, before, progress);
                if copied.is_err() && progress.is_cancelled() {
                    return;
                }
                copied.map_err(|error| {
                    let why = error.to_string();
                    if let ErrorKind::StorageFull | ErrorKind::QuotaExceeded = error.kind() {
                        // The next ones would only take time to say the same thing.
                        is_full = Some(why.clone());
                    }
                    why
                })
            }
        };
        before += 2 * file.size;
        progress.bytes_done.store(before, Relaxed);
        progress.files_done.fetch_add(1, Relaxed);
        tell(i, result);
    }
}

fn copy_one(
    file: &ToCopy,
    buffer: &mut Buffer,
    before: u64,
    progress: &CopyProgress,
) -> io::Result<PathBuf> {
    if progress.is_cancelled() {
        return Err(cancelled());
    }
    let (Some(folder), Some(name)) = (file.to.parent(), file.to.file_name()) else {
        return Err(io::Error::other("it has no name"));
    };

    let metadata = fs::symlink_metadata(&file.from)?;
    if !metadata.is_file() {
        return Err(io::Error::other("not a regular file any more"));
    }
    if is_online_only(&metadata) {
        return Err(io::Error::other(ONLY_ONLINE));
    }
    if metadata.len() != file.size || metadata.modified().ok() != file.modified {
        return Err(io::Error::other("it has changed since the scan"));
    }
    let mut source = File::open(&file.from)?;
    let stamp = identify(&source)?.stamp;

    fs::create_dir_all(folder)?;
    // A link on the way can lead somewhere else, where a check does not look: the caller has to know.
    let folder = folder.canonicalize()?;

    let (part, mut copy) = Part::new(&folder)?;
    let hash = write(&mut source, &mut copy, file.size, buffer, |bytes| {
        progress.bytes_done.store(before + bytes, Relaxed);
        progress.is_cancelled()
    })?;
    // The date is worth keeping, but some drives do not accept it.
    let _ = copy.set_times(times(&metadata));
    copy.sync_all()?;
    drop(copy);
    if identify(&source)?.stamp != stamp {
        return Err(io::Error::other("it has changed during the copy"));
    }
    part.compare(file.size, hash, buffer, |bytes| {
        progress
            .bytes_done
            .store(before + file.size + bytes, Relaxed);
        progress.is_cancelled()
    })?;
    part.give_name(&folder, name)
}

fn cancelled() -> io::Error {
    io::Error::other("cancelled")
}

/// A copy that is not finished. Without a final name, it goes away.
struct Part {
    path: PathBuf,
}

impl Part {
    fn new(folder: &Path) -> io::Result<(Part, File)> {
        let mut n = 1;
        loop {
            // The name of the photo would look like a finished copy after a power cut.
            let name = format!("sleektwin-copy-{}-{n}.part", std::process::id());
            let path = folder.join(name);
            match create_new(&path) {
                Ok(file) => return Ok((Part { path }, file)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists && n < 1000 => n += 1,
                Err(error) => return Err(error),
            }
        }
    }

    /// An error if it is not identical to the original.
    fn compare(
        &self,
        size: u64,
        original: Hash,
        buffer: &mut Buffer,
        is_stopped: impl FnMut(u64) -> bool,
    ) -> io::Result<()> {
        if read_again(&self.path, size, buffer, is_stopped)? != original {
            return Err(io::Error::other("the copy was not identical"));
        }
        Ok(())
    }

    /// Gives it the first name that is free, and says which one.
    fn give_name(self, folder: &Path, name: &OsStr) -> io::Result<PathBuf> {
        for n in 1..10_000 {
            let path = folder.join(numbered(name, n));
            // Renaming alone would replace a file that has this name. Creating it first never does.
            match create_new(&path) {
                Ok(_) => {}
                // When a folder has this name, Windows only says that the access is denied.
                Err(_) if fs::symlink_metadata(&path).is_ok() => continue,
                Err(error) => return Err(error),
            }
            if let Err(error) = rename(&self.path, &path) {
                // Only the empty file that was just made.
                if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() == 0) {
                    let _ = fs::remove_file(&path);
                }
                return Err(error);
            }
            return Ok(path);
        }
        Err(io::Error::other("too many files have this name"))
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        // Once it has its name, there is nothing here any more.
        let _ = fs::remove_file(&self.path);
    }
}

fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            // An antivirus can hold a new file for a moment: access denied, or already in use.
            Err(error)
                if cfg!(windows)
                    && [Some(5), Some(32)].contains(&error.raw_os_error())
                    && tries < 20 =>
            {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

fn create_new(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// `a.jpg`, then `a (2).jpg`.
pub(crate) fn numbered(name: &OsStr, n: u32) -> OsString {
    if n == 1 {
        return name.to_os_string();
    }
    let name = Path::new(name);
    let mut numbered = name.file_stem().unwrap_or_default().to_os_string();
    numbered.push(format!(" ({n})"));
    if let Some(extension) = name.extension() {
        numbered.push(".");
        numbered.push(extension);
    }
    numbered
}

fn times(metadata: &fs::Metadata) -> FileTimes {
    let mut times = FileTimes::new();
    if let Ok(modified) = metadata.modified() {
        times = times.set_modified(modified);
    }
    #[cfg(windows)]
    if let Ok(created) = metadata.created() {
        use std::os::windows::fs::FileTimesExt;
        times = times.set_created(created);
    }
    times
}

/// Room for a part of a file, at an address that is a multiple of [`BLOCK`].
struct Buffer {
    bytes: Vec<u8>,
    start: usize,
}

impl Buffer {
    fn new() -> Buffer {
        let bytes = vec![0; BUFFER + BLOCK];
        let start = bytes.as_ptr().align_offset(BLOCK).min(BLOCK);
        Buffer { bytes, start }
    }

    fn get(&mut self) -> &mut [u8] {
        &mut self.bytes[self.start..self.start + BUFFER]
    }
}

/// Reads a file of this size, and gives each part of it to `each`. `is_stopped` gets how much was read.
fn read(
    file: &mut File,
    size: u64,
    buffer: &mut Buffer,
    mut is_stopped: impl FnMut(u64) -> bool,
    mut each: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<Hash> {
    let mut hasher = blake3::Hasher::new();
    let mut done = 0;
    // Not until there is nothing left to read: Windows refuses to read at the end of some files.
    while done < size {
        if is_stopped(done) {
            return Err(cancelled());
        }
        let buffer = buffer.get();
        let n = match file.read(buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        hasher.update(&buffer[..n]);
        each(&buffer[..n])?;
        done += n as u64;
    }
    is_stopped(done);
    if done != size {
        return Err(io::Error::other("its size has changed"));
    }
    Ok(*hasher.finalize().as_bytes())
}

fn write(
    source: &mut File,
    copy: &mut File,
    size: u64,
    buffer: &mut Buffer,
    is_stopped: impl FnMut(u64) -> bool,
) -> io::Result<Hash> {
    let mut waiting = 0;
    read(source, size, buffer, is_stopped, |bytes| {
        copy.write_all(bytes)?;
        waiting += bytes.len() as u64;
        if waiting >= WAIT_EVERY {
            waiting = 0;
            copy.sync_data()?;
        }
        Ok(())
    })
}

/// From the drive, and not from the memory of the system, which would only say what was sent to the drive.
/// Not every drive accepts that: it is then read in the usual way.
fn read_again(
    path: &Path,
    size: u64,
    buffer: &mut Buffer,
    mut is_stopped: impl FnMut(u64) -> bool,
) -> io::Result<Hash> {
    let nothing = |_: &[u8]| Ok(());
    if fs::symlink_metadata(path)?.len() != size {
        return Err(io::Error::other("the copy was not identical"));
    }
    let from_drive = open_on_drive(path);
    let from_drive =
        from_drive.and_then(|mut file| read(&mut file, size, buffer, &mut is_stopped, nothing));
    match from_drive {
        // Any other error says something of the drive, that the memory of the system would hide.
        Err(error) if [ErrorKind::InvalidInput, ErrorKind::Unsupported].contains(&error.kind()) => {
            read(&mut File::open(path)?, size, buffer, is_stopped, nothing)
        }
        result => result,
    }
}

#[cfg(unix)]
fn open_on_drive(path: &Path) -> io::Result<File> {
    let file = File::open(path)?;
    #[cfg(target_os = "linux")]
    let _ = rustix::fs::fadvise(&file, 0, None, rustix::fs::Advice::DontNeed);
    Ok(file)
}

#[cfg(windows)]
fn open_on_drive(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_NO_BUFFERING;
    OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_NO_BUFFERING)
        .open(path)
}

/// How much can still be written in this folder, which may not exist yet. Nothing when the drive does not
/// say.
pub fn free_space(folder: &Path) -> Option<u64> {
    let folder = folder.ancestors().find(|folder| folder.is_dir())?;
    free_in(folder)
}

#[cfg(unix)]
fn free_in(folder: &Path) -> Option<u64> {
    let drive = rustix::fs::statvfs(folder).ok()?;
    // Some network drives say that they have no room at all.
    (drive.f_blocks > 0).then(|| drive.f_bavail.saturating_mul(drive.f_frsize))
}

#[cfg(windows)]
#[allow(unsafe_code)] // The standard library does not give this information.
fn free_in(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut path: Vec<u16> = folder.as_os_str().encode_wide().collect();
    // It has to end that way for a network folder.
    if path.last() != Some(&u16::from(b'\\')) {
        path.push(b'\\'.into());
    }
    path.push(0);
    let mut free = 0;
    let nothing = std::ptr::null_mut();
    // SAFETY: the path ends with a zero, and only the first number is asked for.
    let ok = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, nothing, nothing) };
    (ok != 0).then_some(free)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_goes_before_the_extension() {
        let name = |name: &str, n| numbered(OsStr::new(name), n).into_string().unwrap();
        assert_eq!(name("a.jpg", 1), "a.jpg");
        assert_eq!(name("a.jpg", 2), "a (2).jpg");
        assert_eq!(name("notes", 3), "notes (3)");
        assert_eq!(name(".profile", 2), ".profile (2)");
        assert_eq!(name("archive.tar.gz", 2), "archive.tar (2).gz");
    }

    #[test]
    fn the_buffer_is_where_windows_wants_it() {
        let mut buffer = Buffer::new();
        assert_eq!(buffer.get().as_ptr().align_offset(BLOCK), 0);
        assert_eq!(buffer.get().len() % BLOCK, 0);
    }

    #[test]
    fn a_copy_that_is_not_identical_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let mut content = vec![7; 2 * BUFFER];
        let original = *blake3::hash(&content).as_bytes();
        let is_identical = |content: &[u8]| {
            let (part, mut file) = Part::new(folder.path()).unwrap();
            file.write_all(content).unwrap();
            let size = 2 * BUFFER as u64;
            let result = part.compare(size, original, &mut Buffer::new(), |_| false);
            result.is_ok()
        };
        assert!(is_identical(&content));
        assert!(!is_identical(&content[1..]));
        content[BUFFER + 5] = 8;
        assert!(!is_identical(&content));
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    /// Around the sizes of the buffer and of the blocks, where a mistake would be.
    #[test]
    fn a_file_is_read_the_same_in_both_ways() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("file");
        for size in [0, 1, BLOCK - 1, BLOCK, BLOCK + 1, BUFFER, BUFFER + 7] {
            let content: Vec<u8> = (0..size).map(|i| (i * 7 % 251) as u8).collect();
            fs::write(&path, &content).unwrap();
            let mut parts = Vec::new();
            let hash = read_again(&path, size as u64, &mut Buffer::new(), |done| {
                parts.push(done);
                false
            });
            let right = *blake3::hash(&content).as_bytes();
            assert_eq!(hash.unwrap(), right, "{size}");
            assert_eq!(parts.last(), Some(&(size as u64)));
            // Each of them works here, without the help of the other one.
            let mut file = open_on_drive(&path).unwrap();
            let read = read(
                &mut file,
                size as u64,
                &mut Buffer::new(),
                |_| false,
                |_| Ok(()),
            );
            assert_eq!(read.unwrap(), right, "{size}");
        }
    }
}
