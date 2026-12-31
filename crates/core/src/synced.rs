//! Folders that a service such as OneDrive keeps online too: what is deleted there may also be deleted online.
//!
//! Only Windows knows about them, and only when the service has told it. Without an answer, nothing is sure.

use std::path::Path;

/// More than that would not be a name.
const LONGEST: usize = 40;

/// A service that keeps folders online too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    /// Such as `OneDrive`. Nothing when it has not given a name that can be shown.
    pub name: Option<String>,
}

impl Service {
    /// From what the service has told Windows: a name, or an identifier such as `OneDrive!S-1-5-21-1234!Personal`.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn new(told: &str) -> Service {
        let name = told.split('!').next().unwrap_or_default().trim();
        let is_word = |c: char| c.is_alphanumeric() || " .-_&+'()".contains(c);
        let is_good = (1..=LONGEST).contains(&name.chars().count()) && name.chars().all(is_word);
        Service {
            name: is_good.then(|| name.to_string()),
        }
    }
}

/// The service that keeps this folder online too, if the system knows one. Asks the drive.
#[cfg(not(windows))]
pub fn synced_by(_: &Path) -> Option<Service> {
    None
}

/// The service that keeps this folder online too, if the system knows one. Asks the drive.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn synced_by(folder: &Path) -> Option<Service> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::CloudFilters::{
        CF_SYNC_ROOT_INFO_PROVIDER, CF_SYNC_ROOT_PROVIDER_INFO, CfGetSyncRootInfoByPath,
    };
    let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut info = CF_SYNC_ROOT_PROVIDER_INFO::default();
    // SAFETY: the path ends with a zero, `info` is as long as we say, and both live until the end of the call.
    let result = unsafe {
        CfGetSyncRootInfoByPath(
            path.as_ptr(),
            CF_SYNC_ROOT_INFO_PROVIDER,
            (&raw mut info).cast(),
            size_of_val(&info) as u32,
            std::ptr::null_mut(),
        )
    };
    // It fails for all the other folders.
    if result < 0 {
        return None;
    }
    let told = info.ProviderName.split(|c| *c == 0).next();
    Some(Service::new(&String::from_utf16_lossy(
        told.unwrap_or_default(),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_real_name_is_shown() {
        let name = |told: &str| Service::new(told).name;
        for told in ["OneDrive", " OneDrive ", "OneDrive!S-1-5-21-1234!Personal"] {
            assert_eq!(name(told).as_deref(), Some("OneDrive"), "{told}");
        }
        assert_eq!(name("Proton Drive").as_deref(), Some("Proton Drive"));
        assert_eq!(name("Été & Co. (2)").as_deref(), Some("Été & Co. (2)"));
        let long = "a".repeat(LONGEST + 1);
        for told in [
            "",
            "  ",
            "!S-1-5-21-1234",
            r"@C:\sync.dll,-101",
            "a\nb",
            &long,
        ] {
            assert_eq!(name(told), None, "{told}");
        }
    }

    #[test]
    fn a_folder_of_this_computer_is_not_synced() {
        let disk = tempfile::tempdir().unwrap();
        let folder = disk.path().canonicalize().unwrap();
        assert_eq!(synced_by(&folder), None);
        assert_eq!(synced_by(&folder.join("not there")), None);
    }
}
