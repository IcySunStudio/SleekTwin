//! The folders of Cleanup that a service such as OneDrive keeps online too. Deleting there is not forbidden, but the
//! user is told, as the files may also be deleted online.

use std::path::{Path, PathBuf};

use sleektwin_core::Service;
use sleektwin_core::text::{files, number};

/// A folder of Cleanup that is synced, with all that is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Synced {
    pub folder: PathBuf,
    pub service: Service,
    /// It is only a part of what the service keeps online.
    pub is_inside: bool,
}

/// Files that go from a synced folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Online {
    pub files: usize,
    /// The name of this folder. Nothing for the one of the service itself: its name is usually the same.
    pub folder: Option<String>,
    pub service: Service,
}

fn synced_by(folder: &Path) -> Option<Service> {
    #[cfg(test)]
    if let Some(service) = pretend::service(folder) {
        return Some(service);
    }
    sleektwin_core::synced_by(folder)
}

/// The largest folders that are synced, among those of Cleanup with the place in the list of the folder around each
/// one, which comes first.
///
/// A chosen folder can also be around a synced one, such as a whole drive. This is only looked for on the drives where
/// asking about each folder is fast.
pub fn find<'a>(
    folders: impl Iterator<Item = (&'a Path, Option<usize>)>,
    is_fast: impl Fn(&Path) -> bool,
) -> Vec<Synced> {
    let mut found = Vec::new();
    let mut is_synced: Vec<bool> = Vec::new();
    for (folder, around) in folders {
        if let Some(around) = around
            && (is_synced[around] || !is_fast(folder))
        {
            is_synced.push(is_synced[around]);
            continue;
        }
        let service = synced_by(folder);
        is_synced.push(service.is_some());
        found.extend(service.map(|service| Synced {
            folder: folder.to_path_buf(),
            service,
            is_inside: match folder.parent() {
                Some(outside) if around.is_none() => synced_by(outside).is_some(),
                _ => false,
            },
        }));
    }
    found
}

/// Where the files are, before any of them goes: `Phone is in a OneDrive folder`.
pub fn warning(places: &[Online], count: usize) -> Option<String> {
    let (first, others) = places.split_first()?;
    let is_one_service = others.iter().all(|place| place.service == first.service);
    let service = first.service.name.as_deref().filter(|_| is_one_service);
    let service = service.unwrap_or("synced");
    let place = match others {
        [] => format!("{} {service} folder", article(service)),
        _ => format!("{service} folders"),
    };
    if let (Some(folder), []) = (&first.folder, others) {
        return Some(format!("{folder} is in {place}"));
    }
    let what = match places.iter().map(|place| place.files).sum() {
        1 if count == 1 => "This file is".to_string(),
        n if n == count => "These files are".into(),
        1 => format!("1 of these {} is", files(count)),
        n => format!("{} of these {} are", number(n as u64), files(count)),
    };
    Some(format!("{what} in {place}"))
}

/// `a OneDrive`, but `an iCloud`.
fn article(name: &str) -> &'static str {
    let name = name.to_lowercase();
    match name.starts_with(['a', 'e', 'i', 'o']) && !name.starts_with("one") {
        true => "an",
        false => "a",
    }
}

/// For the tests: only Windows knows synced folders, and only with a service that is there.
#[cfg(test)]
pub mod pretend {
    use std::cell::RefCell;

    use super::*;

    thread_local! {
        static PLACES: RefCell<Vec<(PathBuf, Service)>> = RefCell::default();
    }

    pub fn named(name: &str) -> Service {
        Service {
            name: (!name.is_empty()).then(|| name.to_string()),
        }
    }

    /// The folder of this service. Until the end of the test, which has its own thread.
    pub fn that(folder: PathBuf, name: &str) {
        PLACES.with_borrow_mut(|places| places.push((folder, named(name))));
    }

    pub fn service(folder: &Path) -> Option<Service> {
        PLACES.with_borrow(|places| {
            let mut places = places.iter();
            Some(places.find(|(path, _)| folder.starts_with(path))?.1.clone())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn online(files: usize, folder: &str, service: &str) -> Online {
        Online {
            files,
            folder: (!folder.is_empty()).then(|| folder.to_string()),
            service: pretend::named(service),
        }
    }

    #[test]
    fn the_warning_is_always_true() {
        let say = |places: &[Online], count| warning(places, count).unwrap();
        assert_eq!(warning(&[], 9), None);
        let phone = online(5, "Phone", "OneDrive");
        for count in [5, 9] {
            let words = say(std::slice::from_ref(&phone), count);
            assert_eq!(words, "Phone is in a OneDrive folder");
        }
        // The folder of the service itself.
        let drive = |files| [online(files, "", "OneDrive")];
        assert_eq!(say(&drive(1), 1), "This file is in a OneDrive folder");
        assert_eq!(say(&drive(5), 5), "These files are in a OneDrive folder");
        assert_eq!(
            say(&drive(1), 9),
            "1 of these 9 files is in a OneDrive folder"
        );
        assert_eq!(
            say(&drive(1200), 1300),
            "1,200 of these 1,300 files are in a OneDrive folder"
        );
        let two = |second: Online, count| say(&[phone.clone(), second], count);
        assert_eq!(
            two(online(4, "Card", "OneDrive"), 9),
            "These files are in OneDrive folders"
        );
        assert_eq!(
            two(online(3, "Card", "Dropbox"), 9),
            "8 of these 9 files are in synced folders"
        );
        assert_eq!(
            say(&[online(5, "Phone", "")], 5),
            "Phone is in a synced folder"
        );
        assert_eq!(
            say(&[online(5, "Phone", "iCloud")], 5),
            "Phone is in an iCloud folder"
        );
    }

    #[test]
    fn only_the_largest_folders_are_found() {
        // This drive has a folder of a service, and the phone is inside another one.
        pretend::that("/d/Cloud".into(), "OneDrive");
        pretend::that("/c/kDrive".into(), "kDrive");
        let folders = [
            ("/d", None),
            ("/d/Cloud", Some(0)),
            ("/d/Cloud/Old", Some(1)),
            ("/d/Clouds", Some(0)),
            ("/c/kDrive/Phone", None),
            ("/c/kDrive/Phone/Camera", Some(4)),
        ];
        let find = |is_fast: bool| {
            let folders = folders
                .iter()
                .map(|(path, around)| (Path::new(path), *around));
            let found = find(folders, |_| is_fast).into_iter();
            found
                .map(|synced| {
                    let folder = synced.folder.display().to_string();
                    (folder, synced.service.name.unwrap(), synced.is_inside)
                })
                .collect::<Vec<_>>()
        };
        let cloud = ("/d/Cloud".to_string(), "OneDrive".to_string(), false);
        let phone = ("/c/kDrive/Phone".to_string(), "kDrive".to_string(), true);
        assert_eq!(find(true), [cloud, phone.clone()]);
        assert_eq!(find(false), [phone]);
    }
}
