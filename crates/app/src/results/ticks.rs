//! The checkboxes: which files go to the Recycle Bin.
//!
//! Each question has its own ones. A file only keeps its tick while it can go: nothing here has to be told
//! when an answer changes.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use sleektwin_core::text::number;
use sleektwin_core::{Rule, Status};

use super::{Item, Results, Tone, View, is_left_out};
use crate::duplicates;
use crate::trash::Goal;
use crate::window::Mode;

/// What a checkbox shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Nothing,
    Some,
    /// Everything that can go.
    All,
}

/// How many files are ticked behind a checkbox, and how many can be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ticked {
    pub files: usize,
    pub most: usize,
}

impl Ticked {
    pub fn tick(self) -> Tick {
        match self.files {
            0 => Tick::Nothing,
            n if n < self.most => Tick::Some,
            _ => Tick::All,
        }
    }

    pub fn can_change(self) -> bool {
        self.files > 0 || self.most > 0
    }
}

/// What a line of the menu selects. The first ones add to what is ticked. The last two decide for all the copies of
/// each file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// The copies of what is in Reference.
    InReference,
    /// Those in this Cleanup folder.
    In(PathBuf),
    AllButOldest,
    AllButShortestPath,
}

/// What there is to select among the files that the filters show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToPick {
    /// Each content counts once.
    pub files: usize,
    /// Some have a copy in Reference, and some in Cleanup only.
    pub has_reference: bool,
    pub has_only_cleanup: bool,
    /// Some are not read in full yet.
    pub is_waiting: bool,
    /// How many copies each line would add.
    pub lines: Vec<(Pick, usize)>,
}

/// The copies of one file that can be ticked, if another one stays.
struct Copies {
    files: Vec<usize>,
    in_reference: bool,
    /// All of them can go: there is one in Reference, or in a folder where nothing goes.
    all_can_go: bool,
}

#[derive(Default)]
pub(super) struct Both([Ticks; 2]);

impl Both {
    fn of(&self, mode: Mode) -> &Ticks {
        &self.0[mode as usize]
    }

    fn edit(&mut self, mode: Mode) -> &mut Ticks {
        self.changed();
        &mut self.0[mode as usize]
    }

    /// Forgets what was counted.
    pub fn changed(&mut self) {
        for ticks in &mut self.0 {
            ticks.goes.take();
            ticks.counts.get_mut().clear();
            ticks.goals.get_mut().clear();
            ticks.safe.get_mut().clear();
            ticks.lines.get_mut().clear();
        }
    }
}

#[derive(Default)]
struct Ticks {
    /// Also those that cannot go any more, for example because they are ignored since.
    files: HashSet<usize>,
    /// Those that can.
    goes: OnceCell<HashSet<usize>>,
    counts: RefCell<HashMap<(Item, bool), Ticked>>,
    /// Where the files of a row go: those that are ticked, or else those that are safe.
    goals: RefCell<HashMap<(Item, bool), Goal>>,
    /// How many files of a row can go at once.
    safe: RefCell<HashMap<Item, usize>>,
    /// For each block, the files of the lines that have something ticked.
    lines: RefCell<HashMap<usize, Option<Arc<HashSet<usize>>>>>,
}

impl Results {
    /// Finds the folders where nothing ever goes.
    pub(super) fn protect(&mut self) {
        let system: Vec<Rule> = Rule::system().iter().map(Rule::resolved).collect();
        let is_system =
            |path: &std::path::Path| system.iter().any(|rule| rule.matches(path, false));
        let kept: Vec<_> = self
            .report
            .reference_in_cleanup()
            .map(|p| p.to_path_buf())
            .collect();
        let mut protected = Vec::with_capacity(self.folders.len());
        for folder in &self.folders {
            // Each folder comes after the one around it.
            protected.push(match folder.parent {
                Some(parent) => {
                    protected[parent] || is_system(&folder.path) || kept.contains(&folder.path)
                }
                None => {
                    folder.path.ancestors().any(is_system)
                        || kept.iter().any(|kept| folder.path.starts_with(kept))
                }
            });
        }
        self.protected = protected;
        self.ticks.changed();
    }

    /// In a folder of the system, or of Reference.
    pub fn is_protected(&self, file: usize) -> bool {
        self.protected[self.holders[file]]
    }

    fn can_go(&self, mode: Mode, file: usize) -> bool {
        let status = &self.report.files[file].status;
        !self.ignored_since[file]
            && !self.is_protected(file)
            && match mode {
                Mode::Missing => matches!(status, Status::Safe(_) | Status::Empty),
                Mode::Duplicates => !is_left_out(status),
            }
    }

    /// The files that go to the Recycle Bin.
    pub fn goes(&self, mode: Mode) -> &HashSet<usize> {
        let ticks = self.ticks.of(mode);
        ticks.goes.get_or_init(|| {
            let files = ticks
                .files
                .iter()
                .copied()
                .filter(|&file| self.can_go(mode, file));
            if mode == Mode::Missing {
                return files.collect();
            }
            let sets: HashSet<usize> = files
                .filter_map(|file| self.duplicates.set_of(file))
                .collect();
            let sets = sets.into_iter().flat_map(|set| {
                let ours = self.duplicates.files_behind(Item::Set(set), self.ground());
                let ours = ours.into_iter().flat_map(|(_, files)| files);
                let ticked = ours.filter(|&f| ticks.files.contains(&f) && self.can_go(mode, f));
                let mut ticked: Vec<usize> = ticked.collect();
                // Too many after a change, such as ignoring the copy that was going to stay.
                let first = ticked.len().saturating_sub(self.most(set));
                ticked.split_off(first)
            });
            sets.collect()
        })
    }

    pub fn bytes_that_go(&self, mode: Mode) -> u64 {
        self.goes(mode)
            .iter()
            .map(|file| self.report.files[*file].size)
            .sum()
    }

    /// How many files of a set can go. One copy always stays, and nothing goes before it is sure.
    fn most(&self, set: usize) -> usize {
        let duplicates = &self.duplicates;
        if !duplicates.set(set).is_sure || duplicates.block_of(set).is_none() {
            return 0;
        }
        let ours = duplicates.files_behind(Item::Set(set), self.ground());
        let ours = ours.into_iter().flat_map(|(_, files)| files);
        let (go, stay): (Vec<usize>, Vec<usize>) =
            ours.partition(|&file| self.can_go(Mode::Duplicates, file));
        match duplicates.has_reference(set) || !stay.is_empty() {
            true => go.len(),
            false => go.len().saturating_sub(1),
        }
    }

    /// The files behind a line of Duplicates, set by set, and how many of each set can be ticked there.
    ///
    /// Inside an open block, only those of the lines that already have something ticked: the user has chosen
    /// there which copies go.
    fn choices(&self, item: Item, is_inside: bool) -> Vec<(Vec<usize>, usize)> {
        let goes = self.goes(Mode::Duplicates);
        let block = match item {
            Item::Inside(block, _) => Some(block),
            Item::Set(set) => self.duplicates.block_of(set),
            _ => None,
        };
        let lines = block
            .filter(|_| is_inside)
            .and_then(|block| self.ticked_lines(block));
        let sets = self
            .duplicates
            .files_behind(item, self.ground())
            .into_iter();
        let sets = sets.map(|(set, mut files)| {
            files.retain(|file| self.can_go(Mode::Duplicates, *file));
            if let Some(lines) = &lines {
                files.retain(|file| lines.contains(file));
            }
            let all = self.duplicates.files_behind(Item::Set(set), self.ground());
            let elsewhere = all.iter().flat_map(|(_, all)| all);
            let elsewhere = elsewhere.filter(|file| goes.contains(file) && !files.contains(file));
            let left = self.most(set).saturating_sub(elsewhere.count());
            let most = left.min(files.len());
            (files, most)
        });
        sets.collect()
    }

    fn ticked_lines(&self, block: usize) -> Option<Arc<HashSet<usize>>> {
        let ticks = self.ticks.of(Mode::Duplicates);
        if let Some(known) = ticks.lines.borrow().get(&block) {
            return known.clone();
        }
        let goes = self.goes(Mode::Duplicates);
        let lines = match self.duplicates.is_twice(block) {
            true => None,
            false => {
                let places = self.duplicates.content(block, self.ground()).places.len();
                let lines = (0..places).map(|place| {
                    let files = self
                        .duplicates
                        .files_behind(Item::Place(block, place), self.ground());
                    files
                        .into_iter()
                        .flat_map(|(_, files)| files)
                        .collect::<Vec<_>>()
                });
                let chosen: HashSet<usize> = lines
                    .filter(|files| files.iter().any(|f| goes.contains(f)))
                    .flatten()
                    .collect();
                (!chosen.is_empty()).then(|| Arc::new(chosen))
            }
        };
        ticks.lines.borrow_mut().insert(block, lines.clone());
        lines
    }

    /// What to say of a line of Duplicates once the user has chosen. Nothing when its usual answer is right.
    pub fn choice(&self, item: Item, is_inside: bool) -> Option<(Tone, String)> {
        let ticked = self.ticked(item, is_inside);
        let is_one = matches!(item, Item::Copy(..) | Item::Set(_));
        if ticked.files > 0 {
            // With all its copies in the same folder, "to the bin" would look like all of them.
            let is_twice = match item {
                Item::Set(set) => {
                    let block = self.duplicates.block_of(set);
                    block.is_some_and(|block| self.duplicates.is_twice(block))
                }
                _ => false,
            };
            let goal = self.goal_of(item, true);
            let count = number(ticked.files as u64);
            let text = match (goal, is_one && ticked.files == 1 && !is_twice) {
                (Goal::Both, _) => format!("✓ {count} selected"),
                (_, true) => format!("✓ To {}", goal.name()),
                (_, false) => goal.on_button(format!("✓ {count}")),
            };
            return Some((Tone::Safe, text));
        }
        let kept = |text: &str| Some((Tone::Unknown, text.to_string()));
        let behind = self.duplicates.files_behind(item, self.ground());
        let files = behind.iter().flat_map(|(_, files)| files);
        if behind
            .iter()
            .any(|(set, _)| !self.duplicates.set(*set).is_sure)
        {
            return None;
        }
        if is_inside {
            let block = match item {
                Item::Inside(block, _) => Some(block),
                Item::Set(set) => self.duplicates.block_of(set),
                _ => None,
            };
            let is_chosen = block.is_some_and(|b| self.ticked(Item::Block(b), false).files > 0);
            return is_chosen.then(|| (Tone::Unknown, "Kept".into()));
        }
        let (mut count, mut protected) = (0, 0);
        for file in files {
            count += 1;
            protected += usize::from(self.is_protected(*file));
        }
        match () {
            _ if count == 0 || ticked.most > 0 => None,
            _ if protected == count => kept("Never deleted"),
            _ => kept("Last copy, kept"),
        }
    }

    /// Where the files of a row go: those that are ticked, or else those that are safe. Known after the first
    /// time, because a block can have many files.
    pub fn goal_of(&self, item: Item, is_ticked: bool) -> Goal {
        if let Item::Folder(_) | Item::File(_) = item {
            return Goal::of([self.destination(self.path(item))]);
        }
        let goals = &self.ticks.of(Mode::Duplicates).goals;
        if let Some(goal) = goals.borrow().get(&(item, is_ticked)) {
            return *goal;
        }
        let goal = self.goal(|| match is_ticked {
            true => self.ticked_files(item),
            false => self.safe_files(item),
        });
        goals.borrow_mut().insert((item, is_ticked), goal);
        goal
    }

    /// Those of a line of Duplicates that go.
    fn ticked_files(&self, item: Item) -> Vec<usize> {
        let goes = self.goes(Mode::Duplicates);
        let behind = self.duplicates.files_behind(item, self.ground());
        let files = behind.into_iter().flat_map(|(_, files)| files);
        files.filter(|file| goes.contains(file)).collect()
    }

    fn mode_of(item: Item) -> Mode {
        match item {
            Item::Folder(_) | Item::File(_) => Mode::Missing,
            _ => Mode::Duplicates,
        }
    }

    /// What the checkbox of a row shows. `is_inside` is for the rows of an open block.
    pub fn ticked(&self, item: Item, is_inside: bool) -> Ticked {
        let mode = Self::mode_of(item);
        let ticks = self.ticks.of(mode);
        if let Some(known) = ticks.counts.borrow().get(&(item, is_inside)) {
            return *known;
        }
        let goes = self.goes(mode);
        let mut ticked = Ticked::default();
        match mode {
            Mode::Missing => {
                for file in self.files_of(Some(item)) {
                    ticked.most += usize::from(self.can_go(mode, file));
                    ticked.files += usize::from(goes.contains(&file));
                }
            }
            Mode::Duplicates => {
                for (files, most) in self.choices(item, is_inside) {
                    ticked.most += most;
                    ticked.files += files.iter().filter(|file| goes.contains(file)).count();
                }
            }
        }
        ticks.counts.borrow_mut().insert((item, is_inside), ticked);
        ticked
    }

    /// Ticks everything that can go, or nothing if that was already done.
    pub fn toggle(&mut self, item: Item, is_inside: bool) {
        let is_on = self.ticked(item, is_inside).tick() != Tick::All;
        let mode = Self::mode_of(item);
        if mode == Mode::Missing {
            let files = self
                .files_of(Some(item))
                .filter(|file| self.can_go(mode, *file));
            return self.tick(mode, files.collect(), is_on);
        }
        // What cannot go any more is forgotten, so that it does not come back.
        let goes = self.goes(mode).clone();
        let mut files = Vec::new();
        if is_on {
            for (choice, most) in self.choices(item, is_inside) {
                let (ticked, others): (Vec<usize>, Vec<usize>) =
                    choice.into_iter().partition(|file| goes.contains(file));
                let more = most.saturating_sub(ticked.len());
                // The first line stays.
                files.extend(others.into_iter().rev().take(more));
            }
        } else {
            let behind = self.duplicates.files_behind(item, self.ground());
            files.extend(behind.into_iter().flat_map(|(_, files)| files));
        }
        self.ticks.edit(mode).files = goes;
        self.tick(mode, files, is_on);
    }

    fn tick(&mut self, mode: Mode, files: Vec<usize>, is_on: bool) {
        let ticks = &mut self.ticks.edit(mode).files;
        for file in files {
            match is_on {
                true => ticks.insert(file),
                false => ticks.remove(&file),
            };
        }
    }

    /// The files of a row that can go at once, whatever is ticked: a copy of each one stays somewhere else.
    ///
    /// In Duplicates, only for a line that is one place: the others stand for several copies.
    pub fn safe_files(&self, item: Item) -> Vec<usize> {
        match item {
            Item::Folder(_) | Item::File(_) => {
                let files = self.files_of(Some(item));
                files
                    .filter(|&file| self.can_go(Mode::Missing, file))
                    .collect()
            }
            Item::Place(..) | Item::Copy(..) => {
                let ground = self.ground();
                let behind = self.duplicates.files_behind(item, ground).into_iter();
                let safe = behind.filter(|(set, files)| {
                    self.duplicates.set(*set).is_sure
                        && self.duplicates.copies(*set, ground).count() > files.len()
                });
                safe.flat_map(|(_, files)| files)
                    .filter(|&file| self.can_go(Mode::Duplicates, file))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// How many they are. This is asked each time the window is drawn.
    pub fn safe_count(&self, item: Item) -> usize {
        let known = &self.ticks.of(Self::mode_of(item)).safe;
        if let Some(count) = known.borrow().get(&item) {
            return *count;
        }
        let count = self.safe_files(item).len();
        known.borrow_mut().insert(item, count);
        count
    }

    /// Whether the user can delete a row although something in it has no copy. Not before all of it was
    /// checked.
    pub fn has_unsafe_files(&self, item: Item) -> bool {
        let mut has_some = false;
        for file in self.files_of(Some(item)) {
            match &self.report.files[file].status {
                Status::Unread if !self.ignored_since[file] => return false,
                _ => has_some |= self.is_unsafe(file),
            }
        }
        has_some
    }

    /// Not for a file that Reference shows too: it would leave Reference.
    pub fn is_unsafe(&self, file: usize) -> bool {
        let status = &self.report.files[file].status;
        matches!(status, Status::Missing | Status::CantTell(_))
            && !self.ignored_since[file]
            && !self.is_protected(file)
    }

    /// How many files of a folder are those of Reference, seen through another path.
    pub fn same_files(&self, folder: usize) -> usize {
        let files = self.files_of(Some(Item::Folder(folder)));
        files
            .filter(|&file| {
                matches!(self.report.files[file].status, Status::SameFile(_))
                    && !self.ignored_since[file]
            })
            .count()
    }

    /// All the files of a row that can go, even without a copy.
    pub fn all_files(&self, item: Item) -> Vec<usize> {
        let files = self.files_of(Some(item));
        let goes = |&file: &usize| {
            let entry = &self.report.files[file];
            match entry.status {
                // A folder that could not be opened: nothing is known of what is inside.
                Status::CantTell(_) if !entry.path.is_file() => false,
                _ => self.is_unsafe(file) || self.can_go(Mode::Missing, file),
            }
        };
        files.filter(goes).collect()
    }

    /// The files of Missing files that the filters show, and that can go.
    fn shown_that_can_go(&self, view: &View) -> Vec<usize> {
        let files = self.shown_files(view).into_iter();
        files
            .filter(|&file| self.can_go(Mode::Missing, file))
            .collect()
    }

    /// For the checkbox above the list.
    pub fn ticked_in_view(&self, view: &View) -> Ticked {
        let files = self.shown_that_can_go(view);
        let goes = self.goes(Mode::Missing);
        Ticked {
            most: files.len(),
            files: files.iter().filter(|file| goes.contains(file)).count(),
        }
    }

    pub fn toggle_view(&mut self, view: &View) {
        let is_on = self.ticked_in_view(view).tick() != Tick::All;
        let files = self.shown_that_can_go(view);
        self.tick(Mode::Missing, files, is_on);
    }

    /// How many of the files that go are not in the list, because of its filters.
    pub fn hidden_by(&self, mode: Mode, view: &View, duplicates: &duplicates::View) -> usize {
        let goes = self.goes(mode);
        if goes.is_empty() {
            return 0;
        }
        if mode == Mode::Missing {
            let shown = self.shown_files(view).into_iter();
            return goes.len() - shown.filter(|file| goes.contains(file)).count();
        }
        let sets = self.duplicates.shown_sets(duplicates, &view.name);
        let is_shown = |file: &&usize| {
            let set = self.duplicates.set_of(**file);
            set.is_some_and(|set| sets.contains(&set))
        };
        goes.len() - goes.iter().filter(is_shown).count()
    }

    /// Whether no Cleanup folder is inside Reference.
    pub fn is_apart(&self) -> bool {
        let references = &self.report.reference;
        let is_inside =
            |folder: &std::path::PathBuf| references.iter().any(|r| folder.starts_with(r));
        !self.report.cleanup.iter().any(is_inside)
    }

    pub fn to_pick(&self, view: &duplicates::View, name: &str) -> ToPick {
        let sets = self.duplicates.shown_sets(view, name);
        let mut found = ToPick {
            files: sets.len(),
            ..ToPick::default()
        };
        let chosen = self.report.cleanup.iter().cloned().map(Pick::In);
        let mut lines: Vec<(Pick, usize)> = [Pick::InReference]
            .into_iter()
            .chain(chosen)
            .chain([Pick::AllButOldest, Pick::AllButShortestPath])
            .map(|pick| (pick, 0))
            .collect();
        let roots = self.roots_of_folders();
        let mut has_copies: HashSet<usize> = HashSet::new();
        let goes = self.goes(Mode::Duplicates);
        let mut wanted = Vec::new();
        for set in sets {
            let Some(copies) = self.copies_to_pick(set) else {
                found.is_waiting |= !self.duplicates.set(set).is_sure;
                continue;
            };
            match copies.in_reference {
                true => found.has_reference = true,
                false => found.has_only_cleanup = true,
            }
            has_copies.extend(copies.files.iter().map(|&file| roots[self.holders[file]]));
            for (pick, count) in &mut lines {
                self.pick_among(pick, &copies, &roots, &mut wanted);
                *count += wanted.iter().filter(|file| !goes.contains(file)).count();
            }
        }
        let has_copies = |folder: &PathBuf| {
            let mut roots = has_copies.iter();
            roots.any(|&root| self.folders[root].path == *folder)
        };
        let folders = lines.iter();
        let folders = folders.filter(|(pick, _)| matches!(pick, Pick::In(f) if has_copies(f)));
        // With only one folder, all the copies are there.
        let is_alone = folders.count() < 2;
        lines.retain(|(pick, _)| match pick {
            Pick::InReference => found.has_reference,
            Pick::In(folder) => !is_alone && has_copies(folder),
            Pick::AllButOldest | Pick::AllButShortestPath => found.has_only_cleanup,
        });
        found.lines = lines;
        found
    }

    /// For each folder, the chosen one around it.
    fn roots_of_folders(&self) -> Vec<usize> {
        let mut roots = Vec::with_capacity(self.folders.len());
        for (i, folder) in self.folders.iter().enumerate() {
            // Each folder comes after the one around it.
            roots.push(folder.parent.map_or(i, |parent| roots[parent]));
        }
        roots
    }

    /// Nothing when none can go, or not yet.
    fn copies_to_pick(&self, set: usize) -> Option<Copies> {
        let most = self.most(set);
        if most == 0 {
            return None;
        }
        let ours = self.duplicates.files_behind(Item::Set(set), self.ground());
        let ours = ours.into_iter().flat_map(|(_, files)| files);
        let files: Vec<usize> = ours
            .filter(|&file| self.can_go(Mode::Duplicates, file))
            .collect();
        Some(Copies {
            in_reference: self.duplicates.has_reference(set),
            all_can_go: most == files.len(),
            files,
        })
    }

    /// Ticks what a line of the menu says, for everything that the filters show. The rest keeps its ticks.
    pub fn pick(&mut self, pick: &Pick, view: &duplicates::View, name: &str) {
        let mut ticked = self.goes(Mode::Duplicates).clone();
        let roots = self.roots_of_folders();
        let mut wanted = Vec::new();
        for set in self.duplicates.shown_sets(view, name) {
            if let Some(copies) = self.copies_to_pick(set) {
                self.pick_among(pick, &copies, &roots, &mut wanted);
                for file in &copies.files {
                    ticked.remove(file);
                }
                ticked.extend(&wanted);
            }
        }
        self.ticks.edit(Mode::Duplicates).files = ticked;
    }

    /// The copies of one file that are ticked after this. One always stays.
    fn pick_among(&self, pick: &Pick, copies: &Copies, roots: &[usize], wanted: &mut Vec<usize>) {
        let goes = self.goes(Mode::Duplicates);
        let files = copies.files.iter().copied();
        wanted.clear();
        let stays = match pick {
            Pick::InReference | Pick::In(_) => {
                let is_meant = |file: usize| match pick {
                    Pick::In(folder) => self.folders[roots[self.holders[file]]].path == *folder,
                    _ => copies.in_reference,
                };
                wanted.extend(files.filter(|&file| goes.contains(&file) || is_meant(file)));
                if copies.all_can_go || wanted.len() < copies.files.len() {
                    return;
                }
                // What was already ticked does not change.
                let new = wanted.iter().copied().filter(|file| !goes.contains(file));
                new.min_by_key(|&file| self.length(file))
            }
            _ if copies.in_reference => None,
            Pick::AllButOldest => files.min_by_key(|&file| {
                let modified = self.report.files[file].modified;
                (modified.is_none(), modified, self.length(file))
            }),
            Pick::AllButShortestPath => files.min_by_key(|&file| self.length(file)),
        };
        wanted.clear();
        let files = copies.files.iter().copied();
        wanted.extend(files.filter(|&file| Some(file) != stays));
    }

    /// The folder first: for files that are together, the same folder then stays.
    fn length(&self, file: usize) -> (usize, usize) {
        let path = &self.report.files[file].path;
        let count = |text: Option<&std::ffi::OsStr>| {
            text.map_or(0, |text| text.to_string_lossy().chars().count())
        };
        (
            count(path.parent().map(|path| path.as_os_str())),
            count(path.file_name()),
        )
    }

    pub fn untick_all(&mut self, mode: Mode) {
        self.ticks.edit(mode).files.clear();
    }

    /// The same files as in the results of before a pause.
    pub fn take_ticks(&mut self, before: &Results) {
        for mode in [Mode::Missing, Mode::Duplicates] {
            let files = before.goes(mode).iter();
            let now = files.filter_map(|file| match self.find(Item::File(*file), before) {
                Some(Item::File(file)) => Some(file),
                _ => None,
            });
            let now: HashSet<usize> = now.collect();
            self.ticks.edit(mode).files = now;
        }
    }
}

#[cfg(test)]
mod tests;
