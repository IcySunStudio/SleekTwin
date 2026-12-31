//! Where the deleted files go: the Recycle Bin, or a folder of SleekTwin on the drives that have none. The user has
//! to delete this folder, so the window says what is left there until it is done.

use std::path::{Path, PathBuf};

use gpui_kit::{AppContext, Context, Task};
use serde::{Deserialize, Serialize};
use sleektwin_core::{BIN, Destination, Left, OWN_TRASH, display_path, left_in};

use crate::crash;
use crate::session::Chosen;
use crate::window::MainWindow;

/// How many of these folders are remembered. More than one is already rare.
const MOST: usize = 20;

/// How to call the place where some files go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Goal {
    #[default]
    RecycleBin,
    OwnTrash,
    /// Some of them in each. It is only said once there is room for it.
    Both,
}

impl Goal {
    pub fn of<'a>(places: impl IntoIterator<Item = &'a Destination>) -> Goal {
        let mut goal = None;
        for place in places {
            let new = match place {
                Destination::OwnTrash(_) => Goal::OwnTrash,
                Destination::RecycleBin | Destination::Nowhere => Goal::RecycleBin,
            };
            match goal {
                None => goal = Some(new),
                Some(goal) if goal != new => return Goal::Both,
                Some(_) => {}
            }
        }
        goal.unwrap_or_default()
    }

    pub fn name(self) -> &'static str {
        match self {
            Goal::OwnTrash => OWN_TRASH,
            Goal::RecycleBin | Goal::Both => BIN,
        }
    }

    /// For a button: `Move 12` becomes `Move 12 to Recycle Bin`.
    pub fn on_button(self, words: impl Into<String>) -> String {
        match self {
            Goal::Both => words.into(),
            _ => format!("{} to {}", words.into(), self.name()),
        }
    }

    /// For a sentence: `12 files moved` becomes `12 files moved to the Recycle Bin`.
    pub fn in_sentence(self, words: impl Into<String>) -> String {
        match self {
            Goal::RecycleBin => format!("{} to the {BIN}", words.into()),
            Goal::OwnTrash | Goal::Both => self.on_button(words),
        }
    }

    /// How to get some files back: `it` or `them`.
    pub fn back(self, them: &str) -> String {
        match self {
            Goal::RecycleBin => format!("restore {them} from the {BIN}"),
            Goal::OwnTrash => format!("move {them} out of {OWN_TRASH}"),
            Goal::Both => {
                format!("restore {them} from the {BIN}, or move {them} out of {OWN_TRASH}")
            }
        }
    }
}

/// Where the files of a chosen folder go.
pub fn destination(folder: &Path) -> Destination {
    #[cfg(test)]
    if let Some(place) = pretend::destination(folder) {
        return place;
    }
    sleektwin_core::destination(folder)
}

/// The folder of SleekTwin, with the path that the user knows and the real one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trash {
    pub shown: PathBuf,
    pub real: PathBuf,
}

impl Trash {
    /// The one of a chosen folder. It is inside, or next to it.
    pub fn of(chosen: &Chosen, real: &Path) -> Trash {
        let shown = match real.starts_with(&chosen.real) {
            true => Some(chosen.shown.join(OWN_TRASH)),
            // A drive with a letter can stand for a folder of the network: nothing is next to it.
            false if chosen.shown.file_name() != chosen.real.file_name() => None,
            false => chosen.shown.parent().map(|p| p.join(OWN_TRASH)),
        };
        Trash {
            shown: shown.unwrap_or_else(|| display_path(real).into()),
            real: real.to_path_buf(),
        }
    }
}

/// The folders of SleekTwin that the user has not deleted yet.
#[derive(Default)]
pub struct Trashes {
    /// Also those that cannot be reached now, for example on a stick that is not there.
    pub places: Vec<Trash>,
    /// What was found in them the last time.
    pub left: Vec<(Trash, Left)>,
    counting: Option<Task<()>>,
    /// Something has changed since the count has started.
    is_late: bool,
}

impl Trashes {
    pub fn new(places: Vec<Trash>) -> Trashes {
        Trashes {
            places,
            ..Trashes::default()
        }
    }

    /// The last one is at the end.
    pub fn add(&mut self, trash: Trash) {
        self.places.retain(|place| place.real != trash.real);
        self.places.push(trash);
        let too_many = self.places.len().saturating_sub(MOST);
        self.places.drain(..too_many);
    }
}

enum Found {
    Files(Left),
    /// The user has deleted it.
    Gone,
    /// Its drive is not there, so nothing is known.
    Away,
}

fn look(trash: &Trash) -> Found {
    match left_in(&trash.real) {
        Some(left) => Found::Files(left),
        None if trash.real.parent().is_some_and(Path::is_dir) => Found::Gone,
        None => Found::Away,
    }
}

impl MainWindow {
    /// Looks again at what is left to delete by hand. The drives can be slow, so never two at the same time.
    pub fn count_trash(&mut self, cx: &mut Context<Self>) {
        if self.trashes.places.is_empty() {
            self.trashes.left.clear();
            return;
        }
        // They would slow each other down. It is done once this is over.
        if self.scan.is_some() || self.is_busy() {
            return;
        }
        if self.trashes.counting.is_some() {
            self.trashes.is_late = true;
            return;
        }
        let places = self.trashes.places.clone();
        let run = move || {
            let found = places.into_iter().map(|trash| (look(&trash), trash));
            found.collect::<Vec<_>>()
        };
        let work =
            cx.background_spawn(async move { crash::during("a look at SleekTwin Trash", run) });
        self.trashes.counting = Some(cx.spawn(async move |this, cx| {
            // Without an answer, it does not say anything about these files.
            let found = work.await.unwrap_or_default();
            this.update(cx, |this, cx| this.end_count(found, cx)).ok();
        }));
    }

    fn end_count(&mut self, found: Vec<(Found, Trash)>, cx: &mut Context<Self>) {
        self.trashes.counting = None;
        if std::mem::take(&mut self.trashes.is_late) {
            return self.count_trash(cx);
        }
        self.trashes.left.clear();
        let known = self.trashes.places.len();
        for (found, trash) in found {
            match found {
                Found::Files(left) if left.bytes > 0 => self.trashes.left.push((trash, left)),
                Found::Files(_) | Found::Away => {}
                Found::Gone => self.trashes.places.retain(|place| *place != trash),
            }
        }
        if self.trashes.places.len() < known {
            self.save(cx);
        }
        cx.notify();
    }
}

/// For the tests: folders on a drive without a bin, as this computer may not have any.
#[cfg(test)]
pub mod pretend {
    use std::cell::RefCell;

    use super::*;

    thread_local! {
        static PLACES: RefCell<Vec<(PathBuf, Destination)>> = RefCell::default();
    }

    /// Until the end of the test, which has its own thread.
    pub fn that(folder: PathBuf, place: Destination) {
        PLACES.with_borrow_mut(|places| places.push((folder, place)));
    }

    pub fn destination(folder: &Path) -> Option<Destination> {
        PLACES.with_borrow(|places| {
            let mut places = places.iter();
            Some(places.find(|(path, _)| path == folder)?.1.clone())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_has_the_right_name() {
        let own = Destination::OwnTrash("SleekTwin Trash".into());
        let bin = Destination::RecycleBin;
        assert_eq!(Goal::of([]), Goal::RecycleBin);
        assert_eq!(Goal::of([&bin, &Destination::Nowhere]), Goal::RecycleBin);
        assert_eq!(Goal::of([&own, &own]), Goal::OwnTrash);
        assert_eq!(Goal::of([&own, &own, &bin]), Goal::Both);
        let say = |goal: Goal| (goal.on_button("Move 2"), goal.in_sentence("2 files moved"));
        let words = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            say(Goal::RecycleBin),
            (
                format!("Move 2 to {BIN}"),
                format!("2 files moved to the {BIN}")
            )
        );
        assert_eq!(
            say(Goal::OwnTrash),
            words(
                "Move 2 to SleekTwin Trash",
                "2 files moved to SleekTwin Trash"
            )
        );
        assert_eq!(say(Goal::Both), words("Move 2", "2 files moved"));
    }

    #[test]
    fn the_path_is_the_one_that_the_user_knows() {
        let show = |shown: &str, real: &str, trash: &str| {
            let chosen = Chosen {
                shown: shown.into(),
                real: real.into(),
                ignored: Vec::new(),
            };
            let trash = Trash::of(&chosen, Path::new(trash));
            trash.shown.display().to_string().replace('\\', "/")
        };
        // Through a link, or a network drive with a letter.
        let beside = show("/k/Old", "/nas/photos/Old", "/nas/photos/SleekTwin Trash");
        assert_eq!(beside, "/k/SleekTwin Trash");
        let inside = show("/k", "/nas/photos", "/nas/photos/SleekTwin Trash");
        assert_eq!(inside, "/k/SleekTwin Trash");
        let other = show("/k", "/nas/photos", "/nas/SleekTwin Trash");
        assert_eq!(other, "/nas/SleekTwin Trash");
    }

    #[test]
    fn a_stick_that_is_not_there_is_not_forgotten() {
        let disk = crate::test_folder();
        let stick = disk.path().join("stick");
        let real = stick.join(OWN_TRASH);
        let trash = Trash {
            shown: real.clone(),
            real,
        };
        assert!(matches!(look(&trash), Found::Away));
        std::fs::create_dir_all(trash.real.join("Phone")).unwrap();
        std::fs::write(trash.real.join("Phone/a.jpg"), "photo").unwrap();
        let left = Left { files: 1, bytes: 5 };
        assert!(matches!(look(&trash), Found::Files(found) if found == left));
        std::fs::remove_dir_all(&trash.real).unwrap();
        assert!(matches!(look(&trash), Found::Gone));
    }

    #[test]
    fn only_the_last_ones_are_kept() {
        let mut trashes = Trashes::default();
        let trash = |n: usize| Trash {
            shown: n.to_string().into(),
            real: n.to_string().into(),
        };
        (0..30).for_each(|n| trashes.add(trash(n)));
        trashes.add(trash(12));
        assert_eq!(trashes.places.len(), MOST);
        assert_eq!(trashes.places.last(), Some(&trash(12)));
        assert_eq!(trashes.places[0], trash(10));
    }
}
