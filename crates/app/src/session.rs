//! The folders chosen by the user, what is ignored in them for now, and what is always ignored. This is what
//! the app finds again when it opens.
//!
//! Everything that adds a folder goes through [`Session::effect`], so that the window can say what a drop
//! would do before it happens.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sleektwin_core::{Rule, display_path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Cleanup,
    Reference,
}

impl Side {
    pub const BOTH: [Side; 2] = [Side::Cleanup, Side::Reference];

    pub fn name(self) -> &'static str {
        match self {
            Side::Cleanup => "Cleanup",
            Side::Reference => "Reference",
        }
    }
}

/// A folder, or a file, with the path that the user knows and the real one. They differ for a network
/// drive with a letter, or a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub shown: PathBuf,
    pub real: PathBuf,
    pub is_folder: bool,
}

impl Place {
    pub fn find(path: &Path) -> Result<Place, String> {
        let real = path
            .canonicalize()
            .map_err(|error| format!("{}: {error}", display_path(path)))?;
        Ok(Place {
            shown: path.components().collect(), // Without a separator at the end.
            is_folder: real.is_dir(),
            real,
        })
    }

    fn name(&self) -> String {
        name(&self.shown)
    }
}

/// The last name of a path, or the whole path for a drive.
pub fn name(path: &Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => display_path(path),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    pub shown: PathBuf,
    pub real: PathBuf,
    #[serde(default)]
    pub ignored: Vec<Ignored>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ignored {
    /// From the chosen folder that contains it.
    pub path: PathBuf,
    /// The window shows the ignored files of a folder together, because there can be many.
    #[serde(default)]
    pub is_file: bool,
}

impl Chosen {
    pub fn name(&self) -> String {
        name(&self.shown)
    }

    /// The path of something inside, or nothing if it is elsewhere or the folder itself.
    fn inside<'a>(&self, real: &'a Path) -> Option<&'a Path> {
        let inside = real.strip_prefix(&self.real).ok()?;
        (inside != Path::new("")).then_some(inside)
    }

    /// What is ignored and covers this path.
    pub fn ignoring(&self, inside: &Path) -> Option<&Path> {
        let mut ignored = self.ignored.iter().map(|i| i.path.as_path());
        ignored.find(|path| inside.starts_with(path))
    }

    fn ignore(&mut self, new: Ignored) {
        if self.ignoring(&new.path).is_none() {
            self.ignored.retain(|i| !i.path.starts_with(&new.path));
            self.ignored.push(new);
        }
    }

    fn ignore_folder(&mut self, path: PathBuf) {
        self.ignore(Ignored {
            path,
            is_file: false,
        });
    }
}

/// What adding or dropping something does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// It is added to this side.
    Add,
    /// It is added to Reference, and ignored in this Cleanup folder that contains it.
    AddAndIgnore { cleanup: usize },
    /// It is already in this folder: it is ignored there.
    Ignore { folder: usize },
    /// It was ignored in this folder, and is not any more.
    StopIgnoring { folder: usize },
    /// Nothing happens, and why.
    Nothing(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// With the button: the user wants this folder to be checked.
    Button,
    /// With the mouse: adding a folder that is already there would change nothing, so it is ignored.
    Drop,
}

/// What is ignored whatever the folders.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Always {
    /// As the user typed them, the last one at the end.
    pub added: Vec<String>,
    /// The folders of the system and of the programs.
    pub system: bool,
    /// Only for the duplicates.
    pub hidden: bool,
    pub leftovers: bool,
}

impl Default for Always {
    fn default() -> Always {
        Always {
            added: Vec::new(),
            system: true,
            hidden: true,
            leftovers: true,
        }
    }
}

impl Always {
    /// The rules of the user. Those written on another system may have no meaning here.
    pub fn rules(&self) -> impl Iterator<Item = Rule> {
        self.added.iter().filter_map(|text| Rule::new(text).ok())
    }

    pub fn add(&mut self, text: String) {
        if !self.added.contains(&text) {
            self.added.push(text);
        }
    }

    /// Whether what was left out before is still left out, and nothing else than what was added.
    fn goes_further_than(&self, before: &Always) -> bool {
        let is_known = |text: &String| self.added.contains(text);
        let defaults = |a: &Always| [a.system, a.hidden, a.leftovers];
        before.added.iter().all(is_known) && defaults(self) == defaults(before)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    cleanup: Vec<Chosen>,
    reference: Vec<Chosen>,
    pub always: Always,
}

impl Session {
    pub fn folders(&self, side: Side) -> &[Chosen] {
        match side {
            Side::Cleanup => &self.cleanup,
            Side::Reference => &self.reference,
        }
    }

    fn folders_mut(&mut self, side: Side) -> &mut Vec<Chosen> {
        match side {
            Side::Cleanup => &mut self.cleanup,
            Side::Reference => &mut self.reference,
        }
    }

    /// Without any folder. What is always ignored does not depend on them.
    pub fn emptied(&self) -> Session {
        Session {
            always: self.always.clone(),
            ..Session::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.cleanup.is_empty() && self.reference.is_empty()
    }

    pub fn effect(&self, side: Side, place: &Place, how: How) -> Effect {
        let (folders, name) = (self.folders(side), place.name());
        for (side, folders) in Side::BOTH.map(|side| (side, self.folders(side))) {
            if folders.iter().any(|f| f.real == place.real) {
                return Effect::Nothing(format!("{name} is already in {}.", side.name()));
            }
        }
        let around = folders
            .iter()
            .enumerate()
            .find_map(|(i, f)| Some((i, f, f.inside(&place.real)?)));
        if let Some((folder, chosen, inside)) = around {
            return match (chosen.ignoring(inside), how) {
                (Some(ignored), How::Button) if ignored == inside => {
                    Effect::StopIgnoring { folder }
                }
                (Some(ignored), How::Drop) if ignored == inside => {
                    Effect::Nothing(format!("{name} is already ignored."))
                }
                (Some(ignored), _) => Effect::Nothing(format!(
                    "{name} is inside {}, which is ignored.",
                    self::name(ignored)
                )),
                (None, How::Drop) => Effect::Ignore { folder },
                (None, How::Button) => {
                    Effect::Nothing(format!("{name} is already inside {}.", chosen.name()))
                }
            };
        }
        if !place.is_folder {
            return Effect::Nothing(format!("{name} is not a folder."));
        }
        if side == Side::Reference
            && let Some(cleanup) = self
                .cleanup
                .iter()
                .position(|f| f.inside(&place.real).is_some())
        {
            return Effect::AddAndIgnore { cleanup };
        }
        Effect::Add
    }

    /// Does what [`Session::effect`] says, and returns it.
    pub fn add(&mut self, side: Side, place: Place, how: How) -> Effect {
        let effect = self.effect(side, &place, how);
        match effect {
            Effect::Add => self.insert(side, place),
            Effect::AddAndIgnore { cleanup } => {
                let folder = &mut self.cleanup[cleanup];
                if let Some(inside) = folder.inside(&place.real).map(Path::to_path_buf) {
                    folder.ignore_folder(inside);
                }
                self.insert(side, place);
            }
            Effect::Ignore { folder } => {
                self.ignore(side, folder, &place.real, !place.is_folder);
            }
            Effect::StopIgnoring { folder } => {
                let folder = &mut self.folders_mut(side)[folder];
                if let Some(inside) = folder.inside(&place.real).map(Path::to_path_buf) {
                    folder.ignored.retain(|i| i.path != inside);
                }
            }
            Effect::Nothing(_) => {}
        }
        effect
    }

    fn insert(&mut self, side: Side, place: Place) {
        let mut new = Chosen {
            shown: place.shown,
            real: place.real,
            ignored: Vec::new(),
        };
        // The folders that the new one contains are not needed any more, but what they ignore is.
        self.folders_mut(side).retain(|old| {
            let Some(inside) = new.inside(&old.real).map(Path::to_path_buf) else {
                return true;
            };
            for ignored in &old.ignored {
                new.ignore(Ignored {
                    path: inside.join(&ignored.path),
                    is_file: ignored.is_file,
                });
            }
            false
        });
        if side == Side::Cleanup {
            for reference in &self.reference {
                if let Some(inside) = new.inside(&reference.real).map(Path::to_path_buf) {
                    new.ignore_folder(inside);
                }
            }
        }
        self.folders_mut(side).push(new);
    }

    /// Ignores a file or a folder for now. Returns false if it is not inside that folder.
    pub fn ignore(&mut self, side: Side, folder: usize, real: &Path, is_file: bool) -> bool {
        let folder = &mut self.folders_mut(side)[folder];
        let Some(path) = folder.inside(real).map(Path::to_path_buf) else {
            return false;
        };
        folder.ignore(Ignored { path, is_file });
        true
    }

    /// Refused for a Reference folder inside Cleanup: it would be deleted with the rest.
    pub fn stop_ignoring(
        &mut self,
        side: Side,
        folder: usize,
        inside: &Path,
    ) -> Result<(), String> {
        let real = self.folders(side)[folder].real.join(inside);
        if side == Side::Cleanup
            && let Some(kept) = self.reference.iter().find(|r| r.real.starts_with(&real))
        {
            let name = kept.name();
            return Err(format!(
                "{name} is in Reference, so it stays ignored in Cleanup."
            ));
        }
        let ignored = &mut self.folders_mut(side)[folder].ignored;
        ignored.retain(|i| i.path != inside);
        Ok(())
    }

    pub fn remove(&mut self, side: Side, folder: usize) {
        self.folders_mut(side).remove(folder);
    }

    /// The chosen Cleanup folder that contains this path.
    pub fn cleanup_folder_of(&self, real: &Path) -> Option<usize> {
        self.cleanup.iter().position(|f| real.starts_with(&f.real))
    }

    /// What the engine has to leave out, on both sides. The hidden folders are not there: only the
    /// duplicates leave them out.
    pub fn rules(&self) -> Vec<Rule> {
        let folders = Side::BOTH.into_iter().flat_map(|side| self.folders(side));
        let for_now = folders.flat_map(|f| {
            let paths = f.ignored.iter().map(|i| f.real.join(&i.path));
            paths.map(|path| Rule::path(&path))
        });
        let mut rules: Vec<Rule> = for_now.chain(self.always.rules()).collect();
        if self.always.system {
            rules.extend(Rule::system());
        }
        if self.always.leftovers {
            rules.extend(Rule::leftovers());
        }
        rules
    }

    /// True if a check of `self` still answers for `now`: the same folders, with the same files ignored in
    /// them, or more in Cleanup. What is now always ignored, and was not, is left to the caller: it can
    /// also be in Reference.
    pub fn answers_for(&self, now: &Session) -> bool {
        let same = |a: &[Chosen], b: &[Chosen]| {
            a.len() == b.len() && a.iter().all(|a| b.iter().any(|b| a.real == b.real))
        };
        let covers = |more: &[Chosen], less: &[Chosen]| {
            less.iter().all(|less| {
                let more = more.iter().find(|more| more.real == less.real);
                let covered = |i: &Ignored| more.is_some_and(|m| m.ignoring(&i.path).is_some());
                less.ignored.iter().all(covered)
            })
        };
        now.always.goes_further_than(&self.always)
            && same(&self.cleanup, &now.cleanup)
            && same(&self.reference, &now.reference)
            && covers(&now.cleanup, &self.cleanup)
            && covers(&now.reference, &self.reference)
            && covers(&self.reference, &now.reference)
    }

    /// The path as the user chose it, for example with the letter of a network drive.
    pub fn shown(&self, real: &Path) -> PathBuf {
        let folders = Side::BOTH.into_iter().flat_map(|side| self.folders(side));
        let shown = folders
            .filter_map(|f| match real.strip_prefix(&f.real).ok()? {
                inside if inside == Path::new("") => Some(f.shown.clone()),
                inside => Some(f.shown.join(inside)),
            })
            .next();
        shown.unwrap_or_else(|| display_path(real).into())
    }

    /// Without the paths that cannot be written as text. They are only possible on Linux.
    pub fn as_text(&self) -> Session {
        let mut session = self.clone();
        for side in Side::BOTH {
            let folders = session.folders_mut(side);
            folders.retain(|f| f.shown.to_str().is_some() && f.real.to_str().is_some());
            for folder in folders {
                folder.ignored.retain(|i| i.path.to_str().is_some());
            }
        }
        session
    }

    /// With the real paths of now: a drive can have another letter, or a link another target. A folder
    /// that is not there any more stays as it is, and the check says so.
    pub fn refreshed(&self) -> Session {
        let mut session = self.clone();
        for side in Side::BOTH {
            for folder in session.folders_mut(side) {
                if let Ok(real) = folder.shown.canonicalize() {
                    folder.real = real;
                }
            }
        }
        session
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Paths as they are on this system: `/disk/a` or `C:\disk\a`.
    fn path(text: &str) -> PathBuf {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        Path::new(root).join(text.split('/').collect::<PathBuf>())
    }

    fn folder(text: &str) -> Place {
        Place {
            shown: path(text),
            real: path(text),
            is_folder: true,
        }
    }

    fn session(cleanup: &[&str], reference: &[&str]) -> Session {
        let mut session = Session::default();
        for (side, folders) in [(Side::Cleanup, cleanup), (Side::Reference, reference)] {
            for name in folders {
                session.add(side, folder(name), How::Button);
            }
        }
        session
    }

    fn list(session: &Session, side: Side) -> Vec<(String, Vec<String>)> {
        let text = |path: &Path| path.display().to_string().replace('\\', "/");
        let folders = session.folders(side).iter();
        folders
            .map(|f| (f.name(), f.ignored.iter().map(|i| text(&i.path)).collect()))
            .collect()
    }

    fn one(name: &str, ignored: &[&str]) -> Vec<(String, Vec<String>)> {
        vec![(
            name.into(),
            ignored.iter().map(|i| String::from(*i)).collect(),
        )]
    }

    #[test]
    fn a_dropped_subfolder_is_ignored_and_a_chosen_one_is_not() {
        let mut session = session(&["phone"], &[]);
        let camera = folder("phone/camera");
        let effect = session.add(Side::Cleanup, camera.clone(), How::Button);
        assert_eq!(
            effect,
            Effect::Nothing("camera is already inside phone.".into())
        );
        assert_eq!(list(&session, Side::Cleanup), one("phone", &[]));

        let effect = session.add(Side::Cleanup, camera.clone(), How::Drop);
        assert_eq!(effect, Effect::Ignore { folder: 0 });
        assert_eq!(list(&session, Side::Cleanup), one("phone", &["camera"]));

        // Adding it with the button means that it must be checked.
        let effect = session.add(Side::Cleanup, camera, How::Button);
        assert_eq!(effect, Effect::StopIgnoring { folder: 0 });
        assert_eq!(list(&session, Side::Cleanup), one("phone", &[]));
    }

    #[test]
    fn a_similar_name_is_not_inside() {
        let mut session = session(&["phone"], &[]);
        let effect = session.add(Side::Cleanup, folder("phone 2"), How::Drop);
        assert_eq!(effect, Effect::Add);
    }

    #[test]
    fn a_reference_inside_cleanup_is_always_ignored_there() {
        // Whichever comes first.
        let mut first = session(&["disk"], &[]);
        let effect = first.add(Side::Reference, folder("disk/photos"), How::Button);
        assert_eq!(effect, Effect::AddAndIgnore { cleanup: 0 });
        let second = session_reversed(&["disk/photos"], &["disk"]);
        for mut session in [first, second] {
            assert_eq!(list(&session, Side::Cleanup), one("disk", &["photos"]));
            assert_eq!(list(&session, Side::Reference), one("photos", &[]));
            // And it stays so.
            let refused = session.stop_ignoring(Side::Cleanup, 0, Path::new("photos"));
            assert!(refused.is_err());
            session.remove(Side::Reference, 0);
            let accepted = session.stop_ignoring(Side::Cleanup, 0, Path::new("photos"));
            assert!(accepted.is_ok());
            assert_eq!(list(&session, Side::Cleanup), one("disk", &[]));
        }
    }

    fn session_reversed(reference: &[&str], cleanup: &[&str]) -> Session {
        let mut session = Session::default();
        for name in reference {
            session.add(Side::Reference, folder(name), How::Button);
        }
        for name in cleanup {
            session.add(Side::Cleanup, folder(name), How::Button);
        }
        session
    }

    #[test]
    fn a_folder_around_a_reference_cannot_be_checked_again() {
        let mut session = session(&["disk"], &["disk/sorted/photos"]);
        session.ignore(Side::Cleanup, 0, &path("disk/sorted"), false);
        assert_eq!(list(&session, Side::Cleanup), one("disk", &["sorted"]));
        let refused = session.stop_ignoring(Side::Cleanup, 0, Path::new("sorted"));
        assert!(refused.is_err());
    }

    #[test]
    fn a_folder_is_on_one_side_only() {
        let mut session = session(&["phone"], &["photos"]);
        for (side, name) in [(Side::Cleanup, "photos"), (Side::Reference, "phone")] {
            let effect = session.add(side, folder(name), How::Drop);
            assert!(matches!(effect, Effect::Nothing(_)), "{effect:?}");
        }
    }

    #[test]
    fn a_larger_folder_replaces_those_it_contains() {
        let mut session = session(&["backup/phone", "other"], &[]);
        session.ignore(Side::Cleanup, 0, &path("backup/phone/camera"), false);
        session.add(Side::Cleanup, folder("backup"), How::Drop);
        let expected = [one("other", &[]), one("backup", &["phone/camera"])];
        assert_eq!(list(&session, Side::Cleanup), expected.concat());
    }

    #[test]
    fn ignoring_a_folder_covers_what_it_contains() {
        let mut session = session(&["phone"], &[]);
        session.ignore(Side::Cleanup, 0, &path("phone/camera/a.jpg"), false);
        session.ignore(Side::Cleanup, 0, &path("phone/camera 2/a.jpg"), false);
        session.ignore(Side::Cleanup, 0, &path("phone/camera"), false);
        session.ignore(Side::Cleanup, 0, &path("phone/camera/b.jpg"), false);
        let expected = one("phone", &["camera 2/a.jpg", "camera"]);
        assert_eq!(list(&session, Side::Cleanup), expected);
        assert!(!session.ignore(Side::Cleanup, 0, &path("phone"), false));
        assert!(!session.ignore(Side::Cleanup, 0, &path("elsewhere"), false));
    }

    #[test]
    fn a_file_can_only_be_ignored() {
        let mut session = session(&["phone"], &[]);
        let file = |text: &str| Place {
            is_folder: false,
            ..folder(text)
        };
        let effect = session.add(Side::Cleanup, file("a.jpg"), How::Drop);
        assert_eq!(effect, Effect::Nothing("a.jpg is not a folder.".into()));
        let effect = session.add(Side::Cleanup, file("phone/a.jpg"), How::Drop);
        assert_eq!(effect, Effect::Ignore { folder: 0 });
    }

    #[test]
    fn a_check_stays_right_only_when_less_is_deleted() {
        let mut checked = session(&["phone"], &["photos"]);
        checked.ignore(Side::Cleanup, 0, &path("phone/camera/a.jpg"), true);
        let after = |change: &dyn Fn(&mut Session)| {
            let mut now = checked.clone();
            change(&mut now);
            checked.answers_for(&now)
        };
        assert!(after(&|_| {}));
        assert!(after(&|now| {
            now.ignore(Side::Cleanup, 0, &path("phone/camera"), false);
        }));
        // It was never checked.
        assert!(!after(&|now| {
            let camera = Path::new("camera/a.jpg");
            now.stop_ignoring(Side::Cleanup, 0, camera).unwrap();
        }));
        // A copy may be there.
        assert!(!after(&|now| {
            now.ignore(Side::Reference, 0, &path("photos/old"), false);
        }));
        assert!(!after(&|now| now.remove(Side::Reference, 0)));
        assert!(!after(&|now| {
            now.add(Side::Cleanup, folder("other"), How::Button);
        }));
        assert!(!after(&|now| {
            now.add(Side::Reference, folder("other"), How::Button);
        }));
    }

    #[test]
    fn it_comes_back_as_it_was() {
        let mut session = session(&["phone"], &["photos"]);
        session.ignore(Side::Cleanup, 0, &path("phone/été/a b.jpg"), false);
        let text = serde_json::to_string(&session.as_text()).unwrap();
        let again: Session = serde_json::from_str(&text).unwrap();
        assert_eq!(again, session);
        // A file from another version, with something more or less.
        let other: Session = serde_json::from_str(r#"{"cleanup": [], "new": 1}"#).unwrap();
        assert!(other.is_empty());
    }

    #[test]
    fn paths_are_shown_as_they_were_chosen() {
        let mut session = Session::default();
        let place = Place {
            shown: path("letter"),
            ..folder("server/share")
        };
        session.add(Side::Cleanup, place, How::Button);
        let shown = |text: &str| session.shown(&path(text));
        assert_eq!(shown("server/share/a.jpg"), path("letter/a.jpg"));
        // `==` does not see a separator at the end.
        assert_eq!(shown("server/share").as_os_str(), path("letter"));
        assert_eq!(shown("server/other"), path("server/other"));
    }
}
