//! What the window shows after a check: the tree of folders, the filters and the order of the rows.
//!
//! Nothing here draws anything. A file ignored after the check only changes the totals of the folders
//! around it, so going through a long list stays fast.

use std::cell::{OnceCell, RefCell};
use std::cmp::{Ordering, Reverse};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io::ErrorKind;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use sleektwin_core::text::{files as count_files, number, several, size};
use sleektwin_core::{
    Answer, Destination, Doubt, End, FileResult, NewCopy, News, OWN_TRASH, Removed, Report, Rule,
    Status, Totals, Twins,
};

use crate::duplicates::{self, Duplicates, Ground, Kind};
use crate::session::{How, Place, Session, Side, name};
use crate::trash::{Goal, destination};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    Folder(usize),
    File(usize),
    /// Files that have copies in the same places.
    Block(usize),
    /// A folder of a block.
    Inside(usize, usize),
    /// The files that all have one content.
    Set(usize),
    /// One of the places of a block. The items below belong to the one above them, and cannot be selected.
    Place(usize, usize),
    /// How many files a block has.
    Count(usize),
    /// One of the files of a set.
    Copy(usize, usize),
}

impl Item {
    pub fn is_file(self) -> bool {
        matches!(self, Item::File(_) | Item::Set(_))
    }

    /// The one to select, for a line that belongs to another one.
    pub fn owner(self) -> Item {
        match self {
            Item::Place(block, _) | Item::Count(block) => Item::Block(block),
            Item::Copy(set, _) => Item::Set(set),
            _ => self,
        }
    }
}

pub struct Folder {
    pub path: PathBuf,
    pub parent: Option<usize>,
    /// Everything inside, at any level. The files are sorted by path, so they follow each other.
    files: Range<usize>,
    /// Without the files ignored since the check.
    pub totals: Totals,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Filter {
    /// Every file that was checked.
    #[default]
    All,
    Safe,
    Missing,
    CantTell,
    /// Not read in full yet.
    Unread,
    /// With what the system left there.
    Ignored,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sort {
    Name,
    /// The largest first.
    Size,
    /// The newest first.
    Modified,
    /// What needs attention first.
    #[default]
    Status,
}

/// What the user chose to see.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub as_list: bool,
    pub filter: Filter,
    pub name: String,
    pub sort: Sort,
    pub reversed: bool,
    /// The folders that the user opened or closed.
    pub opened: HashMap<usize, bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub item: Item,
    pub depth: usize,
    /// Only for the folders of the tree.
    pub is_open: bool,
}

/// Where the copies of the files of a folder are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Copies {
    /// The smallest folder that contains them all, if it is in Reference.
    pub around: Option<PathBuf>,
    /// The Reference folders that have some of them.
    pub references: Vec<PathBuf>,
    pub folders: usize,
    pub names_differ: usize,
    /// `around` has all these files with the same names, in the same subfolders.
    pub is_same: bool,
}

pub struct Results {
    /// The folders of the check, with what was ignored in them.
    checked: Session,
    /// The folders added to Reference since then that already had files.
    not_scanned: Vec<PathBuf>,
    report: Report,
    /// A folder always comes before those inside it.
    folders: Vec<Folder>,
    /// One for each Cleanup folder, in the order of the user.
    roots: Vec<usize>,
    /// The folder of each file.
    holders: Vec<usize>,
    ignored_since: Vec<bool>,
    since: Since,
    /// In lower case.
    file_names: Vec<String>,
    folder_names: Vec<String>,
    /// The place of each one when they are sorted by name.
    file_order: Vec<usize>,
    folder_order: Vec<usize>,
    bytes_found: u64,
    duplicates: Duplicates,
    copies: RefCell<HashMap<usize, Arc<Copies>>>,
    /// The names of the copies in Reference and of the folders around them, each one once.
    away: OnceCell<HashSet<String>>,
    /// Only during the check.
    first_ranks: Option<Ranks>,
    /// How much of the check was done, from 0 to 1, when the user paused it.
    paused_at: Option<f32>,
    /// The folders of the system, and those of Reference that are in Cleanup. Nothing in them ever goes.
    protected: Vec<bool>,
    /// Where the files of each Cleanup folder go when they are deleted.
    destinations: Vec<(PathBuf, Destination)>,
    ticks: ticks::Both,
}

/// What is needed to make the results again.
pub struct Copy {
    checked: Session,
    not_scanned: Vec<PathBuf>,
    report: Report,
    paused_at: Option<f32>,
    destinations: Vec<(PathBuf, Destination)>,
}

impl Copy {
    /// Some files may not have a copy any more, for these reasons.
    pub fn doubt(&mut self, files: Vec<(usize, String)>) {
        self.report.doubt(files);
    }

    /// Without these files, and without all that was in these folders. Slow, like [`Results::new`].
    pub fn without(mut self, files: &HashSet<usize>, folders: &[PathBuf]) -> (Results, Removed) {
        let mut files = files.clone();
        let all = self.report.files.iter().enumerate();
        // The files of the system went with their folder, and nothing was said of them.
        let leftovers = all.filter(|(_, file)| matches!(file.status, Status::Leftover(_)));
        files.extend(
            leftovers
                .filter(|(_, file)| is_gone(&file.path))
                .map(|(i, _)| i),
        );
        let removed = self.report.remove(&files, folders);
        let chosen = self.checked.folders(Side::Cleanup).iter();
        let gone: Vec<usize> = chosen
            .enumerate()
            .filter(|(_, folder)| folders.contains(&folder.real))
            .map(|(i, _)| i)
            .collect();
        for folder in gone.into_iter().rev() {
            self.checked.remove(Side::Cleanup, folder);
        }
        (self.results(), removed)
    }

    /// With what was taken away just before. Slow too.
    pub fn with(mut self, removed: Removed) -> Results {
        self.report.put_back(removed);
        self.results()
    }

    fn results(self) -> Results {
        Results {
            not_scanned: self.not_scanned,
            paused_at: self.paused_at,
            ..Results::with(self.checked, self.report, self.destinations)
        }
    }
}

fn is_gone(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_err_and(|error| error.kind() == ErrorKind::NotFound)
}

/// Why the results cannot follow a change in what is ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Late {
    /// Some files are not ignored any more, or the folders are others.
    NeverRead,
    /// The check is not finished.
    NotDone,
    /// Copies in Reference do not count any more.
    Copies,
}

/// What is always ignored now, and was not during the check.
#[derive(Default)]
struct Since {
    rules: Vec<String>,
    /// The files of Cleanup that they leave out, and which rule does.
    files: Vec<(usize, usize)>,
    /// Files that have a copy left out in Reference. Without it, they may be missing.
    doubtful: Vec<usize>,
    /// The same for the twins: the files of Cleanup, and how many copies there are in Reference.
    doubtful_twins: Vec<(Vec<usize>, usize)>,
}

/// What needs attention first, as it was at the first answers. The rows stay in that order until the check
/// ends or is paused: they would move under the mouse.
struct Ranks {
    files: Vec<u8>,
    folders: Vec<u8>,
}

impl Results {
    /// Slow with many files, so it is not for the thread of the window.
    pub fn new(checked: Session, report: Report) -> Results {
        let cleanup = checked.folders(Side::Cleanup).iter();
        let destinations = cleanup.map(|folder| (folder.real.clone(), destination(&folder.real)));
        let destinations = destinations.collect();
        Results::with(checked, report, destinations)
    }

    fn with(
        checked: Session,
        report: Report,
        destinations: Vec<(PathBuf, Destination)>,
    ) -> Results {
        let (folders, roots, holders) = tree(&report);
        let file_names: Vec<String> = report.files.iter().map(|f| lower_name(&f.path)).collect();
        let folder_names: Vec<String> = folders.iter().map(|f| lower_name(&f.path)).collect();
        let ignored_since = vec![false; report.files.len()];
        let duplicates = Duplicates::new(Ground {
            report: &report,
            ignored: &ignored_since,
            folders: &folders,
            holders: &holders,
        });
        let mut results = Results {
            ignored_since,
            since: Since::default(),
            duplicates,
            file_order: order(&file_names),
            folder_order: order(&folder_names),
            bytes_found: 0,
            copies: RefCell::default(),
            away: OnceCell::new(),
            first_ranks: None,
            paused_at: None,
            protected: Vec::new(),
            destinations,
            ticks: ticks::Both::default(),
            checked,
            not_scanned: Vec::new(),
            report,
            folders,
            roots,
            holders,
            file_names,
            folder_names,
        };
        for file in 0..results.report.files.len() {
            results.count(file, true);
        }
        results.protect();
        results
    }

    /// With the first answers of a check that goes on.
    pub fn first(checked: Session, report: Report) -> Results {
        let mut results = Results::new(checked, report);
        results.keep_order();
        results
    }

    /// The rows stay in the order of the answers of now.
    fn keep_order(&mut self) {
        let files = self.report.files.iter().map(|f| rank(&f.status));
        let folders = self.folders.iter().map(|f| folder_rank(&f.totals));
        self.first_ranks = Some(Ranks {
            files: files.collect(),
            folders: folders.collect(),
        });
        self.duplicates.keep_order();
    }

    /// The folders to check to go on after a pause.
    pub fn to_resume<'a>(&'a self, now: &'a Session) -> &'a Session {
        let mut files = self.report.files.iter().zip(&self.ignored_since);
        let is_less = files.any(|(file, ignored)| *ignored && file.status == Status::Unread);
        match is_less || now.always != self.checked.always {
            // They do not have to be read any more.
            true => now,
            // As if there was no pause: what is ignored since then can still come back without a new check.
            false => &self.checked,
        }
    }

    /// Takes the place of the results of before a pause. Nothing moves on screen.
    pub fn go_on_from(&mut self, before: &Results) {
        self.keep_order();
        self.paused_at = before.paused_at;
    }

    /// The same file or folder as in other results.
    pub fn find(&self, item: Item, others: &Results) -> Option<Item> {
        let path = others.path(item);
        match item {
            Item::Folder(_) => {
                let place = self.folders.iter().position(|f| f.path == path)?;
                Some(Item::Folder(place))
            }
            Item::File(_) => {
                let files = &self.report.files;
                let place = files.binary_search_by(|f| f.path.as_path().cmp(path));
                place.ok().map(Item::File)
            }
            _ => {
                let grounds = (self.ground(), others.ground());
                self.duplicates.find(item, &others.duplicates, grounds)
            }
        }
    }

    pub fn ground(&self) -> Ground<'_> {
        Ground {
            report: &self.report,
            ignored: &self.ignored_since,
            folders: &self.folders,
            holders: &self.holders,
        }
    }

    pub fn duplicates(&self) -> &Duplicates {
        &self.duplicates
    }

    /// The twins of some groups, from this one on. Returns whether other rows have to be shown.
    pub fn learn_twins(&mut self, from: usize, groups: Vec<Vec<Twins>>) -> bool {
        self.away.take();
        self.report.learn(News::Twins(from, groups.clone()));
        let ground = Ground {
            report: &self.report,
            ignored: &self.ignored_since,
            folders: &self.folders,
            holders: &self.holders,
        };
        let mut has_moved = false;
        for (i, sets) in groups.into_iter().enumerate() {
            has_moved |= self.duplicates.learn(ground, from + i, sets);
        }
        self.ticks.changed();
        has_moved
    }

    /// Whether these results say at least as much as the ones of before a pause.
    pub fn knows_as_much(&self, before: &Results) -> bool {
        self.totals().unread <= before.totals().unread
            && self.duplicates.count_sure() >= before.duplicates.count_sure()
    }

    /// Whether fewer files are safe than before a pause.
    pub fn has_lost_copies(&self, before: &Results) -> bool {
        self.totals().found() < before.totals().found()
    }

    /// The user has just added this folder to Reference, for the copies. What it already had is not known.
    pub fn add_reference(&mut self, place: &Place, had_files: bool) {
        self.checked
            .add(Side::Reference, place.clone(), How::Button);
        self.report.add_reference(&place.real);
        if had_files {
            self.not_scanned.push(place.real.clone());
        }
        self.away.take();
        self.copies.get_mut().clear();
        self.protect();
    }

    /// Whether this folder of Reference has files that were never compared.
    pub fn is_not_scanned(&self, folder: &Path) -> bool {
        self.not_scanned.iter().any(|path| path == folder)
    }

    /// These files, by their place here, now have a copy in Reference.
    pub fn add_copies(&mut self, copies: &[NewCopy]) {
        if copies.is_empty() {
            return;
        }
        let news = self.report.copied(copies);
        self.report.count_copies(copies);
        for news in news {
            match news {
                News::Files(answers) => self.learn(answers),
                News::Twins(from, groups) => _ = self.learn_twins(from, groups),
                News::First(_) => {}
            }
        }
        // The folders of Reference have more files than before.
        let ground = Ground {
            report: &self.report,
            ignored: &self.ignored_since,
            folders: &self.folders,
            holders: &self.holders,
        };
        self.duplicates.follow(ground, &[]);
    }

    /// To make other results from these ones, on another thread.
    pub fn copy(&self) -> Copy {
        Copy {
            checked: self.checked.clone(),
            not_scanned: self.not_scanned.clone(),
            report: self.report.clone(),
            paused_at: self.paused_at,
            destinations: self.destinations.clone(),
        }
    }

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

    /// How many of these files each folder has inside, at any level, and their size.
    pub fn count_inside(&self, files: &HashSet<usize>) -> Vec<(usize, u64)> {
        let mut inside = vec![(0, 0); self.folders.len()];
        for &file in files {
            let mut around = Some(self.holders[file]);
            while let Some(folder) = around {
                inside[folder].0 += 1;
                inside[folder].1 += self.report.files[file].size;
                around = self.folders[folder].parent;
            }
        }
        inside
    }

    /// The Cleanup folders, in the order of the user.
    pub fn roots(&self) -> &[usize] {
        &self.roots
    }

    pub fn folders_inside(&self, folder: usize) -> Vec<usize> {
        // A folder always comes before those inside it.
        let folders = folder + 1..self.folders.len();
        folders
            .filter(|child| self.folders[*child].parent == Some(folder))
            .collect()
    }

    /// Some copies of a file, with their dates, without those that go too.
    pub fn copies_that_stay(
        &self,
        file: usize,
        goes: &HashSet<usize>,
        most: usize,
    ) -> Vec<(PathBuf, Option<SystemTime>)> {
        let Some(set) = self.duplicates.set_of(file) else {
            return Vec::new();
        };
        let ground = self.ground();
        let copies = self
            .duplicates
            .copies(set, ground)
            .zip(self.duplicates.modified(set, ground));
        let stays =
            copies.filter(|((_, _, id), _)| id.is_none_or(|id| id != file && !goes.contains(&id)));
        stays
            .take(most)
            .map(|((_, path, _), date)| (path.to_path_buf(), date))
            .collect()
    }

    /// The files of an item, or all of them.
    fn files_of(&self, item: Option<Item>) -> Range<usize> {
        match item {
            None => 0..self.report.files.len(),
            Some(Item::Folder(folder)) => self.folders[folder].files.clone(),
            Some(Item::File(file)) => file..file + 1,
            Some(_) => 0..0,
        }
    }

    /// The files that can be copied to Reference.
    pub fn missing(&self, item: Option<Item>) -> Vec<usize> {
        let is_missing = |file: &usize| {
            let status = &self.report.files[*file].status;
            matches!(status, Status::Missing | Status::SameFile(_))
                && !self.ignored_since[*file]
                && !self.is_kept(Item::File(*file))
        };
        self.files_of(item).filter(is_missing).collect()
    }

    /// What to say of a missing file. Not that it is the only copy: there may be others elsewhere.
    pub fn missing_note(&self, file: usize) -> String {
        match self.duplicates.others_in_cleanup(file, self.ground()) {
            0 => "Not in Reference.".into(),
            1 => "Not in Reference. 1 other copy in Cleanup.".into(),
            n => {
                let others = number(n as u64);
                format!("Not in Reference. {others} other copies in Cleanup.")
            }
        }
    }

    /// The files that could not be read.
    pub fn unreadable(&self, item: Option<Item>) -> usize {
        let is_unreadable = |file: &usize| {
            let status = &self.report.files[*file].status;
            matches!(status, Status::CantTell(_)) && !self.ignored_since[*file]
        };
        self.files_of(item).filter(is_unreadable).count()
    }

    /// How many files of an item can be copied to Reference.
    pub fn count_missing(&self, item: Item) -> usize {
        match item {
            Item::Folder(folder) => self.folders[folder].totals.missing,
            Item::File(_) => self.missing(Some(item)).len(),
            _ => 0,
        }
    }

    /// The final answers of some files.
    pub fn learn(&mut self, answers: Vec<(usize, Status)>) {
        self.away.take();
        for (file, status) in answers {
            self.count(file, false);
            self.report.files[file].status = status;
            self.count(file, true);
            let mut around = Some(self.holders[file]);
            while let Some(folder) = around {
                self.copies.get_mut().remove(&folder);
                around = self.folders[folder].parent;
            }
        }
        self.ticks.changed();
    }

    pub fn finish(&mut self, end: End) {
        self.report.finish(end);
        self.first_ranks = None;
        self.duplicates.end_order();
        self.paused_at = None;
    }

    /// The files that are still unread stay so. `done` goes from 0 to 1.
    pub fn pause(&mut self, done: f32) {
        self.first_ranks = None;
        self.duplicates.end_order();
        self.paused_at = Some(done);
    }

    /// How much was done before the pause.
    pub fn paused_at(&self) -> Option<f32> {
        self.paused_at
    }

    pub fn is_checking(&self) -> bool {
        self.first_ranks.is_some()
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    pub fn file(&self, file: usize) -> &FileResult {
        &self.report.files[file]
    }

    pub fn folder(&self, folder: usize) -> &Folder {
        &self.folders[folder]
    }

    pub fn path(&self, item: Item) -> &Path {
        match item {
            Item::Folder(folder) => &self.folders[folder].path,
            Item::File(file) => &self.report.files[file].path,
            Item::Set(set) => {
                // The one of Cleanup, if there is one: Reference is often on a slower drive.
                let copies = || self.duplicates.copies(set, self.ground());
                let ours = copies().find(|(side, ..)| *side == Side::Cleanup);
                ours.or_else(|| copies().next())
                    .map_or(Path::new(""), |(_, path, _)| path)
            }
            // They have several.
            _ => Path::new(""),
        }
    }

    /// A folder chosen by the user. It can be removed from the list, but not ignored.
    pub fn is_root(&self, item: Item) -> bool {
        matches!(item, Item::Folder(folder) if self.folders[folder].parent.is_none())
    }

    pub fn root_totals(&self, root: &Path) -> Option<Totals> {
        let mut roots = self.roots.iter().map(|root| &self.folders[*root]);
        Some(roots.find(|folder| folder.path == root)?.totals)
    }

    pub fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        for &root in &self.roots {
            totals += self.folders[root].totals;
        }
        totals
    }

    /// Adds a file to the folders around it, or removes it.
    fn count(&mut self, file: usize, add: bool) {
        let result = &self.report.files[file];
        let ignored = self.ignored_since[file];
        let totals = match ignored {
            true => Totals::of(&Status::Ignored(0), 0),
            false => result.totals(),
        };
        if !ignored && matches!(result.status, Status::Safe(_)) {
            match add {
                true => self.bytes_found += result.size,
                false => self.bytes_found -= result.size,
            }
        }
        let mut around = Some(self.holders[file]);
        while let Some(folder) = around {
            let folder = &mut self.folders[folder];
            match add {
                true => folder.totals += totals,
                false => folder.totals -= totals,
            }
            around = folder.parent;
        }
    }

    /// Follows what is ignored now. Returns false when only a new check can answer.
    pub fn follow(&mut self, now: &Session) -> bool {
        let Ok((since, ignored)) = self.look_ahead(now) else {
            return false;
        };
        if let Some(since) = since {
            self.since = since;
        }
        let mut changed = Vec::new();
        for (file, ignored) in ignored.into_iter().enumerate() {
            if ignored != self.ignored_since[file] {
                self.count(file, false);
                self.ignored_since[file] = ignored;
                self.count(file, true);
                changed.push(file);
            }
        }
        if !changed.is_empty() {
            let ground = Ground {
                report: &self.report,
                ignored: &self.ignored_since,
                folders: &self.folders,
                holders: &self.holders,
            };
            self.duplicates.follow(ground, &changed);
            self.ticks.changed();
        }
        self.copies.get_mut().clear();
        true
    }

    /// Why only a new check can answer, if this is what is ignored.
    pub fn needs_check(&self, now: &Session) -> Option<Late> {
        self.look_ahead(now).err()
    }

    /// The rules added since the check, when they are not those of now, and the ignored files.
    fn look_ahead(&self, now: &Session) -> Result<(Option<Since>, Vec<bool>), Late> {
        if !self.checked.answers_for(now) {
            return Err(Late::NeverRead);
        }
        let always = &now.always.added;
        let rules = always
            .iter()
            .filter(|rule| !self.checked.always.added.contains(rule));
        let rules: Vec<String> = rules.cloned().collect();
        let mut new = None;
        if rules != self.since.rules {
            // The answers that are still to come do not know about it.
            if self.is_checking() || self.report.files.iter().any(|f| f.status == Status::Unread) {
                return Err(Late::NotDone);
            }
            new = Some(self.left_out_since(rules));
        }
        let since = new.as_ref().unwrap_or(&self.since);
        let mut ignored = vec![false; self.report.files.len()];
        for &(file, _) in &since.files {
            ignored[file] = true;
        }
        for folder in now.folders(Side::Cleanup) {
            for path in folder.ignored.iter().map(|i| folder.real.join(&i.path)) {
                for file in self.files_in(&path) {
                    ignored[file] = !is_left_out(&self.report.files[file].status);
                }
            }
        }
        let is_doubtful = since.doubtful.iter().any(|&file| !ignored[file]);
        let mut twins = since.doubtful_twins.iter();
        let has_twins = |(ours, theirs): &(Vec<usize>, usize)| {
            ours.iter().filter(|&&file| !ignored[file]).count() + theirs > 1
        };
        match is_doubtful || twins.any(has_twins) {
            true => Err(Late::Copies),
            false => Ok((new, ignored)),
        }
    }

    /// What these rules leave out of the results.
    fn left_out_since<'a>(&'a self, texts: Vec<String>) -> Since {
        let rules = texts.iter().enumerate();
        let rules = rules.filter_map(|(i, text)| Some((i, Rule::new(text).ok()?.resolved())));
        let rules: Vec<(usize, Rule)> = rules.collect();
        let mut since = Since {
            rules: texts,
            ..Since::default()
        };
        if rules.is_empty() {
            return since;
        }
        for (i, rule) in &rules {
            let files = self.covered_by(rule).into_iter();
            let files = files.filter(|&file| !is_left_out(&self.report.files[file].status));
            since.files.extend(files.map(|file| (file, *i)));
        }
        since.files.sort_unstable();
        since.files.dedup_by_key(|(file, _)| *file);
        // The user sees this while typing, and most of the rules have nothing to do with Reference.
        let names = self.names_away();
        if !names
            .iter()
            .any(|name| rules.iter().any(|(_, rule)| rule.may_match(name)))
        {
            return since;
        }
        // Thousands of files are in the same folder: what is around them is only looked at once.
        let mut folders: HashMap<&OsStr, bool> = HashMap::new();
        let mut is_covered = |copy: &'a Path| {
            let around = copy.parent().unwrap_or(copy);
            let is_inside = folders.entry(around.as_os_str()).or_insert_with(|| {
                let mut inside = around.ancestors().take_while(|f| !self.is_reference(f));
                inside.any(|folder| rules.iter().any(|(_, rule)| rule.matches(folder, false)))
            });
            *is_inside || rules.iter().any(|(_, rule)| rule.matches(copy, true))
        };
        for (i, file) in self.report.files.iter().enumerate() {
            if let Status::Safe(copies) = &file.status {
                let mut copies = std::iter::once(copies.closest()).chain(copies.others());
                if copies.any(&mut is_covered) {
                    since.doubtful.push(i);
                }
            }
        }
        for set in self.report.twins.iter().flatten() {
            if set.reference.iter().any(|twin| is_covered(&twin.path)) {
                let twins = (set.cleanup.clone(), set.reference.len());
                since.doubtful_twins.push(twins);
            }
        }
        since
    }

    /// It takes some time, but only once.
    pub fn names_away(&self) -> &HashSet<String> {
        self.away.get_or_init(|| {
            let safe = self
                .report
                .files
                .iter()
                .filter_map(|file| match &file.status {
                    Status::Safe(copies) => Some(copies),
                    _ => None,
                });
            let safe =
                safe.flat_map(|copies| std::iter::once(copies.closest()).chain(copies.others()));
            let twins = self.report.twins.iter().flatten();
            let twins = twins.flat_map(|set| set.reference.iter().map(|twin| twin.path.as_path()));
            let mut names = HashSet::new();
            let mut folders = HashSet::new();
            for path in safe.chain(twins) {
                names.insert(path.file_name().unwrap_or_default());
                let around = path.parent().into_iter().flat_map(Path::ancestors);
                for folder in around {
                    if !folders.insert(folder.as_os_str()) || self.is_reference(folder) {
                        break;
                    }
                    names.insert(folder.file_name().unwrap_or_default());
                }
            }
            names
                .iter()
                .map(|name| name.to_string_lossy().into_owned())
                .collect()
        })
    }

    /// One of the folders chosen by the user.
    fn is_reference(&self, folder: &Path) -> bool {
        self.report.reference.iter().any(|chosen| chosen == folder)
    }

    /// The files of Cleanup that this rule leaves out, even if another one does too.
    fn covered_by(&self, rule: &Rule) -> Vec<usize> {
        // A folder always comes before those inside it. The chosen ones are always listed.
        let mut covered = vec![false; self.folders.len()];
        for (i, folder) in self.folders.iter().enumerate() {
            covered[i] = folder
                .parent
                .is_some_and(|parent| covered[parent] || rule.matches(&folder.path, false));
        }
        let files = self.report.files.iter().enumerate();
        let files = files.filter(|(i, file)| {
            !matches!(file.status, Status::System(_))
                && (covered[self.holders[*i]] || rule.matches(&file.path, true))
        });
        files.map(|(i, _)| i).collect()
    }

    /// The rule that ignores this file, or all the files of this folder.
    pub fn rule_of(&self, item: Item) -> Option<String> {
        let of_file = |file: usize| match self.report.files[file].status {
            Status::Ignored(rule) => Some(self.report.rules[rule].text()),
            _ => {
                let files = &self.since.files;
                let place = files.binary_search_by_key(&file, |(file, _)| *file).ok()?;
                Some(self.since.rules[files[place].1].as_str())
            }
        };
        match item {
            Item::File(file) => of_file(file).map(String::from),
            Item::Folder(folder) => {
                let mut files = self.folders[folder].files.clone();
                let rule = of_file(files.next()?)?;
                files
                    .all(|file| of_file(file) == Some(rule))
                    .then(|| rule.into())
            }
            _ => None,
        }
    }

    /// A folder of the system: it looks like a file here, because nothing is known of what is inside.
    pub fn is_system(&self, item: Item) -> bool {
        matches!(item, Item::File(file) if matches!(self.report.files[file].status, Status::System(_)))
    }

    /// The folder where SleekTwin puts the deleted files, on a drive without a Recycle Bin.
    pub fn is_own_trash(&self, item: Item) -> bool {
        self.is_system(item) && name(self.path(item)) == OWN_TRASH
    }

    /// How many files of Cleanup this rule leaves out.
    pub fn count_covered(&self, rule: &Rule) -> usize {
        self.covered_by(&rule.resolved()).len()
    }

    /// The file with this path, or all those inside.
    fn files_in(&self, path: &Path) -> Range<usize> {
        let files = &self.report.files;
        let start = files.partition_point(|file| file.path.as_path() < path);
        start..start + files[start..].partition_point(|file| file.path.starts_with(path))
    }

    /// How many files are ignored at this path. It must be one of the ignored paths.
    pub fn ignored_at(&self, path: &Path) -> usize {
        self.files_in(path).len()
    }

    fn is_shown(&self, file: usize, filter: Filter) -> bool {
        let status = match self.ignored_since[file] {
            true => &Status::Ignored(0),
            false => &self.report.files[file].status,
        };
        let is = match status {
            Status::Safe(_) | Status::Empty => Filter::Safe,
            Status::Missing | Status::SameFile(_) => Filter::Missing,
            Status::CantTell(_) => Filter::CantTell,
            Status::Unread => Filter::Unread,
            Status::Ignored(_) | Status::Leftover(_) | Status::System(_) => Filter::Ignored,
        };
        is == filter || filter == Filter::All && is != Filter::Ignored
    }

    /// The files that the filters let through, even in a folder that is closed.
    fn shown_files(&self, view: &View) -> Vec<usize> {
        let text = view.name.trim().to_lowercase();
        // A folder with that name is shown with everything inside.
        let mut in_folder = vec![text.is_empty(); self.folders.len()];
        for (i, folder) in self.folders.iter().enumerate() {
            let above = folder.parent.is_some_and(|parent| in_folder[parent]);
            in_folder[i] = above || self.folder_names[i].contains(&text);
        }
        let is_shown = |file: usize| {
            self.is_shown(file, view.filter)
                && (in_folder[self.holders[file]] || self.file_names[file].contains(&text))
        };
        (0..self.holders.len()).filter(|f| is_shown(*f)).collect()
    }

    pub fn rows(&self, view: &View) -> Vec<Row> {
        let mut shown = self.shown_files(view);
        if view.as_list {
            self.sort_files(&mut shown, view);
            let row = |file| Row {
                item: Item::File(file),
                depth: 0,
                is_open: false,
            };
            return shown.into_iter().map(row).collect();
        }

        let mut inside = vec![Inside::default(); self.folders.len()];
        for file in shown {
            inside[self.holders[file]].files.push(file);
            inside[self.holders[file]].count += 1;
        }
        for folder in (0..self.folders.len()).rev() {
            if let Some(parent) = self.folders[folder].parent
                && inside[folder].count > 0
            {
                inside[parent].count += inside[folder].count;
                inside[parent].folders.push(folder);
            }
        }
        let everything = view.filter == Filter::All && view.name.trim().is_empty();
        let mut roots = self.roots.clone();
        roots.retain(|root| everything || inside[*root].count > 0);
        self.sort_folders(&mut roots, view);
        let mut rows = Vec::new();
        // What is left to show, the next one at the end.
        let mut next: Vec<(Item, usize)> = Vec::new();
        next.extend(roots.into_iter().rev().map(|f| (Item::Folder(f), 0)));
        while let Some((item, depth)) = next.pop() {
            let mut row = Row {
                item,
                depth,
                is_open: false,
            };
            if let Item::Folder(id) = item {
                let folder = &self.folders[id];
                let whole = match view.filter {
                    Filter::Ignored => folder.files.len(),
                    _ => folder.totals.files,
                };
                // The largest folder that is an answer by itself stays closed.
                row.is_open = view.opened.get(&id).copied().unwrap_or(match everything {
                    true => folder.parent.is_none(),
                    false => inside[id].count < whole,
                });
            }
            rows.push(row);
            if let Item::Folder(folder) = item
                && row.is_open
            {
                let Inside { files, folders, .. } = &mut inside[folder];
                self.sort_folders(folders, view);
                self.sort_files(files, view);
                next.extend(files.iter().rev().map(|f| (Item::File(*f), depth + 1)));
                next.extend(folders.iter().rev().map(|f| (Item::Folder(*f), depth + 1)));
            }
        }
        rows
    }

    fn sort_files(&self, files: &mut [usize], view: &View) {
        let by_name = |file: usize| self.file_order[file];
        let file = |file: usize| &self.report.files[file];
        let rank = |id: usize| match &self.first_ranks {
            Some(ranks) => ranks.files[id],
            None => rank(&file(id).status),
        };
        match view.sort {
            Sort::Name => files.sort_unstable_by_key(|f| by_name(*f)),
            Sort::Size => files.sort_unstable_by_key(|f| (Reverse(file(*f).size), by_name(*f))),
            Sort::Modified => {
                files.sort_unstable_by_key(|f| (Reverse(file(*f).modified), by_name(*f)));
            }
            Sort::Status => files.sort_unstable_by_key(|f| (rank(*f), by_name(*f))),
        }
        if view.reversed {
            files.reverse();
        }
    }

    fn sort_folders(&self, folders: &mut [usize], view: &View) {
        let by_name = |folder: usize| self.folder_order[folder];
        let totals = |folder: usize| self.folders[folder].totals;
        match view.sort {
            // A folder has no date of its own here.
            Sort::Name | Sort::Modified => folders.sort_unstable_by_key(|f| by_name(*f)),
            Sort::Size => {
                folders.sort_unstable_by_key(|f| (Reverse(totals(*f).bytes), by_name(*f)));
            }
            Sort::Status => folders.sort_unstable_by_key(|f| {
                let rank = match &self.first_ranks {
                    Some(ranks) => ranks.folders[*f],
                    None => folder_rank(&totals(*f)),
                };
                (rank, by_name(*f))
            }),
        }
        if view.reversed && view.sort != Sort::Modified {
            folders.reverse();
        }
    }

    pub fn copies(&self, folder: usize) -> Arc<Copies> {
        if let Some(copies) = self.copies.borrow().get(&folder) {
            return copies.clone();
        }
        let copies = Arc::new(self.find_copies(&self.folders[folder]));
        self.copies.borrow_mut().insert(folder, copies.clone());
        copies
    }

    fn find_copies(&self, folder: &Folder) -> Copies {
        let mut copies = Copies::default();
        let mut parents: HashSet<&Path> = HashSet::new();
        let mut last = Path::new("");
        // The folder that has the same content as this one, as long as no file says otherwise.
        let mut twin: Option<&Path> = None;
        let mut is_same = true;
        for file in folder.files.clone().filter(|f| !self.ignored_since[*f]) {
            let file = &self.report.files[file];
            let copy = match &file.status {
                Status::Safe(copies) => copies.closest(),
                Status::Empty | Status::Ignored(_) | Status::Leftover(_) | Status::System(_) => {
                    continue;
                }
                Status::Missing | Status::SameFile(_) | Status::CantTell(_) | Status::Unread => {
                    is_same = false;
                    continue;
                }
            };
            copies.names_differ += usize::from(copy.file_name() != file.path.file_name());
            let inside = file.path.strip_prefix(&folder.path).unwrap_or(&file.path);
            if is_same {
                let there = twin.or_else(|| copy.ancestors().nth(inside.components().count()));
                is_same = there.is_some_and(|there| copy.strip_prefix(there) == Ok(inside));
                twin = there;
            }
            let Some(parent) = copy.parent().filter(|parent| *parent != last) else {
                continue; // In the same folder as the one before, which is the most common.
            };
            last = parent;
            if !parents.insert(parent) {
                continue;
            }
            let around = copies.around.get_or_insert_with(|| parent.to_path_buf());
            while !parent.starts_with(&*around) && around.pop() {}
            let mut references = self.report.reference.iter();
            if let Some(reference) = references.find(|r| parent.starts_with(r))
                && !copies.references.contains(reference)
            {
                copies.references.push(reference.clone());
            }
        }
        let is_in_reference = |path: &Path| {
            let mut references = self.report.reference.iter();
            references.any(|reference| path.starts_with(reference))
        };
        copies.folders = parents.len();
        copies.around = copies.around.filter(|around| is_in_reference(around));
        if let Some(twin) = twin.filter(|twin| is_same && is_in_reference(twin)) {
            copies.is_same = true;
            copies.around = Some(twin.to_path_buf());
        }
        copies
    }

    /// The answer for everything, in a few words, then in numbers.
    pub fn headline(&self) -> (String, String) {
        let totals = self.totals();
        let Totals {
            files,
            missing,
            cant_tell,
            unread,
            ..
        } = totals;
        let is = |count| if count == 1 { "is" } else { "are" };
        let headline = match totals.answer() {
            Answer::Unread => self.headline_so_far(),
            Answer::Keep | Answer::CantTell if unread > 0 => self.headline_so_far(),
            Answer::Keep => format!("{} {} not in Reference", count_files(missing), is(missing)),
            Answer::CantTell => format!("{} could not be checked", count_files(cant_tell)),
            // The ignored files may exist nowhere else.
            Answer::Safe if totals.is_partial() => "Everything left is in Reference".into(),
            Answer::Safe => "Everything is in Reference".into(),
            Answer::Nothing if totals.is_partial() => "Everything is ignored".into(),
            Answer::Nothing => "There are no files in Cleanup".into(),
        };
        if unread > 0 {
            let percents = (self.paused_at.unwrap_or_default() * 100.) as u32;
            let left = count_files(unread);
            return (
                headline,
                format!("Paused at {percents}%. {left} left to check."),
            );
        }
        let mut numbers = format!(
            "{} of {} found",
            number(totals.found() as u64),
            number(files as u64)
        );
        if cant_tell > 0 && missing > 0 {
            numbers += &format!(", {} could not be checked", number(cant_tell as u64));
        }
        if totals.is_partial() {
            let ignored = self.counts(Filter::Ignored);
            numbers += &format!(", {} ignored", number(ignored as u64));
        }
        numbers += ".";
        if self.bytes_found > 0 {
            numbers += &format!(" {} can be freed.", size(self.bytes_found));
        }
        (headline, numbers)
    }

    /// The answer before the end of the check. It can only get worse.
    pub fn headline_so_far(&self) -> String {
        match self.totals().missing {
            0 => "Nothing is missing so far".into(),
            1 => "1 file is not in Reference so far".into(),
            n => format!("{} are not in Reference so far", count_files(n)),
        }
    }

    pub fn counts(&self, filter: Filter) -> usize {
        let totals = self.totals();
        match filter {
            Filter::All => totals.files,
            Filter::Safe => totals.found(),
            Filter::Missing => totals.missing,
            Filter::CantTell => totals.cant_tell,
            Filter::Unread => totals.unread,
            Filter::Ignored => totals.ignored + totals.leftovers + totals.system,
        }
    }

    /// The Reference folders inside this one: deleting it whole would delete them.
    pub fn reference_inside(&self, folder: usize) -> impl Iterator<Item = &Path> {
        let around = &self.folders[folder].path;
        let inside = self.report.reference_in_cleanup();
        inside.filter(move |reference| reference.starts_with(around))
    }

    /// Whether nothing stays in a folder when this many files go.
    pub fn is_whole(&self, folder: usize, goes: usize) -> bool {
        let totals = self.folder(folder).totals;
        goes == totals.files
            && totals.ignored + totals.system == 0
            && self.reference_inside(folder).next().is_none()
    }

    /// It is in a Reference folder, which is itself in Cleanup.
    pub fn is_kept(&self, item: Item) -> bool {
        let path = self.path(item);
        // Cleanup can also be inside Reference: nothing protects its files then.
        let mut kept = self.report.reference_in_cleanup();
        kept.any(|reference| path.starts_with(reference))
    }

    pub fn answer(&self, item: Item) -> (Tone, String) {
        if !matches!(item, Item::Folder(_) | Item::File(_)) {
            return self.duplicate_answer(item);
        }
        if self.is_kept(item) {
            return (Tone::Quiet, "In Reference".into());
        }
        let file = match item {
            Item::Folder(folder) => {
                let totals = &self.folders[folder].totals;
                let kept: Vec<&Path> = self.reference_inside(folder).collect();
                return match (totals.answer(), &kept[..]) {
                    (Answer::Safe, [kept]) => {
                        (Tone::Partly, format!("✓ Safe, keep {}", name(kept)))
                    }
                    (Answer::Safe, [_, _, ..]) => {
                        let kept = several(kept.len(), "folder");
                        (Tone::Partly, format!("✓ Safe, keep {kept}"))
                    }
                    (Answer::Unread, _) if self.is_checking() => {
                        let read = totals.bytes - totals.unread_bytes;
                        let answer = match read as u128 * 100 / u128::from(totals.bytes.max(1)) {
                            0 => "Checking…".into(),
                            percents => format!("Checking… {percents}%"),
                        };
                        (Tone::Quiet, answer)
                    }
                    _ => folder_answer(totals),
                };
            }
            Item::File(file) if self.ignored_since[file] => &Status::Ignored(0),
            Item::File(file) => &self.report.files[file].status,
            _ => return self.duplicate_answer(item),
        };
        let (tone, text) = match file {
            Status::Safe(_) | Status::Empty => (Tone::Safe, "✓ Safe to delete"),
            Status::Missing => (Tone::Missing, "! Missing"),
            Status::SameFile(_) => (Tone::Missing, "! Same file"),
            Status::CantTell(_) => (Tone::Unknown, "? Can’t tell"),
            Status::Unread if self.is_checking() => (Tone::Quiet, "Checking…"),
            Status::Unread => (Tone::Unknown, "Not checked"),
            Status::Ignored(_) => (Tone::Partly, "Ignored by you"),
            Status::Leftover(_) => (Tone::Quiet, "System leftover"),
            Status::System(_) if self.is_own_trash(item) => (Tone::Quiet, "To delete yourself"),
            Status::System(_) => (Tone::Quiet, "System folder"),
        };
        (tone, text.into())
    }

    /// What can be done with the copies of a file.
    fn duplicate_answer(&self, item: Item) -> (Tone, String) {
        let (duplicates, ground) = (&self.duplicates, self.ground());
        let waiting = match self.is_checking() {
            true => (Tone::Quiet, "Checking…".to_string()),
            false => (Tone::Unknown, "Not checked".into()),
        };
        let kept = (Tone::Kept, "Always kept".to_string());
        // Nothing says yet which one.
        let one = (Tone::Unknown, "Keep one".to_string());
        let safe = |files: usize| (Tone::Safe, format!("✓ {} safe", count_files(files)));
        match item {
            Item::Place(block, place) => {
                let content = duplicates.content(block, ground);
                match (content.places.get(place), duplicates.kind(block)) {
                    (None, _) => waiting,
                    (Some(place), _) if place.side == Side::Reference => kept,
                    _ if !duplicates.is_sure(block) => waiting,
                    (_, Kind::Cleanup) => one,
                    // The other window says the same thing of this folder.
                    (Some(place), _) if place.is_whole() => match place.folder {
                        Some(folder) => self.answer(Item::Folder(folder)),
                        None => safe(place.files),
                    },
                    (Some(place), _) => safe(place.files),
                }
            }
            Item::Inside(block, folder) => match duplicates.kind(block) {
                Kind::Reference => kept,
                _ if !duplicates.is_sure_inside(block, folder, ground) => waiting,
                Kind::Cleanup => one,
                Kind::Both => safe(duplicates.inside(block, folder, ground).files),
            },
            Item::Copy(set, copy) => {
                let mut copies = duplicates.copies(set, ground);
                match copies.nth(copy) {
                    Some((Side::Reference, ..)) => kept,
                    _ => self.duplicate_answer(Item::Set(set)),
                }
            }
            Item::Set(set) => match duplicates.kind_of_set(set) {
                Some(Kind::Reference) => kept,
                Some(_) if !duplicates.set(set).is_sure => waiting,
                Some(Kind::Cleanup) => one,
                Some(Kind::Both) => (Tone::Safe, "✓ Safe to delete".into()),
                None => waiting,
            },
            _ => (Tone::Quiet, String::new()),
        }
    }

    pub fn duplicate_rows(&self, view: &duplicates::View, text: &str) -> Vec<Row> {
        self.duplicates.rows(view, text, self.ground())
    }

    /// What the window for duplicates says, in a few words, then what there is to add.
    pub fn duplicates_headline(&self) -> (String, String) {
        let gain = self.duplicates.gain;
        let is_paused = self.paused_at.is_some();
        let so_far = if self.is_checking() || is_paused {
            " so far"
        } else {
            ""
        };
        let title = match gain {
            0 if self.duplicates.is_empty() => format!("Nothing exists more than once{so_far}"),
            0 => format!("Nothing can be freed{so_far}"),
            _ => format!("{} can be freed{so_far}", size(gain)),
        };
        let note = match self.paused_at {
            Some(done) => format!("Paused at {}%.", (done * 100.) as u32),
            None if self.duplicates.is_empty() => {
                "Files are compared by content, whatever their names.".into()
            }
            None => "One copy of everything always stays.".into(),
        };
        (title, note)
    }

    /// What the Reference column says. `session` gives the paths as the user knows them.
    pub fn twin(&self, item: Item, session: &Session) -> Twin {
        match item {
            Item::Folder(folder) => self.folder_twin(folder, session),
            Item::File(file) => self.file_twin(file, session),
            _ => Twin::default(),
        }
    }

    fn file_twin(&self, file: usize, session: &Session) -> Twin {
        let result = &self.report.files[file];
        let ignored = self.ignored_since[file];
        let note = match &result.status {
            Status::Safe(copies) => {
                let copy = copies.closest();
                let same_name = copy.file_name() == result.path.file_name();
                let folder = copy.parent().unwrap_or(copy);
                return Twin {
                    sign: if same_name { "=" } else { "≈" },
                    name: name(copy),
                    note: place(session, Side::Reference, folder),
                    differs: if same_name { "" } else { "name differs" }.into(),
                    path: Some(copy.to_path_buf()),
                    others: copies.count_others(),
                    ..Twin::default()
                };
            }
            Status::SameFile(_) => "This very file, through another path".into(),
            Status::Empty => "Empty, nothing to lose".into(),
            Status::Missing => "No copy found".into(),
            Status::CantTell(Doubt::NotRead(reason)) => reason.clone(),
            Status::CantTell(Doubt::CouldBe(_)) => "Not compared".into(),
            Status::Unread => "Looks identical".into(),
            Status::Ignored(_) => "Not checked".into(),
            Status::Leftover(_) => "Goes with its folder".into(),
            Status::System(_) => "Never deleted".into(),
        };
        let unknown = matches!(result.status, Status::CantTell(_)) && !ignored;
        Twin {
            sign: if unknown { "?" } else { "" },
            note,
            ..Twin::default()
        }
    }

    /// The copies of a file, after the one that `twin` gives.
    pub fn other_copies(&self, item: Item) -> impl Iterator<Item = &Path> {
        let copies = match item {
            Item::File(file) => match &self.report.files[file].status {
                Status::Safe(copies) => Some(copies),
                _ => None,
            },
            _ => None,
        };
        copies.into_iter().flat_map(|copies| copies.others())
    }

    fn folder_twin(&self, folder: usize, session: &Session) -> Twin {
        let totals = self.folders[folder].totals;
        if totals.unread > 0 {
            // Said once everything is read. Until then, it would change all the time.
            return Twin {
                sign: if totals.missing > 0 { "≠" } else { "" },
                ..Twin::default()
            };
        }
        let copies = self.copies(folder);
        let sign = match totals.answer() {
            Answer::Keep => "≠",
            Answer::CantTell => "?",
            Answer::Safe if copies.is_same => "=",
            Answer::Safe if copies.folders > 0 => "≈",
            Answer::Safe | Answer::Nothing | Answer::Unread => "",
        };
        if copies.folders == 0 {
            let note = match totals.files {
                0 => "Not checked",
                _ if totals.missing > 0 => "No copy found",
                _ if totals.cant_tell > 0 => "Could not be checked",
                _ => "Empty files, nothing to lose",
            };
            return Twin {
                sign,
                note: note.into(),
                ..Twin::default()
            };
        }
        let around = copies.around.as_ref().map(|around| session.shown(around));
        let (before, name) = match &around {
            Some(around) => (before(around), name(around)),
            None => {
                let names = copies.references.iter().map(|r| name(&session.shown(r)));
                (String::new(), names.collect::<Vec<_>>().join(", "))
            }
        };
        let note = match copies.is_same {
            true => "same structure and names".into(),
            false if copies.folders == 1 => "in this folder".into(),
            false if copies.around.is_none() => several(copies.folders, "folder"),
            false => format!("in {}", several(copies.folders, "subfolder")),
        };
        let differs = match copies.names_differ {
            0 => String::new(),
            n => format!("{} renamed", number(n as u64)),
        };
        Twin {
            sign,
            before,
            name,
            note,
            differs,
            path: copies.around.clone(),
            others: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Safe,
    /// Safe, except for the files that the user ignores.
    Partly,
    Missing,
    Unknown,
    Quiet,
    /// In Reference.
    Kept,
}

/// The other side of a row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Twin {
    pub sign: &'static str,
    /// The start of the path, less visible than the name.
    pub before: String,
    pub name: String,
    pub note: String,
    /// What is not the same, if there is something to say.
    pub differs: String,
    /// The real path, when there is only one.
    pub path: Option<PathBuf>,
    /// How many more copies of this file are in Reference.
    pub others: usize,
}

fn folder_answer(totals: &Totals) -> (Tone, String) {
    match totals.answer() {
        Answer::Keep => {
            let missing = number(totals.missing as u64);
            (Tone::Missing, format!("! Keep: {missing} missing"))
        }
        Answer::CantTell => (Tone::Unknown, "? Can’t tell".into()),
        Answer::Unread => (Tone::Unknown, "Not checked".into()),
        Answer::Safe if totals.is_partial() => {
            let ignored = number((totals.ignored + totals.system) as u64);
            (Tone::Partly, format!("✓ Safe, {ignored} ignored"))
        }
        Answer::Safe => (Tone::Safe, "✓ Safe to delete".into()),
        Answer::Nothing if totals.ignored > 0 => (Tone::Partly, "Ignored by you".into()),
        Answer::Nothing if totals.system > 0 => (Tone::Quiet, "System folders".into()),
        Answer::Nothing => (Tone::Quiet, "Empty".into()),
    }
}

/// The path from the chosen folder. The name of that folder is only needed when there are several, or in
/// Cleanup, where the list mixes them.
pub fn place(session: &Session, side: Side, real: &Path) -> String {
    let folders = session.folders(side);
    let Some(folder) = folders.iter().find(|f| real.starts_with(&f.real)) else {
        return session.shown(real).display().to_string();
    };
    let inside = real.strip_prefix(&folder.real).unwrap_or(real);
    let is_root = inside == Path::new("");
    let place = match side == Side::Cleanup || folders.len() > 1 || is_root {
        true if is_root => PathBuf::from(folder.name()),
        true => Path::new(&folder.name()).join(inside),
        false => inside.to_path_buf(),
    };
    place.display().to_string()
}

/// What is before the name of a path, short enough to leave some room for it.
pub fn before(path: &Path) -> String {
    let Some(parent) = path.parent() else {
        return String::new();
    };
    let separator = std::path::MAIN_SEPARATOR;
    let mut full = parent.display().to_string();
    if !full.is_empty() && !full.ends_with(separator) {
        full.push(separator);
    }
    let last = format!("…{separator}{}{separator}", name(parent));
    match full.chars().count() {
        ..=14 => full,
        _ if last.chars().count() <= 14 => last,
        _ => format!("…{separator}"),
    }
}

#[derive(Clone, Default)]
struct Inside {
    /// The files shown in this folder and in its subfolders.
    count: usize,
    files: Vec<usize>,
    folders: Vec<usize>,
}

/// The folders, those chosen by the user, and the folder of each file.
fn tree(report: &Report) -> (Vec<Folder>, Vec<usize>, Vec<usize>) {
    let mut folders: Vec<Folder> = Vec::new();
    let mut holders = Vec::with_capacity(report.files.len());
    // From a chosen folder to the one of the current file.
    let mut open: Vec<usize> = Vec::new();
    let add = |folders: &mut Vec<Folder>, path: &Path, parent, start| {
        folders.push(Folder {
            path: path.to_path_buf(),
            parent,
            files: start..start,
            totals: Totals::default(),
        });
        folders.len() - 1
    };
    for (i, file) in report.files.iter().enumerate() {
        // A folder that could not be read entirely counts in itself, with the files that were found.
        let next = report.files.get(i + 1);
        let is_folder = next.is_some_and(|next| next.path.starts_with(&file.path))
            || report.cleanup.contains(&file.path);
        let holder = match file.path.parent() {
            Some(parent) if !is_folder => parent,
            _ => &file.path,
        };
        while open
            .pop_if(|last| !holder.starts_with(&folders[*last].path))
            .is_some()
        {}
        let start = match open.last() {
            Some(&last) => folders[last].path.clone(),
            None => {
                let mut roots = report.cleanup.iter();
                let root = roots.find(|root| holder.starts_with(root));
                root.map_or(holder, |root| root).to_path_buf()
            }
        };
        if open.is_empty() {
            open.push(add(&mut folders, &start, None, i));
        }
        let inside = holder.strip_prefix(&start).unwrap_or(Path::new(""));
        let mut path = start.clone();
        for part in inside {
            path.push(part);
            let parent = open.last().copied();
            open.push(add(&mut folders, &path, parent, i));
        }
        for &folder in &open {
            folders[folder].files.end = i + 1;
        }
        holders.extend(open.last());
    }
    let roots = report.cleanup.iter().map(|root| {
        let known = folders.iter().position(|folder| folder.path == *root);
        known.unwrap_or_else(|| add(&mut folders, root, None, 0))
    });
    let roots = roots.collect();
    (folders, roots, holders)
}

/// It was not checked.
pub fn is_left_out(status: &Status) -> bool {
    matches!(
        status,
        Status::Ignored(_) | Status::Leftover(_) | Status::System(_)
    )
}

fn rank(status: &Status) -> u8 {
    match status {
        Status::Missing | Status::SameFile(_) => 0,
        Status::CantTell(_) => 1,
        Status::Unread => 2,
        Status::Safe(_) | Status::Empty => 3,
        Status::Ignored(_) => 4,
        Status::System(_) => 5,
        Status::Leftover(_) => 6,
    }
}

fn folder_rank(totals: &Totals) -> u8 {
    match totals.answer() {
        Answer::Keep => 0,
        Answer::CantTell => 1,
        Answer::Unread => 2,
        Answer::Safe => 3,
        Answer::Nothing => 4,
    }
}

fn lower_name(path: &Path) -> String {
    name(path).to_lowercase()
}

/// The place of each name once they are sorted as people expect: `2.jpg` comes before `10.jpg`.
fn order(names: &[String]) -> Vec<usize> {
    let mut sorted: Vec<usize> = (0..names.len()).collect();
    sorted.sort_by(|a, b| compare_names(&names[*a], &names[*b]));
    let mut order = vec![0; names.len()];
    for (place, name) in sorted.into_iter().enumerate() {
        order[name] = place;
    }
    order
}

pub fn compare_names(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (a, b);
    loop {
        let numbers = (leading_number(left), leading_number(right));
        if let ((n, _), (m, _)) = numbers
            && !n.is_empty()
            && !m.is_empty()
        {
            let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
            let by_value = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
            if by_value.is_ne() {
                return by_value;
            }
            (left, right) = (numbers.0.1, numbers.1.1);
            continue;
        }
        match (left.chars().next(), right.chars().next()) {
            (Some(x), Some(y)) if x == y => {
                (left, right) = (&left[x.len_utf8()..], &right[y.len_utf8()..]);
            }
            // `01` and `1` are the same number, but they still need an order.
            (None, None) => return a.cmp(b),
            (x, y) => return x.cmp(&y),
        }
    }
}

fn leading_number(text: &str) -> (&str, &str) {
    let end = text.find(|c: char| !c.is_ascii_digit());
    text.split_at(end.unwrap_or(text.len()))
}

mod ticks;
pub use ticks::{Pick, Tick, Ticked, ToPick};

#[cfg(test)]
mod tests;
