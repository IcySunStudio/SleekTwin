//! What the app finds again when it opens: the last folders, and light or dark.

use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};
use sleektwin_core::{cache_folder, create_private, settings_folder};

use crate::panels::Widths;
use crate::session::Session;
use crate::trash::Trash;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Follows the system when it is not set.
    pub dark: Option<bool>,
    pub widths: Widths,
    /// The last folder that the user chose for the copies.
    pub copy_to: Option<PathBuf>,
    /// What takes the place of the Recycle Bin on some drives, and is left to delete by hand.
    pub trashes: Vec<Trash>,
    /// The user does not want to know about the new versions.
    pub no_updates: bool,
    #[serde(flatten)]
    pub session: Session,
}

/// The files of the app.
pub struct Store {
    file: Option<PathBuf>,
    /// For the engine.
    pub cache: Option<PathBuf>,
}

impl Store {
    pub fn of_the_user() -> Store {
        Store {
            file: settings_folder().map(|folder| folder.join("settings.json")),
            cache: cache_folder(),
        }
    }

    /// Keeps nothing, for the tests.
    #[cfg(test)]
    pub fn nowhere() -> Store {
        Store {
            file: None,
            cache: None,
        }
    }

    #[cfg(test)]
    pub fn at(file: PathBuf) -> Store {
        Store {
            file: Some(file),
            cache: None,
        }
    }

    /// Without the settings, the app opens as it did the first time.
    pub fn load(&self) -> Settings {
        let text = self.file.as_ref().and_then(|f| fs::read(f).ok());
        let settings = text.and_then(|text| serde_json::from_slice(&text).ok());
        settings.unwrap_or_default()
    }

    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        create_private(file.parent().unwrap_or(Path::new("")))?;
        let settings = Settings {
            session: settings.session.as_text(),
            copy_to: settings.copy_to.clone().filter(|p| p.to_str().is_some()),
            trashes: {
                let is_text = |trash: &&Trash| {
                    trash.shown.to_str().is_some() && trash.real.to_str().is_some()
                };
                settings.trashes.iter().filter(is_text).cloned().collect()
            },
            ..*settings
        };
        // The old file stays complete until the new one is.
        let new = file.with_extension("new");
        fs::write(&new, serde_json::to_vec_pretty(&settings)?)?;
        fs::rename(&new, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::Panel;
    use crate::session::{How, Place, Side};

    #[test]
    fn the_last_folders_come_back() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::at(folder.path().join("new folder").join("settings.json"));
        assert_eq!(store.load(), Settings::default());

        let mut settings = Settings {
            dark: Some(true),
            ..Settings::default()
        };
        settings.widths.resize(Panel::Right, 400., 1900.);
        let place = Place::find(folder.path()).unwrap();
        settings.session.add(Side::Cleanup, place, How::Button);
        settings.session.always.added.push("*.tmp".into());
        settings.session.always.hidden = false;
        settings.copy_to = Some(folder.path().join("To sort"));
        settings.trashes = vec![Trash {
            shown: "K:\\SleekTwin Trash".into(),
            real: folder.path().join("SleekTwin Trash"),
        }];
        settings.no_updates = true;
        for _ in 0..2 {
            store.save(&settings).unwrap();
            assert_eq!(store.load(), settings);
        }

        // A file from before these rules has the usual ones.
        let text = fs::read_to_string(store.file.as_ref().unwrap()).unwrap();
        let mut older: serde_json::Value = serde_json::from_str(&text).unwrap();
        let removed = older.as_object_mut().unwrap().remove("always");
        assert!(removed.is_some());
        fs::write(store.file.as_ref().unwrap(), older.to_string()).unwrap();
        let session = store.load().session;
        assert!(session.always == Default::default() && !session.is_empty());

        fs::write(store.file.as_ref().unwrap(), "{ damaged").unwrap();
        assert_eq!(store.load(), Settings::default());
    }
}
