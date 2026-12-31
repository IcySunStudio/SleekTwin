//! Where the files of Cleanup go when they are deleted, and which ones are online too.

use std::path::{Path, PathBuf};

use sleektwin_core::Destination;

use super::Results;
use crate::synced::Synced;
use crate::trash::Goal;

impl Results {
    /// Where the files of each Cleanup folder go.
    pub fn destinations(&self) -> &[(PathBuf, Destination)] {
        &self.destinations
    }

    pub fn destination(&self, path: &Path) -> &Destination {
        let mut destinations = self.destinations.iter();
        let found = destinations.find(|(folder, _)| path.starts_with(folder));
        found.map_or(&Destination::RecycleBin, |(_, place)| place)
    }

    /// How to call the place where these files go. They are only looked for when it depends on them.
    pub fn goal(&self, files: impl FnOnce() -> Vec<usize>) -> Goal {
        match Goal::of(self.destinations.iter().map(|(_, place)| place)) {
            Goal::Both => {
                let files = files();
                Goal::of(files.iter().map(|f| self.destination(&self.file(*f).path)))
            }
            goal => goal,
        }
    }

    /// The folders of Cleanup that a service keeps online too, when they still have files here.
    pub fn synced(&self) -> impl Iterator<Item = (usize, &Synced)> {
        self.synced.iter().filter_map(|synced| {
            let mut folders = self.folders.iter();
            let folder = folders.position(|folder| folder.path == synced.folder)?;
            Some((folder, synced))
        })
    }
}
