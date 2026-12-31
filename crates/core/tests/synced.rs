//! A folder that a service keeps online too, as Windows sees it. The service is this test: it only tells its name.
#![cfg(windows)]
#![allow(unsafe_code)]

use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use sleektwin_core::{
    DeleteProgress, Deletion, Destination, Doubt, NotMoved, ONLY_ONLINE, Options, Progress,
    Service, Status, ToDelete, check, delete, destination, is_online_only, synced_by,
};
use windows_sys::Win32::Storage::CloudFilters::{
    CF_CREATE_FLAG_NONE, CF_FS_METADATA, CF_HYDRATION_POLICY, CF_HYDRATION_POLICY_FULL,
    CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC, CF_PLACEHOLDER_CREATE_INFO, CF_POPULATION_POLICY,
    CF_POPULATION_POLICY_ALWAYS_FULL, CF_REGISTER_FLAG_NONE, CF_SYNC_POLICIES,
    CF_SYNC_REGISTRATION, CfCreatePlaceholders, CfRegisterSyncRoot, CfUnregisterSyncRoot,
};
use windows_sys::Win32::Storage::FileSystem::FILE_BASIC_INFO;

fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// One at a time: Windows fails when two folders are declared at once for the first time.
static TURN: Mutex<()> = Mutex::new(());

/// Until the end of the test, Windows believes that this folder is synced.
struct Cloud(PathBuf);

impl Cloud {
    fn new(folder: &Path, name: &str) -> Cloud {
        let (path, name, version) = (wide(folder), wide(name), wide("1.0"));
        let registration = CF_SYNC_REGISTRATION {
            StructSize: size_of::<CF_SYNC_REGISTRATION>() as u32,
            ProviderName: name.as_ptr(),
            ProviderVersion: version.as_ptr(),
            ..CF_SYNC_REGISTRATION::default()
        };
        let policies = CF_SYNC_POLICIES {
            StructSize: size_of::<CF_SYNC_POLICIES>() as u32,
            Hydration: CF_HYDRATION_POLICY {
                Primary: CF_HYDRATION_POLICY_FULL,
                Modifier: 0,
            },
            Population: CF_POPULATION_POLICY {
                Primary: CF_POPULATION_POLICY_ALWAYS_FULL,
                Modifier: 0,
            },
            ..CF_SYNC_POLICIES::default()
        };
        let _turn = TURN.lock();
        let mut result = -1;
        for attempt in 1..=5 {
            // SAFETY: all the texts end with a zero, and everything lives until the end of the call.
            result = unsafe {
                CfRegisterSyncRoot(
                    path.as_ptr(),
                    &registration,
                    &policies,
                    CF_REGISTER_FLAG_NONE,
                )
            };
            let text = format!("TIMING attempt {attempt}: {result:#x}\n");
            std::io::Write::write_all(&mut std::io::stderr(), text.as_bytes()).unwrap();
            if result >= 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        assert!(result >= 0, "{result:#x}");
        Cloud(folder.to_path_buf())
    }
}

impl Cloud {
    /// A file that is not on this computer. Only its name, its size and its dates are.
    fn add_online(&self, folder: &Path, name: &str, size: i64) {
        const NORMAL: u32 = 0x80;
        // 2026, in tenths of a microsecond since 1601.
        const DATE: i64 = 134_117_856_000_000_000;
        let (folder, name) = (wide(folder), wide(name));
        let mut file = CF_PLACEHOLDER_CREATE_INFO {
            RelativeFileName: name.as_ptr(),
            FsMetadata: CF_FS_METADATA {
                BasicInfo: FILE_BASIC_INFO {
                    CreationTime: DATE,
                    LastAccessTime: DATE,
                    LastWriteTime: DATE,
                    ChangeTime: DATE,
                    FileAttributes: NORMAL,
                },
                FileSize: size,
            },
            FileIdentity: name.as_ptr().cast(),
            FileIdentityLength: size_of_val(&name[..]) as u32,
            Flags: CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC,
            ..CF_PLACEHOLDER_CREATE_INFO::default()
        };
        // SAFETY: the texts end with a zero, there is one file as we say, and all live until the end of the call.
        let result = unsafe {
            CfCreatePlaceholders(
                folder.as_ptr(),
                &raw mut file,
                1,
                CF_CREATE_FLAG_NONE,
                std::ptr::null_mut(),
            )
        };
        assert!(
            result >= 0 && file.Result >= 0,
            "{result:#x} {:#x}",
            file.Result
        );
    }
}

impl Drop for Cloud {
    fn drop(&mut self) {
        let path = wide(&self.0);
        // SAFETY: the text ends with a zero, and lives until the end of the call.
        unsafe { CfUnregisterSyncRoot(path.as_ptr()) };
    }
}

fn date(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).unwrap().modified().ok()
}

#[test]
fn windows_knows_the_synced_folders() {
    let disk = tempfile::tempdir().unwrap();
    // With the `\\?\` of the real paths, as in the app.
    let disk = disk.path().canonicalize().unwrap();
    let (cloud, phone) = (disk.join("Cloud"), disk.join(r"Cloud\Phone"));
    fs::create_dir_all(phone.join("Camera")).unwrap();
    assert_eq!(synced_by(&phone), None);
    let service = Cloud::new(&cloud, "Test Drive");
    let known = Some(Service {
        name: Some("Test Drive".into()),
    });
    for folder in [&cloud, &phone, &phone.join("Camera")] {
        assert_eq!(synced_by(folder), known, "{}", folder.display());
    }
    // The folder around, which is how the app knows the one of the service itself.
    assert_eq!(synced_by(&disk), None);

    // Its files go to the Recycle Bin, and come back, like the others.
    let (file, copy) = (phone.join(r"Camera\a.jpg"), disk.join("copy.jpg"));
    fs::write(&file, "photo").unwrap();
    fs::write(&copy, "photo").unwrap();
    assert_eq!(destination(&phone), Destination::RecycleBin);
    let deletion = Deletion {
        files: vec![ToDelete {
            size: 5,
            modified: date(&file),
            copies: vec![(copy.clone(), date(&copy))],
            is_anyway: false,
            path: file.clone(),
        }],
        folders: vec![phone.clone()],
        keep: vec![phone.clone()],
        ..Deletion::default()
    };
    let mut said = Vec::new();
    let deleted = delete(&deletion, &DeleteProgress::default(), |_, result| {
        said.push(result)
    });
    assert_eq!(said, [Ok(())]);
    assert!(!file.exists());
    assert_eq!(deleted.in_bin.len(), 1);
    for item in &deleted.in_bin {
        item.put_back().unwrap();
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), "photo");

    drop(service);
    assert_eq!(synced_by(&phone), None);

    // Only to know how long it takes. To remove.
    let folders: Vec<PathBuf> = (0..1000)
        .map(|i| disk.join(format!("many/{}/{i}", i % 10)))
        .collect();
    folders
        .iter()
        .for_each(|folder| fs::create_dir_all(folder).unwrap());
    let start = std::time::Instant::now();
    assert!(folders.iter().all(|folder| synced_by(folder).is_none()));
    let text = format!("TIMING 1000 folders: {:?}", start.elapsed());
    std::io::Write::write_all(&mut std::io::stderr(), text.as_bytes()).unwrap();
}

/// Windows does not keep such a file in the Recycle Bin.
#[test]
fn a_file_that_is_only_online_stays() {
    let disk = tempfile::tempdir().unwrap();
    let disk = disk.path().canonicalize().unwrap();
    let (phone, photos) = (disk.join("Phone"), disk.join("Photos"));
    fs::create_dir(&phone).unwrap();
    fs::create_dir(&photos).unwrap();
    fs::write(photos.join("same size.jpg"), "photo").unwrap();
    let service = Cloud::new(&phone, "Test Drive");
    service.add_online(&phone, "a.jpg", 5);
    let file = phone.join("a.jpg");
    assert!(is_online_only(&fs::symlink_metadata(&file).unwrap()));

    let options = Options {
        cleanup: vec![phone.clone()],
        reference: vec![photos],
        ignore: Vec::new(),
        threads: 1,
        duplicates: false,
        skip_hidden: false,
        cache: None,
    };
    let report = check(&options, &Progress::default()).unwrap();
    let doubt = Doubt::NotRead(ONLY_ONLINE.into());
    assert_eq!(report.files[0].status, Status::CantTell(doubt));

    let deletion = Deletion {
        files: vec![ToDelete {
            size: 5,
            modified: date(&file),
            copies: Vec::new(),
            is_anyway: true,
            path: file.clone(),
        }],
        folders: vec![phone.clone()],
        ..Deletion::default()
    };
    let mut said = Vec::new();
    delete(&deletion, &DeleteProgress::default(), |_, result| {
        said.push(result)
    });
    let why = "it is only online, so the Recycle Bin cannot keep it";
    assert_eq!(said, [Err(NotMoved::Refused(why.into()))]);
    // It was not downloaded either.
    assert!(is_online_only(&fs::symlink_metadata(&file).unwrap()));
}
