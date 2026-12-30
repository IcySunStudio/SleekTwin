use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::{self, Display, Formatter};
use std::ops::{AddAssign, SubAssign};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::compare::{End, News};
use crate::list::Problem;
use crate::{Rule, display_path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// The same content is in Reference. The files were read in full, now or in an earlier check.
    Safe(Copies),
    /// Zero bytes: there is no content to lose.
    Empty,
    /// This content is nowhere in Reference.
    Missing,
    /// Reference only shows this very file, through another path. Deleting it deletes both.
    SameFile(PathBuf),
    /// It could not be compared, and why.
    CantTell(Doubt),
    /// It looks like a file of Reference, but they have not been read in full yet. Only during a check, or
    /// after one that was stopped.
    Unread,
    /// It was not checked, because of this rule of the user, in the report.
    Ignored(usize),
    /// The system made it, so it goes with its folder. Says which rule of the report found it.
    Leftover(usize),
    /// A folder of the system or of the programs, which was not even listed. Says which rule found it.
    System(usize),
}

/// Why a file could not be compared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doubt {
    /// It cannot be read itself, for this reason.
    NotRead(String),
    /// Nothing identical was found, but this one cannot be read. Shared by all the files of this size.
    CouldBe(Arc<Suspect>),
}

/// A file of Reference that cannot be read. It could be a copy, because it has the same size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suspect {
    pub path: PathBuf,
    pub reason: String,
    /// How many other ones there are.
    pub others: usize,
}

impl Suspect {
    /// The first one by path, whatever the order in which they were read.
    pub(crate) fn add(suspect: &mut Option<Arc<Suspect>>, path: &Path, reason: &str) {
        let new = |others| Suspect {
            path: path.to_path_buf(),
            reason: reason.to_string(),
            others,
        };
        let Some(known) = suspect else {
            *suspect = Some(Arc::new(new(0)));
            return;
        };
        let known = Arc::make_mut(known);
        known.others += 1;
        if path < known.path {
            *known = new(known.others);
        }
    }
}

impl Display for Doubt {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match self {
            Doubt::NotRead(reason) => f.write_str(reason),
            Doubt::CouldBe(suspect) => {
                let path = display_path(&suspect.path);
                let reason = &suspect.reason;
                write!(
                    f,
                    "it could be this one, which cannot be read: {path}, {reason}"
                )
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileResult {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub status: Status,
    /// In a hidden folder.
    pub in_hidden: bool,
}

impl FileResult {
    pub fn totals(&self) -> Totals {
        Totals::of(&self.status, self.size)
    }
}

/// A file of the report, its new copy in Reference, and the date of this copy.
pub type NewCopy = (usize, PathBuf, Option<SystemTime>);

/// Every place in Reference that has the content of a file. There is at least one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copies {
    /// Shared by all the files that have this content.
    pub(crate) all: Arc<[PathBuf]>,
    /// The date of each of them.
    pub(crate) modified: Arc<[Option<SystemTime>]>,
    pub(crate) closest: usize,
    /// Those of `all` that lead to a file of Cleanup, so they are not copies. There is almost never one. In
    /// order, and shared like the paths.
    pub(crate) in_cleanup: Arc<[usize]>,
}

impl Copies {
    fn only((_, path, modified): &NewCopy) -> Copies {
        Copies {
            all: Arc::new([path.clone()]),
            modified: Arc::new([*modified]),
            closest: 0,
            in_cleanup: Arc::default(),
        }
    }

    /// The copy with the path that looks most like the one of the file.
    pub fn closest(&self) -> &Path {
        &self.all[self.closest]
    }

    pub fn others(&self) -> impl Iterator<Item = &Path> {
        let others = self.all.iter().enumerate();
        others
            .filter(|(i, _)| *i != self.closest && self.in_cleanup.binary_search(i).is_err())
            .map(|(_, path)| path.as_path())
    }

    /// Each copy with its date, the closest one first.
    pub fn dated(&self) -> impl Iterator<Item = (&Path, Option<SystemTime>)> {
        let counts = |i: &usize| *i != self.closest && self.in_cleanup.binary_search(i).is_err();
        let others = (0..self.all.len()).filter(counts);
        let all = std::iter::once(self.closest).chain(others);
        all.map(|i| (self.all[i].as_path(), self.modified[i]))
    }

    /// How many copies there are besides the closest one.
    pub fn count_others(&self) -> usize {
        self.all.len() - self.in_cleanup.len() - 1
    }
}

/// Files that all have the same content. There are at least two, none of them leads to another one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Twins {
    /// The size of each of them.
    pub size: u64,
    /// The files of Cleanup, by their place in the report.
    pub cleanup: Vec<usize>,
    pub reference: Vec<Twin>,
    /// Whether they were read in full. If not, they only look identical.
    pub is_sure: bool,
}

/// A file of Reference that has a copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Twin {
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    /// In a hidden folder.
    pub in_hidden: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Safe,
    /// At least one file exists nowhere else.
    Keep,
    /// Nothing is known to be missing, but something could not be compared.
    CantTell,
    /// Nothing is known to be missing, but some files have not been read in full yet.
    Unread,
    /// There is no file at all, or nothing was checked.
    Nothing,
}

/// A folder and everything inside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    /// The files that were checked, without the ignored ones.
    pub files: usize,
    pub bytes: u64,
    /// Files that only exist here.
    pub missing: usize,
    pub cant_tell: usize,
    /// Files that have not been read in full yet, and their size.
    pub unread: usize,
    pub unread_bytes: u64,
    /// Files that were not checked. Deleting the folder would delete them too.
    pub ignored: usize,
    /// Files made by the system, which nobody would miss.
    pub leftovers: usize,
    /// Folders of the system, which were not listed.
    pub system: usize,
}

impl Totals {
    /// One file, with what is known of it.
    pub fn of(status: &Status, size: u64) -> Totals {
        let mut totals = Totals::default();
        match status {
            Status::Ignored(_) => totals.ignored = 1,
            Status::Leftover(_) => totals.leftovers = 1,
            Status::System(_) => totals.system = 1,
            _ => (totals.files, totals.bytes) = (1, size),
        }
        match status {
            Status::Safe(_) | Status::Empty => {}
            Status::Ignored(_) | Status::Leftover(_) | Status::System(_) => {}
            Status::Missing | Status::SameFile(_) => totals.missing = 1,
            Status::CantTell(_) => totals.cant_tell = 1,
            Status::Unread => (totals.unread, totals.unread_bytes) = (1, size),
        }
        totals
    }

    /// The files that have a copy, or no content.
    pub fn found(&self) -> usize {
        self.files - self.missing - self.cant_tell - self.unread
    }

    /// Something was not checked, so it has to stay.
    pub fn is_partial(&self) -> bool {
        self.ignored > 0 || self.system > 0
    }

    pub fn answer(&self) -> Answer {
        if self.missing > 0 {
            Answer::Keep
        } else if self.unread > 0 {
            Answer::Unread
        } else if self.cant_tell > 0 {
            Answer::CantTell
        } else if self.files == 0 && (self.is_partial() || self.leftovers == 0) {
            Answer::Nothing
        } else {
            Answer::Safe
        }
    }
}

impl AddAssign for Totals {
    fn add_assign(&mut self, other: Totals) {
        self.files += other.files;
        self.bytes += other.bytes;
        self.missing += other.missing;
        self.cant_tell += other.cant_tell;
        self.unread += other.unread;
        self.unread_bytes += other.unread_bytes;
        self.ignored += other.ignored;
        self.leftovers += other.leftovers;
        self.system += other.system;
    }
}

impl SubAssign for Totals {
    fn sub_assign(&mut self, other: Totals) {
        self.files -= other.files;
        self.bytes -= other.bytes;
        self.missing -= other.missing;
        self.cant_tell -= other.cant_tell;
        self.unread -= other.unread;
        self.unread_bytes -= other.unread_bytes;
        self.ignored -= other.ignored;
        self.leftovers -= other.leftovers;
        self.system -= other.system;
    }
}

/// What [`Report::remove`] has taken away, to put it back.
#[derive(Clone, Debug, Default)]
pub struct Removed {
    /// With the place that each one had.
    files: Vec<(usize, FileResult)>,
    /// The groups that had some of them, as they were.
    twins: Vec<(usize, Vec<Twins>)>,
    cleanup: Vec<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub cleanup: Vec<PathBuf>,
    pub reference: Vec<PathBuf>,
    /// Everything in Cleanup, sorted by path.
    pub files: Vec<FileResult>,
    /// The rules that were used, for [`Status::Ignored`].
    pub rules: Vec<Rule>,
    /// The number and the size of the files of each Reference folder.
    pub reference_totals: Vec<(usize, u64)>,
    /// How many files are directly in each folder of Reference.
    pub reference_folders: BTreeMap<PathBuf, usize>,
    /// How many folders of the system were found, on both sides.
    pub system_folders: usize,
    /// How many files are in hidden folders, on both sides.
    pub hidden_files: usize,
    /// Whether the twins that are all in hidden folders were left out.
    pub skips_hidden: bool,
    /// What exists more than once, when it was asked for. The files that look identical are together: they
    /// can turn out to be several sets, or none.
    pub twins: Vec<Vec<Twins>>,
    /// What could not be read in Reference. It can only make a file look missing, never safe.
    pub reference_problems: Vec<Problem>,
    /// Read during this check, on both sides.
    pub bytes_read: u64,
    /// Not read again, because the files have not changed since an earlier check.
    pub bytes_cached: u64,
    /// Why the cache could not be used. The answers are right all the same.
    pub cache_problem: Option<String>,
}

impl Report {
    pub fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        for file in &self.files {
            totals += file.totals();
        }
        totals
    }

    pub fn learn(&mut self, news: News) {
        match news {
            News::First(first) => *self = *first,
            News::Files(answers) => {
                for (file, status) in answers {
                    self.files[file].status = status;
                }
            }
            News::Twins(from, sets) => {
                let to = self.twins.len().min(from + sets.len());
                self.twins.splice(from..to, sets);
            }
        }
    }

    /// What changes in the answers once these files were copied to Reference. Each one is a file of the
    /// report, and its copy.
    pub fn copied(&self, copies: &[NewCopy]) -> Vec<News> {
        let places: HashMap<usize, &NewCopy> = copies.iter().map(|copy| (copy.0, copy)).collect();
        let mut news = Vec::new();
        let mut answers = Vec::new();
        let mut in_sets = HashSet::new();
        for (group, sets) in self.twins.iter().enumerate() {
            let has_new = |set: &Twins| set.cleanup.iter().any(|file| places.contains_key(file));
            if !sets.iter().any(has_new) {
                continue;
            }
            let mut sets = sets.clone();
            for set in sets.iter_mut().filter(|set| has_new(set)) {
                for file in &set.cleanup {
                    if let Some(copy) = places.get(file) {
                        in_sets.insert(*file);
                        set.reference.push(self.twin_of(copy));
                    }
                }
                set.reference.sort_by(|a, b| a.path.cmp(&b.path));
                let all: Arc<[PathBuf]> = set.reference.iter().map(|t| t.path.clone()).collect();
                let modified: Arc<[_]> = set.reference.iter().map(|t| t.modified).collect();
                for &file in &set.cleanup {
                    let copy = places.get(&file);
                    // The others have the same content only if they were read in full.
                    let is_missing = self.files[file].status == Status::Missing;
                    if set.is_sure && (copy.is_some() || is_missing) {
                        let path = copy.map(|(_, path, _)| path);
                        let closest = all.iter().position(|copy| Some(copy) == path);
                        let copies = Copies {
                            all: all.clone(),
                            modified: modified.clone(),
                            closest: closest.unwrap_or(0),
                            in_cleanup: Arc::default(),
                        };
                        answers.push((file, Status::Safe(copies)));
                    } else if let Some(copy) = copy {
                        answers.push((file, Status::Safe(Copies::only(copy))));
                    }
                }
            }
            news.push(News::Twins(group, vec![sets]));
        }
        let mut alone = Vec::new();
        for copy in copies.iter().filter(|(file, ..)| !in_sets.contains(file)) {
            let file = &copy.0;
            answers.push((*file, Status::Safe(Copies::only(copy))));
            alone.push(vec![Twins {
                size: self.files[*file].size,
                cleanup: vec![*file],
                reference: vec![self.twin_of(copy)],
                is_sure: true,
            }]);
        }
        if !alone.is_empty() {
            news.push(News::Twins(self.twins.len(), alone));
        }
        news.push(News::Files(answers));
        news
    }

    fn twin_of(&self, (_, copy, modified): &NewCopy) -> Twin {
        let around = copy.ancestors().skip(1);
        let mut inside = around.take_while(|folder| !self.reference.iter().any(|r| r == folder));
        let is_hidden = |folder: &Path| {
            folder
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        };
        Twin {
            path: copy.clone(),
            modified: *modified,
            in_hidden: inside.any(is_hidden),
        }
    }

    /// The user has just added this folder to Reference. What it already had is not known.
    pub fn add_reference(&mut self, folder: &Path) {
        let mut totals = (0, 0);
        // A check does not list twice the folders that it contains.
        for i in (0..self.reference.len()).rev() {
            if self.reference[i].starts_with(folder) {
                self.reference.remove(i);
                let (files, bytes) = self.reference_totals.remove(i);
                totals = (totals.0 + files, totals.1 + bytes);
            }
        }
        self.reference.push(folder.to_path_buf());
        self.reference_totals.push(totals);
    }

    /// Counts these new copies in the folders of Reference.
    pub fn count_copies(&mut self, copies: &[NewCopy]) {
        for (file, copy, _) in copies {
            if let Some(folder) = copy.parent() {
                *self
                    .reference_folders
                    .entry(folder.to_path_buf())
                    .or_default() += 1;
            }
            let chosen = self.reference.iter().position(|r| copy.starts_with(r));
            if let Some(totals) = chosen.and_then(|i| self.reference_totals.get_mut(i)) {
                totals.0 += 1;
                totals.1 += self.files[*file].size;
            }
        }
    }

    /// These files of Cleanup, or their copies, are not as they were during the check, for these reasons. They
    /// are not a copy of anything any more, and those that were safe may not be.
    pub fn doubt(&mut self, files: Vec<(usize, String)>) {
        let doubtful: HashSet<usize> = files.iter().map(|(file, _)| *file).collect();
        for (file, why) in files {
            let status = &mut self.files[file].status;
            if matches!(status, Status::Safe(_) | Status::Empty) {
                *status = Status::CantTell(Doubt::NotRead(why));
            }
        }
        for sets in &mut self.twins {
            for set in sets.iter_mut() {
                set.cleanup.retain(|file| !doubtful.contains(file));
            }
            sets.retain(|set| set.cleanup.len() + set.reference.len() > 1);
        }
    }

    /// Forgets these files of Cleanup, which are not there any more, and all that was in these folders.
    pub fn remove(&mut self, gone: &HashSet<usize>, folders: &[PathBuf]) -> Removed {
        let is_gone = |path: &Path| {
            path.ancestors()
                .any(|part| folders.iter().any(|f| f == part))
        };
        let mut now = vec![None; self.files.len()];
        let mut count = 0;
        for (i, file) in self.files.iter().enumerate() {
            if !gone.contains(&i) && (folders.is_empty() || !is_gone(&file.path)) {
                now[i] = Some(count);
                count += 1;
            }
        }
        let mut removed = Removed {
            cleanup: self.cleanup.clone(),
            ..Removed::default()
        };
        let mut files = Vec::with_capacity(count);
        for (i, file) in std::mem::take(&mut self.files).into_iter().enumerate() {
            match now[i] {
                Some(_) => files.push(file),
                None => removed.files.push((i, file)),
            }
        }
        self.files = files;
        for (group, sets) in self.twins.iter_mut().enumerate() {
            let is_less = |set: &Twins| set.cleanup.iter().any(|file| now[*file].is_none());
            if sets.iter().any(is_less) {
                removed.twins.push((group, sets.clone()));
            }
            for set in sets.iter_mut() {
                set.cleanup = set.cleanup.iter().filter_map(|&file| now[file]).collect();
            }
            // One alone is not a copy of anything.
            sets.retain(|set| set.cleanup.len() + set.reference.len() > 1);
        }
        self.cleanup.retain(|folder| !is_gone(folder));
        removed
    }

    /// The opposite of [`Report::remove`], right after it: these files are there again.
    pub fn put_back(&mut self, removed: Removed) {
        // Where each file of now was before.
        let mut before = Vec::with_capacity(self.files.len());
        let mut files = Vec::with_capacity(self.files.len() + removed.files.len());
        let mut kept = std::mem::take(&mut self.files).into_iter();
        for (place, file) in removed.files {
            while files.len() < place
                && let Some(file) = kept.next()
            {
                before.push(files.len());
                files.push(file);
            }
            files.push(file);
        }
        for file in kept {
            before.push(files.len());
            files.push(file);
        }
        self.files = files;
        for set in self.twins.iter_mut().flatten() {
            for file in &mut set.cleanup {
                *file = before[*file];
            }
        }
        for (group, sets) in removed.twins {
            self.twins[group] = sets;
        }
        self.cleanup = removed.cleanup;
    }

    pub fn finish(&mut self, end: End) {
        self.reference_problems = end.reference_problems;
        self.bytes_read = end.bytes_read;
        self.bytes_cached = end.bytes_cached;
        self.cache_problem = end.cache_problem;
    }

    pub fn reference_files(&self) -> usize {
        self.reference_totals.iter().map(|(files, _)| files).sum()
    }

    /// The Reference folders that are inside Cleanup. Deleting the whole Cleanup folder by hand would
    /// delete them.
    pub fn reference_in_cleanup(&self) -> impl Iterator<Item = &Path> {
        let is_inside = |folder: &&PathBuf| self.cleanup.iter().any(|c| folder.starts_with(c));
        self.reference
            .iter()
            .filter(is_inside)
            .map(PathBuf::as_path)
    }

    /// The number and the size of the files of Cleanup that each rule left out.
    pub fn ignored(&self) -> Vec<(&Rule, usize, u64)> {
        let mut ignored: Vec<_> = self.rules.iter().map(|rule| (rule, 0, 0)).collect();
        for file in &self.files {
            if let Status::Ignored(rule) | Status::Leftover(rule) | Status::System(rule) =
                file.status
            {
                ignored[rule].1 += 1;
                ignored[rule].2 += file.size;
            }
        }
        ignored
    }

    /// The totals of every folder of Cleanup, at every level.
    pub fn folders(&self) -> BTreeMap<&Path, Totals> {
        let mut folders: BTreeMap<&Path, Totals> = BTreeMap::new();
        for file in &self.files {
            // What could not be listed can be a folder: it counts against itself too.
            let unknown = matches!(file.status, Status::CantTell(_));
            for folder in file.path.ancestors().skip(usize::from(!unknown)) {
                *folders.entry(folder).or_default() += file.totals();
                if self.cleanup.iter().any(|root| root == folder) {
                    break;
                }
            }
        }
        folders
    }

    /// The folders that are safe to delete, without those inside another one of the list.
    pub fn safe_folders(&self) -> Vec<(&Path, Totals)> {
        let folders = self.folders();
        let is_safe = |path: &Path| {
            folders
                .get(path)
                .is_some_and(|t| t.answer() == Answer::Safe)
        };
        let covered = |path: &Path| {
            let is_root = self.cleanup.iter().any(|root| root == path);
            !is_root && path.parent().is_some_and(is_safe)
        };
        folders
            .iter()
            .filter(|(path, _)| is_safe(path) && !covered(path))
            .map(|(path, totals)| (*path, *totals))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_removed_can_be_put_back() {
        let file = |name: &str| FileResult {
            path: name.into(),
            size: 1,
            modified: None,
            status: Status::Missing,
            in_hidden: false,
        };
        let set = |cleanup: &[usize], references: &[&str]| Twins {
            size: 1,
            cleanup: cleanup.to_vec(),
            reference: references
                .iter()
                .map(|path| Twin {
                    path: path.into(),
                    modified: None,
                    in_hidden: false,
                })
                .collect(),
            is_sure: true,
        };
        let names = ["A/0", "A/1", "A/2", "B/3", "B/4", "B/5"];
        let report = Report {
            cleanup: vec!["A".into(), "B".into()],
            files: names.map(file).to_vec(),
            twins: vec![
                vec![set(&[0, 3], &[]), set(&[1, 5], &["R/1"])],
                vec![],
                vec![set(&[2, 4], &[])],
            ],
            ..Report::default()
        };
        // Every choice of files, with and without a whole folder.
        for choice in 0..1 << names.len() {
            for folders in [vec![], vec![PathBuf::from("B")]] {
                let gone: HashSet<usize> = (0..6).filter(|i| choice >> i & 1 == 1).collect();
                let mut now = report.clone();
                let removed = now.remove(&gone, &folders);
                let left = |i: &usize| {
                    !gone.contains(i) && (folders.is_empty() || names[*i].starts_with('A'))
                };
                assert_eq!(now.files.len(), (0..6).filter(left).count());
                for set in now.twins.iter().flatten() {
                    assert!(set.cleanup.iter().all(|file| *file < now.files.len()));
                }
                now.put_back(removed);
                assert_eq!(format!("{now:?}"), format!("{report:?}"), "{gone:?}");
            }
        }
    }

    #[test]
    fn the_first_suspect_by_path_is_kept() {
        let mut suspect = None;
        let files = [("b", "denied"), ("a", "busy"), ("c", "denied")];
        for (path, reason) in files {
            Suspect::add(&mut suspect, Path::new(path), reason);
        }
        let expected = Suspect {
            path: "a".into(),
            reason: "busy".into(),
            others: 2,
        };
        assert_eq!(suspect.as_deref(), Some(&expected));
        // Another file of Cleanup still has the first answer.
        let before = suspect.clone();
        Suspect::add(&mut suspect, Path::new("0"), "denied");
        assert_eq!(before.as_deref(), Some(&expected));
        assert_eq!(suspect.map(|s| s.others), Some(3));
    }
}
