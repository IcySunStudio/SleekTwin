//! Moves files and folders to the Recycle Bin, and never deletes them for good.
//!
//! A drive without a bin refuses them: on such a drive, Windows would delete them for good without a word.
//! They go to [`crate::own_trash`] instead.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::own_trash::{OWN_TRASH, remove_empty};

/// What this system calls it.
pub const BIN: &str = if cfg!(windows) {
    "Recycle Bin"
} else {
    "Trash"
};

/// Whether the drive of this file has one. A few files can still be refused, such as very large ones.
pub fn has_recycle_bin(path: &Path) -> bool {
    #[cfg(unix)]
    return Bin::new().is_ok_and(|bin| bin.accepts(path));
    #[cfg(windows)]
    windows_bin::accepts(path)
}

/// A file or a folder that is in the Recycle Bin, or in the folder that takes its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InBin {
    /// Where it was.
    pub path: PathBuf,
    /// Where it is now.
    pub(crate) place: PathBuf,
    /// The folder of SleekTwin, when it is there.
    pub(crate) own_trash: Option<PathBuf>,
}

impl InBin {
    /// Puts it back where it was. Nothing is replaced: if its name is taken, it stays in the bin.
    pub fn put_back(&self) -> io::Result<()> {
        if let Err(error) = fs::symlink_metadata(&self.place) {
            let bin = match self.own_trash {
                Some(_) => OWN_TRASH.to_string(),
                None => format!("the {BIN}"),
            };
            return Err(match error.kind() {
                ErrorKind::NotFound => io::Error::other(format!("it is not in {bin} any more")),
                _ => error,
            });
        }
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        rename_without_replacing(&self.place, &self.path).map_err(|error| match error.kind() {
            ErrorKind::AlreadyExists => {
                io::Error::other("something else has its name there now".to_string())
            }
            _ => error,
        })?;
        // It is back, whatever happens to what is left there.
        if let Some(trash) = &self.own_trash {
            if let Some(folder) = self.place.parent() {
                remove_empty(folder, trash);
            }
        } else if let Some(words) = description(&self.place) {
            let _ = fs::remove_file(words);
        }
        Ok(())
    }
}

/// The file that says where it was. The bin would show a line that leads to nothing.
#[cfg(unix)]
fn description(place: &Path) -> Option<PathBuf> {
    let mut name = place.file_name()?.to_os_string();
    name.push(".trashinfo");
    Some(place.parent()?.parent()?.join("info").join(name))
}

/// For `$RABC123.jpg`, it is `$IABC123.jpg`, in the same folder.
#[cfg(windows)]
fn description(place: &Path) -> Option<PathBuf> {
    let name = place.file_name()?.to_str()?;
    let rest = name.strip_prefix("$R").filter(|rest| !rest.is_empty())?;
    Some(place.with_file_name(format!("$I{rest}")))
}

#[cfg(unix)]
pub(crate) fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        // Not all the drives can do both at once.
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => {
            if fs::symlink_metadata(to).is_ok() {
                return Err(ErrorKind::AlreadyExists.into());
            }
            fs::rename(from, to)
        }
        result => Ok(result?),
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // The one of the standard library replaces what is there.
pub(crate) fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |path: &Path| -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() };
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both texts end with a zero, and live until the end of the call.
    match unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

fn no_bin() -> io::Error {
    io::Error::other(format!("its drive has no {BIN}"))
}

#[cfg(unix)]
pub(crate) use linux::Bin;

/// The rules that all the file managers of Linux follow, so that they can put the files back:
/// <https://specifications.freedesktop.org/trash-spec/latest/>
#[cfg(unix)]
mod linux {
    use std::fs::{DirBuilder, OpenOptions};
    use std::io::Write;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};

    use super::*;
    use crate::copy::numbered;

    pub struct Bin {
        /// The one of the user, on the drive of the system.
        home: PathBuf,
        user: u32,
    }

    /// A bin, and the folder that its paths start from.
    struct Place {
        bin: PathBuf,
        top: Option<PathBuf>,
    }

    impl Bin {
        pub fn new() -> io::Result<Bin> {
            let from = |name| std::env::var_os(name).map(PathBuf::from);
            let absolute = |path: &PathBuf| path.is_absolute();
            let data = from("XDG_DATA_HOME").filter(absolute);
            let data = data.or_else(|| Some(from("HOME").filter(absolute)?.join(".local/share")));
            let data = data.ok_or_else(|| io::Error::other("the home folder is not known"))?;
            Ok(Bin::at(data.join("Trash")))
        }

        /// The tests have their own one.
        pub fn at(home: PathBuf) -> Bin {
            Bin {
                home,
                user: rustix::process::getuid().as_raw(),
            }
        }

        pub fn accepts(&self, path: &Path) -> bool {
            let Ok(place) = self.place(path) else {
                return false;
            };
            let there = place.bin.ancestors().find(|folder| folder.is_dir());
            there.is_some_and(|folder| {
                rustix::fs::access(folder, rustix::fs::Access::WRITE_OK).is_ok()
            })
        }

        /// Moves each of them, or says why it is still there. Gives back where each one is now, if this is known.
        pub fn take(&self, paths: &[PathBuf]) -> Vec<io::Result<Option<PathBuf>>> {
            let paths = paths.iter();
            paths.map(|path| self.take_one(path).map(Some)).collect()
        }

        fn take_one(&self, path: &Path) -> io::Result<PathBuf> {
            let place = self.place(path)?;
            let folders = [place.bin.join("files"), place.bin.join("info")];
            for folder in &folders {
                // Nobody else may see what is in there.
                let made = DirBuilder::new().recursive(true).mode(0o700).create(folder);
                made.map_err(|error| match error.kind() {
                    ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => no_bin(),
                    _ => error,
                })?;
            }
            let from = match &place.top {
                Some(top) => path.strip_prefix(top).unwrap_or(path),
                None => path,
            };
            let now = jiff::ZonedDateTime::now().strftime("%Y-%m-%dT%H:%M:%S");
            let words = format!(
                "[Trash Info]\nPath={}\nDeletionDate={now}\n",
                percent(from.as_os_str().as_bytes())
            );
            let name = path
                .file_name()
                .ok_or_else(|| io::Error::other("it has no name"))?;
            for n in 1..100_000 {
                let name = numbered(name, n);
                let file = folders[0].join(&name);
                let mut info = name;
                info.push(".trashinfo");
                let info = folders[1].join(info);
                // Making this file reserves the name: another program could be using the bin too.
                let made = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&info);
                let mut made = match made {
                    Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                    made => made?,
                };
                // Renaming would replace what has this name.
                if fs::symlink_metadata(&file).is_ok() {
                    fs::remove_file(&info)?;
                    continue;
                }
                let moved = made.write_all(words.as_bytes());
                let moved = moved.and_then(|()| fs::rename(path, &file));
                if moved.is_err() {
                    let _ = fs::remove_file(&info);
                }
                return moved.map(|()| file).map_err(|error| match error.kind() {
                    ErrorKind::CrossesDevices => no_bin(),
                    _ => error,
                });
            }
            Err(io::Error::other(format!(
                "too many files have this name in the {BIN}"
            )))
        }

        /// The bin of the same drive: moving a file there does not copy it.
        fn place(&self, path: &Path) -> io::Result<Place> {
            let folder = path
                .parent()
                .ok_or_else(|| io::Error::other("it is a whole drive"))?;
            let drive = |path: &Path| fs::metadata(path).map(|m| m.dev());
            let here = drive(folder)?;
            let home = self.home.ancestors().find(|folder| folder.is_dir());
            if home.is_some_and(|home| drive(home).is_ok_and(|there| there == here)) {
                return Ok(Place {
                    bin: self.home.clone(),
                    top: None,
                });
            }
            let same = folder
                .ancestors()
                .take_while(|f| drive(f).is_ok_and(|there| there == here));
            let top = same.last().ok_or_else(no_bin)?;
            // One for all the users, that the administrator has made. It has to be protected.
            let shared = top.join(".Trash");
            let is_good = fs::symlink_metadata(&shared)
                .is_ok_and(|m| m.is_dir() && m.permissions().mode() & 0o1000 != 0);
            Ok(Place {
                bin: match is_good {
                    true => shared.join(self.user.to_string()),
                    false => top.join(format!(".Trash-{}", self.user)),
                },
                top: Some(top.to_path_buf()),
            })
        }
    }

    /// As in a web address, except for the `/`.
    fn percent(path: &[u8]) -> String {
        let mut text = String::new();
        for byte in path {
            match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                    text.push(*byte as char);
                }
                _ => text += &format!("%{byte:02X}"),
            }
        }
        text
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        struct Disk(tempfile::TempDir);

        impl Disk {
            fn write(&self, name: &str, content: &str) -> PathBuf {
                let path = self.0.path().join(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, content).unwrap();
                path
            }

            fn bin(&self) -> Bin {
                Bin::at(self.0.path().join("data/Trash"))
            }

            fn read(&self, name: &str) -> String {
                fs::read_to_string(self.0.path().join("data/Trash").join(name)).unwrap()
            }
        }

        #[test]
        fn a_file_can_be_put_back() {
            let disk = Disk(tempfile::tempdir().unwrap());
            let path = disk.write("Été 100%/a b.jpg", "photo");
            assert!(disk.bin().accepts(&path));
            // Looking is not enough to make a bin.
            assert!(!disk.0.path().join("data").exists());
            disk.bin().take(std::slice::from_ref(&path))[0]
                .as_ref()
                .unwrap();
            assert!(!path.exists());
            assert_eq!(disk.read("files/a b.jpg"), "photo");
            let info = disk.read("info/a b.jpg.trashinfo");
            let lines: Vec<&str> = info.lines().collect();
            let folder = disk.0.path().display();
            assert_eq!(lines[0], "[Trash Info]");
            assert_eq!(
                lines[1],
                format!("Path={folder}/%C3%89t%C3%A9%20100%25/a%20b.jpg")
            );
            let date = lines[2].strip_prefix("DeletionDate=").unwrap();
            assert!(jiff::civil::DateTime::strptime("%Y-%m-%dT%H:%M:%S", date).is_ok());
            assert_eq!(lines.len(), 3);
        }

        #[test]
        fn nothing_is_replaced_in_the_bin() {
            let disk = Disk(tempfile::tempdir().unwrap());
            let first = disk.write("1/a.jpg", "first");
            // Without its description, for example after a crash.
            disk.write("data/Trash/files/a (2).jpg", "lost");
            disk.write("data/Trash/files/b/old.jpg", "old folder");
            let paths = [
                first,
                disk.write("2/a.jpg", "second"),
                disk.write("b/new.jpg", "new"),
            ];
            let folder = paths[2].parent().unwrap().to_path_buf();
            let results = disk
                .bin()
                .take(&[paths[0].clone(), paths[1].clone(), folder]);
            assert!(results.iter().all(io::Result::is_ok), "{results:?}");
            assert_eq!(disk.read("files/a.jpg"), "first");
            assert_eq!(disk.read("files/a (2).jpg"), "lost");
            assert_eq!(disk.read("files/a (3).jpg"), "second");
            assert_eq!(disk.read("files/b/old.jpg"), "old folder");
            assert_eq!(disk.read("files/b (2)/new.jpg"), "new");
            let info = fs::read_dir(disk.0.path().join("data/Trash/info")).unwrap();
            assert_eq!(info.count(), 3);
        }

        #[test]
        fn what_cannot_be_moved_leaves_nothing_in_the_bin() {
            let disk = Disk(tempfile::tempdir().unwrap());
            let gone = disk.write("a.jpg", "photo");
            fs::remove_file(&gone).unwrap();
            let error = disk.bin().take(&[gone])[0].as_ref().unwrap_err().kind();
            assert_eq!(error, ErrorKind::NotFound);
            let info = fs::read_dir(disk.0.path().join("data/Trash/info")).unwrap();
            assert_eq!(info.count(), 0);
        }

        /// `/dev/shm` is always another drive, in memory.
        #[test]
        fn another_drive_has_its_own_bin() {
            let disk = Disk(tempfile::tempdir().unwrap());
            let Ok(other) = tempfile::tempdir_in("/dev/shm") else {
                return;
            };
            let path = other.path().join("a.jpg");
            fs::write(&path, "photo").unwrap();
            let place = disk.bin().place(&path).unwrap();
            assert_eq!(place.top.as_deref(), Some(Path::new("/dev/shm")));
            let user = rustix::process::getuid().as_raw();
            assert_eq!(place.bin, PathBuf::from(format!("/dev/shm/.Trash-{user}")));
            let was_there = place.bin.exists();
            disk.bin().take(std::slice::from_ref(&path))[0]
                .as_ref()
                .unwrap();
            assert!(!path.exists() && !disk.0.path().join("data").exists());
            let info = fs::read_dir(place.bin.join("info"))
                .unwrap()
                .map(|e| e.unwrap().path());
            let own = other.path().file_name().unwrap().to_str().unwrap();
            let is_own = |path: &PathBuf| fs::read_to_string(path).unwrap().contains(own);
            let info = info.filter(is_own).collect::<Vec<_>>();
            assert_eq!(info.len(), 1);
            let text = fs::read_to_string(&info[0]).unwrap();
            assert!(text.contains(&format!("\nPath={own}/a.jpg\n")), "{text}");
            if !was_there {
                fs::remove_dir_all(place.bin).unwrap();
            }
        }
    }
}

#[cfg(windows)]
pub(crate) use windows_bin::{Bin, is_same_drive};

#[cfg(windows)]
#[allow(unsafe_code)] // Only Windows can do this. Each block says what it relies on.
mod windows_bin {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::os::windows::ffi::OsStrExt;
    use std::rc::Rc;

    use windows::Win32::Foundation::E_ABORT;
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumePathNameW};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
        CoInitializeEx, CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::UI::Shell::{
        FOF_ALLOWUNDO, FOF_NO_CONNECTED_ELEMENTS, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
        FOF_WANTNUKEWARNING, FOFX_RECYCLEONDELETE, FileOperation, IFileOperation,
        IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
        SHCreateItemFromParsingName, SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
    };
    use windows::core::{HRESULT, HSTRING, PCWSTR, Ref, Result, implement};

    use super::*;
    use crate::display_path;

    /// Windows wants the thread that uses the bin to be prepared for it, so it stays on its thread.
    pub struct Bin {
        _thread: Rc<Prepared>,
    }

    struct Prepared;

    impl Drop for Prepared {
        // Each start has its end.
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    /// USB sticks, memory cards and network drives have none.
    // The text ends with a zero.
    pub fn accepts(path: &Path) -> bool {
        const FIXED: u32 = 3;
        root(path).is_some_and(|root| unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } == FIXED)
    }

    pub fn is_same_drive(a: &Path, b: &Path) -> bool {
        root(a).is_some_and(|a| root(b) == Some(a))
    }

    /// Where the drive of this path starts, with zeros at the end.
    // The buffer has the size that is given.
    fn root(path: &Path) -> Option<[u16; 1024]> {
        let mut root = [0_u16; 1024];
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let found = unsafe { GetVolumePathNameW(PCWSTR(path.as_ptr()), &mut root) };
        found.is_ok().then_some(root)
    }

    impl Bin {
        pub fn new() -> io::Result<Bin> {
            // Ended in `Prepared`.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
                .ok()
                .map_err(io::Error::from)?;
            let _thread = Rc::new(Prepared);
            Ok(Bin { _thread })
        }

        /// Moves each of them, or says why it is still there. Gives back where each one is now, if this is known.
        pub fn take(&self, paths: &[PathBuf]) -> Vec<io::Result<Option<PathBuf>>> {
            let mut places = HashMap::new();
            let mut results: Vec<Option<io::Error>> = paths.iter().map(|_| None).collect();
            let mut left: Vec<usize> = Vec::new();
            for (i, path) in paths.iter().enumerate() {
                match accepts(path) {
                    true => left.push(i),
                    false => results[i] = Some(no_bin()),
                }
            }
            // When one of them is refused, Windows stops there. The next ones are asked for again.
            while !left.is_empty() {
                let said = run(left.iter().map(|i| &paths[*i]), &mut places);
                let is_there = |i: &usize| fs::symlink_metadata(&paths[*i]).is_ok();
                let before = left.len();
                let mut said = match said {
                    Ok(said) => said,
                    Err(error) => {
                        for i in left.drain(..).filter(is_there) {
                            results[i] = Some(io::Error::other(error.message()));
                        }
                        break;
                    }
                };
                left.retain(is_there);
                left.retain(|&i| {
                    let why = said.remove(&key(&paths[i]));
                    let is_known = why.is_some();
                    results[i] = why;
                    !is_known
                });
                if left.len() == before {
                    for i in left.drain(..) {
                        results[i] = Some(io::Error::other(format!(
                            "Windows could not move it to the {BIN}"
                        )));
                    }
                }
            }
            let results = results.into_iter().zip(paths);
            results
                .map(|(error, path)| match error {
                    Some(error) => Err(error),
                    None => Ok(places.remove(&key(path))),
                })
                .collect()
        }
    }

    /// The case does not matter, and Windows can give it back in another one.
    fn key(path: &Path) -> String {
        display_path(path).to_lowercase()
    }

    type Said = Rc<RefCell<HashMap<String, io::Error>>>;
    type Places = Rc<RefCell<HashMap<String, PathBuf>>>;

    /// Why some of them could not be moved. Adds where the others are now.
    // Only Windows can do this. The thread is prepared.
    fn run<'a>(
        paths: impl Iterator<Item = &'a PathBuf>,
        places: &mut HashMap<String, PathBuf>,
    ) -> Result<HashMap<String, io::Error>> {
        let said = Said::default();
        let new = Places::default();
        unsafe {
            let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            // If something would be deleted for good in spite of `Watch`, Windows asks first.
            operation.SetOperationFlags(
                FOF_ALLOWUNDO
                    | FOFX_RECYCLEONDELETE
                    | FOF_WANTNUKEWARNING
                    | FOF_NOCONFIRMATION
                    | FOF_NOERRORUI
                    | FOF_SILENT
                    | FOF_NO_CONNECTED_ELEMENTS,
            )?;
            let watch: IFileOperationProgressSink = Watch {
                said: said.clone(),
                places: new.clone(),
            }
            .into();
            operation.Advise(&watch)?;
            let mut count = 0;
            for path in paths {
                let shown = HSTRING::from(display_path(path));
                let item: Result<IShellItem> = SHCreateItemFromParsingName(&shown, None);
                match item.and_then(|item| operation.DeleteItem(&item, None)) {
                    Ok(()) => count += 1,
                    Err(error) => say(&said, key(path), error.code()),
                }
            }
            if count > 0 {
                // An error here is one of those that `Watch` has seen.
                let _ = operation.PerformOperations();
            }
        }
        places.extend(new.take());
        Ok(said.take())
    }

    fn say(said: &Said, path: String, why: HRESULT) {
        let words = why.message().trim().to_string();
        let words = match words.is_empty() {
            true => format!("Windows could not move it to the {BIN}"),
            false => words,
        };
        said.borrow_mut()
            .entry(path)
            .or_insert(io::Error::other(words));
    }

    // Windows gives a text that has to be freed.
    fn path_of(item: &Ref<IShellItem>) -> Option<String> {
        let item = item.as_ref()?;
        unsafe {
            let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path = name.to_string().ok();
            CoTaskMemFree(Some(name.0.cast()));
            path
        }
    }

    /// Windows says here what it is about to do with each file.
    #[implement(IFileOperationProgressSink)]
    struct Watch {
        said: Said,
        places: Places,
    }

    #[allow(non_snake_case)] // The names that Windows gives.
    impl IFileOperationProgressSink_Impl for Watch_Impl {
        fn PreDeleteItem(&self, flags: u32, item: Ref<IShellItem>) -> Result<()> {
            // Without this flag, it would be deleted for good.
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0 {
                return Ok(());
            }
            if let Some(path) = path_of(&item) {
                let why = io::Error::other(format!("the {BIN} refuses it"));
                self.said.borrow_mut().insert(path.to_lowercase(), why);
            }
            Err(E_ABORT.into())
        }

        fn PostDeleteItem(
            &self,
            _: u32,
            item: Ref<IShellItem>,
            result: HRESULT,
            new: Ref<IShellItem>,
        ) -> Result<()> {
            let Some(path) = path_of(&item) else {
                return Ok(());
            };
            if result.is_err() {
                say(&self.said, path.to_lowercase(), result);
            } else if let Some(place) = path_of(&new) {
                let mut places = self.places.borrow_mut();
                places.insert(path.to_lowercase(), place.into());
            }
            Ok(())
        }

        fn StartOperations(&self) -> Result<()> {
            Ok(())
        }
        fn FinishOperations(&self, _: HRESULT) -> Result<()> {
            Ok(())
        }
        fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn PostRenameItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreMoveItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
        ) -> Result<()> {
            Ok(())
        }
        fn PostMoveItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreCopyItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
        ) -> Result<()> {
            Ok(())
        }
        fn PostCopyItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn PostNewItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: &PCWSTR,
            _: u32,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
            Ok(())
        }
        fn ResetTimer(&self) -> Result<()> {
            Ok(())
        }
        fn PauseTimer(&self) -> Result<()> {
            Ok(())
        }
        fn ResumeTimer(&self) -> Result<()> {
            Ok(())
        }
    }
}
