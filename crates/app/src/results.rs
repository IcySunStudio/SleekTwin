//! What the window shows after a check: the tree of folders, the filters and the order of the rows.
//!
//! Nothing here draws anything. A file ignored after the check only changes the totals of the folders
//! around it, so going through a long list stays fast.

use std::cell::RefCell;
use std::cmp::{Ordering, Reverse};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sleektwin_core::text::{files as count_files, number, several, size};
use sleektwin_core::{Answer, End, FileResult, News, Report, Status, Totals, Twins};

use crate::duplicates::{self, Duplicates, Ground, Kind};
use crate::session::{Session, Side, name};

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
    report: Report,
    /// A folder always comes before those inside it.
    folders: Vec<Folder>,
    /// One for each Cleanup folder, in the order of the user.
    roots: Vec<usize>,
    /// The folder of each file.
    holders: Vec<usize>,
    ignored_since: Vec<bool>,
    /// In lower case.
    file_names: Vec<String>,
    folder_names: Vec<String>,
    /// The place of each one when they are sorted by name.
    file_order: Vec<usize>,
    folder_order: Vec<usize>,
    bytes_found: u64,
    duplicates: Duplicates,
    copies: RefCell<HashMap<usize, Arc<Copies>>>,
    /// Only during the check.
    first_ranks: Option<Ranks>,
    /// How much of the check was done, from 0 to 1, when the user paused it.
    paused_at: Option<f32>,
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
            duplicates,
            file_order: order(&file_names),
            folder_order: order(&folder_names),
            bytes_found: 0,
            copies: RefCell::default(),
            first_ranks: None,
            paused_at: None,
            checked,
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
        match files.any(|(file, ignored)| *ignored && file.status == Status::Unread) {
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
        has_moved
    }

    /// Whether these results say at least as much as the ones of before a pause.
    pub fn knows_as_much(&self, before: &Results) -> bool {
        self.totals().unread <= before.totals().unread
            && self.duplicates.count_sure() >= before.duplicates.count_sure()
    }

    /// The final answers of some files.
    pub fn learn(&mut self, answers: Vec<(usize, Status)>) {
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
        if !self.checked.answers_for(now) {
            return false;
        }
        let mut ignored = vec![false; self.report.files.len()];
        for folder in now.folders(Side::Cleanup) {
            for path in folder.ignored.iter().map(|i| folder.real.join(&i.path)) {
                for file in self.files_in(&path) {
                    let status = &self.report.files[file].status;
                    ignored[file] = !matches!(status, Status::Ignored(_) | Status::Leftover(_));
                }
            }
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
        }
        self.copies.get_mut().clear();
        true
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
            Status::Ignored(_) | Status::Leftover(_) => Filter::Ignored,
        };
        is == filter || filter == Filter::All && is != Filter::Ignored
    }

    pub fn rows(&self, view: &View) -> Vec<Row> {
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
        let mut shown: Vec<usize> = (0..self.holders.len()).filter(|f| is_shown(*f)).collect();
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
        let everything = view.filter == Filter::All && text.is_empty();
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
                Status::Empty | Status::Ignored(_) | Status::Leftover(_) => continue,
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
            Answer::Safe if totals.ignored > 0 => "Everything left is in Reference".into(),
            Answer::Safe => "Everything is in Reference".into(),
            Answer::Nothing if totals.ignored > 0 => "Everything is ignored".into(),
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
        if totals.ignored > 0 {
            numbers += &format!(", {} ignored", number(totals.ignored as u64));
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
            Filter::Ignored => totals.ignored,
        }
    }

    /// The Reference folders inside this one: deleting it whole would delete them.
    pub fn reference_inside(&self, folder: usize) -> impl Iterator<Item = &Path> {
        let around = &self.folders[folder].path;
        let inside = self.report.reference_in_cleanup();
        inside.filter(move |reference| reference.starts_with(around))
    }

    /// It is in a Reference folder, which is itself in Cleanup.
    pub fn is_kept(&self, item: Item) -> bool {
        let path = self.path(item);
        self.report.reference.iter().any(|r| path.starts_with(r))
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
            Status::CantTell(why) => why.clone(),
            Status::Unread => "Looks identical".into(),
            Status::Ignored(_) => "Not checked".into(),
            Status::Leftover(_) => "Nothing to lose".into(),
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
        Answer::Safe if totals.ignored > 0 => {
            let ignored = number(totals.ignored as u64);
            (Tone::Partly, format!("✓ Safe, {ignored} ignored"))
        }
        Answer::Safe => (Tone::Safe, "✓ Safe to delete".into()),
        Answer::Nothing if totals.ignored > 0 => (Tone::Partly, "Ignored by you".into()),
        Answer::Nothing => (Tone::Quiet, "No files".into()),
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

fn rank(status: &Status) -> u8 {
    match status {
        Status::Missing | Status::SameFile(_) => 0,
        Status::CantTell(_) => 1,
        Status::Unread => 2,
        Status::Safe(_) | Status::Empty => 3,
        Status::Ignored(_) => 4,
        Status::Leftover(_) => 5,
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

#[cfg(test)]
mod tests {
    use std::fs;

    use sleektwin_core::{Options, Progress, Rule, check};
    use tempfile::TempDir;

    use super::*;
    use crate::session::{How, Place};

    struct Disk(TempDir);

    impl Disk {
        /// Each file is a path, with its content.
        fn new(files: &[(&str, &str)]) -> Disk {
            let disk = Disk(tempfile::tempdir().unwrap());
            for (path, content) in files {
                let path = disk.path(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, content).unwrap();
            }
            disk
        }

        fn path(&self, name: &str) -> PathBuf {
            let root = self.0.path().canonicalize().unwrap();
            root.join(name.split('/').collect::<PathBuf>())
        }

        fn session(&self, cleanup: &[&str], reference: &[&str]) -> Session {
            let mut session = Session::default();
            for (side, folders) in [(Side::Cleanup, cleanup), (Side::Reference, reference)] {
                for folder in folders {
                    let place = Place::find(&self.path(folder)).unwrap();
                    session.add(side, place, How::Button);
                }
            }
            session
        }
    }

    fn run(session: &Session) -> Results {
        let folders = |side| session.folders(side).iter().map(|f| f.real.clone());
        let options = Options {
            cleanup: folders(Side::Cleanup).collect(),
            reference: folders(Side::Reference).collect(),
            ignore: Rule::leftovers()
                .into_iter()
                .chain(session.rules())
                .collect(),
            threads: 2,
            duplicates: true,
            cache: None,
        };
        let report = check(&options, &Progress::default()).unwrap();
        Results::new(session.clone(), report)
    }

    /// The rows as text, such as `v Phone` for an open folder.
    fn show(results: &Results, view: &View) -> Vec<String> {
        let rows = results.rows(view);
        let text = |row: &Row| {
            let arrow = match row.item {
                Item::File(_) => "",
                Item::Folder(_) if row.is_open => "v ",
                _ => "> ",
            };
            let name = name(results.path(row.item));
            format!("{}{arrow}{name}", "  ".repeat(row.depth))
        };
        rows.iter().map(text).collect()
    }

    fn only(filter: Filter) -> View {
        View {
            filter,
            ..View::default()
        }
    }

    fn named(name: &str) -> View {
        View {
            name: name.into(),
            ..View::default()
        }
    }

    fn list(sort: Sort) -> View {
        View {
            as_list: true,
            sort,
            ..View::default()
        }
    }

    fn find(results: &Results, end: &str) -> Item {
        let folders = (0..results.folders.len()).map(Item::Folder);
        let mut items = folders.chain((0..results.holders.len()).map(Item::File));
        let end: PathBuf = end.split('/').collect();
        items
            .find(|item| results.path(*item).ends_with(&end))
            .unwrap()
    }

    /// The case of the mockup, smaller.
    fn phone() -> Disk {
        Disk::new(&[
            ("Phone/Camera/IMG_2.jpg", "only here"),
            ("Phone/Camera/IMG_10.jpg", "only here too"),
            ("Phone/Camera/IMG_3.jpg", "beach"),
            ("Phone/Ski trip/a.jpg", "ski a"),
            ("Phone/Ski trip/day 2/b.jpg", "ski b, longer"),
            ("Phone/WhatsApp/x.jpg", "ski a"),
            ("Phone/WhatsApp/Thumbs.db", "system"),
            ("Phone/notes.txt", "only here three"),
            ("Photos/2026/Beach/sunset.jpg", "beach"),
            ("Photos/2026/Ski/a.jpg", "ski a"),
            ("Photos/2026/Ski/day 2/b.jpg", "ski b, longer"),
        ])
    }

    #[test]
    fn what_needs_attention_comes_first() {
        let disk = phone();
        let results = run(&disk.session(&["Phone"], &["Photos"]));
        let mut view = View::default();
        let closed = [
            "v Phone",
            "  > Camera",
            "  > Ski trip",
            "  > WhatsApp",
            "  notes.txt",
        ];
        assert_eq!(show(&results, &view), closed);
        let Item::Folder(camera) = find(&results, "Camera") else {
            unreachable!()
        };
        view.opened.insert(camera, true);
        assert_eq!(
            show(&results, &view)[1..5],
            [
                "  v Camera",
                "    IMG_2.jpg",
                "    IMG_10.jpg",
                "    IMG_3.jpg"
            ]
        );
        view.reversed = true;
        assert_eq!(
            show(&results, &view)[1..3],
            ["  > WhatsApp", "  > Ski trip"]
        );
        assert_eq!(
            results.headline(),
            (
                "3 files are not in Reference".into(),
                "4 of 7 found. 28 bytes can be freed.".into()
            )
        );
    }

    #[test]
    fn a_filter_opens_only_the_mixed_folders() {
        let disk = phone();
        let results = run(&disk.session(&["Phone"], &["Photos"]));
        assert_eq!(
            show(&results, &only(Filter::Missing)),
            [
                "v Phone",
                "  v Camera",
                "    IMG_2.jpg",
                "    IMG_10.jpg",
                "  notes.txt"
            ]
        );
        assert_eq!(
            show(&results, &only(Filter::Safe)),
            [
                "v Phone",
                "  v Camera",
                "    IMG_3.jpg",
                "  > Ski trip",
                "  > WhatsApp"
            ]
        );
        assert!(show(&results, &only(Filter::CantTell)).is_empty());
        assert_eq!(
            show(&results, &only(Filter::Ignored)),
            ["v Phone", "  v WhatsApp", "    Thumbs.db"]
        );
    }

    #[test]
    fn a_name_finds_files_and_folders() {
        let disk = phone();
        let results = run(&disk.session(&["Phone"], &["Photos"]));
        let jpg = ["v Phone", "  v Camera", "    IMG_3.jpg"];
        assert_eq!(show(&results, &named(" g_3 ")), jpg);
        // The name of a folder brings what is inside.
        assert_eq!(show(&results, &named("SKI")), ["v Phone", "  > Ski trip"]);
        let mut view = named("ski");
        view.as_list = true;
        assert_eq!(show(&results, &view), ["a.jpg", "b.jpg"]);
        assert!(show(&results, &named("nothing")).is_empty());
    }

    #[test]
    fn the_list_can_be_sorted() {
        let disk = phone();
        let results = run(&disk.session(&["Phone"], &["Photos"]));
        let by_name = [
            "a.jpg",
            "b.jpg",
            "IMG_2.jpg",
            "IMG_3.jpg",
            "IMG_10.jpg",
            "notes.txt",
            "x.jpg",
        ];
        assert_eq!(show(&results, &list(Sort::Name)), by_name);
        let mut view = list(Sort::Name);
        view.reversed = true;
        let from_the_end: Vec<_> = by_name.into_iter().rev().collect();
        assert_eq!(show(&results, &view), from_the_end);
        assert_eq!(show(&results, &list(Sort::Size))[0], "notes.txt");
        let by_status = show(&results, &list(Sort::Status));
        assert_eq!(
            by_status[..4],
            ["IMG_2.jpg", "IMG_10.jpg", "notes.txt", "a.jpg"]
        );
    }

    #[test]
    fn numbers_in_names_are_sorted_by_value() {
        let sorted = ["1", "01 b", "2", "10", "a", "a1", "a1b", "a02", "a10", "b"];
        for (i, a) in sorted.iter().enumerate() {
            for (j, b) in sorted.iter().enumerate() {
                assert_eq!(compare_names(a, b), i.cmp(&j), "{a} and {b}");
            }
        }
        assert_ne!(compare_names("a1", "a01"), Ordering::Equal);
    }

    #[test]
    fn ignoring_files_changes_the_answers_around_them() {
        let disk = phone();
        let mut session = disk.session(&["Phone"], &["Photos"]);
        let mut results = run(&session);
        let camera = find(&results, "Camera");
        let answer = |results: &Results, end| results.answer(find(results, end)).1;
        assert_eq!(answer(&results, "Camera"), "! Keep: 2 missing");

        for name in ["IMG_2.jpg", "IMG_10.jpg"] {
            let path = disk.path("Phone/Camera").join(name);
            assert!(session.ignore(Side::Cleanup, 0, &path, true));
            assert!(results.follow(&session));
        }
        assert_eq!(
            results.answer(camera),
            (Tone::Partly, "✓ Safe, 2 ignored".into())
        );
        assert_eq!(answer(&results, "Phone"), "! Keep: 1 missing");
        assert_eq!(answer(&results, "IMG_2.jpg"), "Ignored by you");
        assert_eq!(
            results.headline(),
            (
                "1 file is not in Reference".into(),
                "4 of 5 found, 2 ignored. 28 bytes can be freed.".into()
            )
        );
        assert_eq!(results.counts(Filter::Ignored), 2);
        assert_eq!(
            show(&results, &only(Filter::Missing)),
            ["v Phone", "  notes.txt"]
        );
        assert_eq!(
            results
                .copies(match camera {
                    Item::Folder(folder) => folder,
                    _ => unreachable!(),
                })
                .folders,
            1
        );

        // The same answers as a new check.
        let again = run(&session);
        assert_eq!(again.totals(), results.totals());
        assert_eq!(again.headline(), results.headline());

        // And back.
        session
            .stop_ignoring(Side::Cleanup, 0, &Path::new("Camera").join("IMG_2.jpg"))
            .unwrap();
        assert!(results.follow(&session));
        assert_eq!(answer(&results, "Camera"), "! Keep: 1 missing");
        // After the new check, this file was not looked at.
        let mut again = again;
        assert!(!again.follow(&session));
    }

    #[test]
    fn ignoring_a_whole_folder_hides_it() {
        let disk = phone();
        let mut session = disk.session(&["Phone"], &["Photos"]);
        let mut results = run(&session);
        session.ignore(Side::Cleanup, 0, &disk.path("Phone/WhatsApp"), false);
        assert!(results.follow(&session));
        assert!(
            !show(&results, &named("whats"))
                .iter()
                .any(|row| row.contains("WhatsApp"))
        );
        assert_eq!(
            show(&results, &only(Filter::Ignored)),
            ["v Phone", "  > WhatsApp"]
        );
        assert_eq!(results.ignored_at(&disk.path("Phone/WhatsApp")), 2);
        // What the system left there goes with its folder: only one file is ignored by the user.
        assert_eq!(results.counts(Filter::Ignored), 1);
        assert_eq!(
            run(&session).counts(Filter::All),
            results.counts(Filter::All)
        );
    }

    #[test]
    fn a_folder_says_where_its_copies_are() {
        let disk = phone();
        let session = disk.session(&["Phone"], &["Photos"]);
        let results = run(&session);
        let twin = |end| results.twin(find(&results, end), &session);
        let ski = twin("Ski trip");
        assert_eq!(
            (ski.sign, &ski.name[..], &ski.note[..]),
            ("=", "Ski", "same structure and names")
        );
        assert_eq!(ski.path, Some(disk.path("Photos/2026/Ski")));
        let whatsapp = twin("WhatsApp");
        assert_eq!((whatsapp.sign, &whatsapp.name[..]), ("≈", "Ski"));
        assert_eq!(
            (&whatsapp.note[..], &whatsapp.differs[..]),
            ("in this folder", "1 renamed")
        );
        let phone = twin("Phone");
        assert_eq!(
            (phone.sign, &phone.name[..], &phone.note[..]),
            ("≠", "2026", "in 3 subfolders")
        );
        let sunset = twin("IMG_3.jpg");
        assert_eq!((sunset.sign, &sunset.name[..]), ("≈", "sunset.jpg"));
        assert_eq!(
            sunset.note,
            Path::new("2026").join("Beach").display().to_string()
        );
        assert_eq!(twin("IMG_2.jpg").note, "No copy found");
    }

    #[test]
    fn a_file_knows_its_other_copies() {
        let disk = Disk::new(&[
            ("Phone/a.jpg", "a"),
            ("Phone/b.jpg", "bb"),
            ("Photos/Best of/12.jpg", "a"),
            ("Photos/2026/a.jpg", "a"),
            ("Photos/b.jpg", "bb"),
        ]);
        let session = disk.session(&["Phone"], &["Photos"]);
        let results = run(&session);
        let [a, b] = ["Phone/a.jpg", "Phone/b.jpg"].map(|end| find(&results, end));
        let twin = results.twin(a, &session);
        assert_eq!((&twin.name[..], twin.others), ("a.jpg", 1));
        let others: Vec<_> = results.other_copies(a).collect();
        assert_eq!(others, [disk.path("Photos/Best of/12.jpg")]);
        assert_eq!(results.twin(b, &session).others, 0);
        assert_eq!(results.other_copies(b).count(), 0);
    }

    #[test]
    fn a_reference_folder_inside_cleanup_must_be_kept() {
        let disk = Disk::new(&[
            ("Disk/Phone/a.jpg", "a"),
            ("Disk/Sorted/Photos/a.jpg", "a"),
            ("Disk/Sorted/b.jpg", "a"),
        ]);
        let results = run(&disk.session(&["Disk"], &["Disk/Sorted/Photos"]));
        let answer = |end| results.answer(find(&results, end));
        assert_eq!(answer("Disk"), (Tone::Partly, "✓ Safe, keep Photos".into()));
        assert_eq!(
            answer("Sorted"),
            (Tone::Partly, "✓ Safe, keep Photos".into())
        );
        assert_eq!(answer("Phone"), (Tone::Safe, "✓ Safe to delete".into()));
        assert_eq!(answer("Photos"), (Tone::Quiet, "In Reference".into()));
        assert_eq!(answer("Photos/a.jpg"), (Tone::Quiet, "In Reference".into()));
        assert!(results.is_kept(find(&results, "Photos")));
    }

    #[test]
    fn copies_in_several_reference_folders() {
        let disk = Disk::new(&[
            ("Phone/a.jpg", "a"),
            ("Phone/b.jpg", "bb"),
            ("Photos/a.jpg", "a"),
            ("Old/b.jpg", "bb"),
        ]);
        let session = disk.session(&["Phone"], &["Photos", "Old"]);
        let results = run(&session);
        let phone = results.twin(find(&results, "Phone"), &session);
        assert_eq!((phone.sign, &phone.name[..]), ("≈", "Photos, Old"));
        assert_eq!((&phone.note[..], phone.path), ("2 folders", None));
        let photo = results.twin(find(&results, "a.jpg"), &session);
        assert_eq!(photo.note, "Photos");
    }

    #[test]
    fn every_chosen_folder_has_a_row() {
        let disk = Disk::new(&[
            ("Phone 10/a.jpg", "a"),
            ("Phone 2/a.jpg", "a"),
            ("Photos/a.jpg", "a"),
        ]);
        fs::create_dir(disk.path("Empty")).unwrap();
        let session = disk.session(&["Phone 10", "Phone 2", "Empty"], &["Photos"]);
        let results = run(&session);
        let expected = ["v Phone 2", "  a.jpg", "v Phone 10", "  a.jpg", "v Empty"];
        assert_eq!(show(&results, &View::default()), expected);
        assert_eq!(
            results.answer(find(&results, "Empty")),
            (Tone::Quiet, "No files".into())
        );
        assert!(results.is_root(find(&results, "Empty")));
        assert_eq!(results.headline().0, "Everything is in Reference");
        assert_eq!(show(&results, &only(Filter::Missing)), [""; 0]);
    }

    #[test]
    fn a_folder_that_cannot_be_read_is_not_safe() {
        // Made by hand: a test cannot rely on permissions, which do not stop an administrator.
        let root: PathBuf = std::path::absolute("Phone").unwrap();
        let file = |path: &str, status| FileResult {
            path: root.join(path),
            size: 1,
            modified: None,
            status,
        };
        let unread = || Status::CantTell("denied".into());
        let report = Report {
            cleanup: vec![root.clone()],
            reference: Vec::new(),
            files: vec![
                file("a", unread()),
                file("b", unread()),
                FileResult {
                    path: root.join("b").join("c"),
                    ..file("", Status::Empty)
                },
            ],
            rules: Vec::new(),
            reference_totals: Vec::new(),
            reference_folders: Default::default(),
            twins: Vec::new(),
            reference_problems: Vec::new(),
            bytes_read: 0,
            bytes_cached: 0,
            cache_problem: None,
        };
        let results = Results::new(Session::default(), report);
        let mut view = View::default();
        assert_eq!(show(&results, &view), ["v Phone", "  > b", "  a"]);
        let folder = results.rows(&view)[1].item;
        assert_eq!(
            results.answer(folder),
            (Tone::Unknown, "? Can’t tell".into())
        );
        view.opened.insert(1, true);
        // The folder says itself why.
        assert_eq!(
            show(&results, &view),
            ["v Phone", "  v b", "    b", "    c", "  a"]
        );
        assert_eq!(results.headline().0, "2 files could not be checked");
    }

    #[test]
    fn the_answers_change_during_a_check_and_the_rows_do_not() {
        let root: PathBuf = std::path::absolute("Phone").unwrap();
        let file = |path: &str, size, status| FileResult {
            path: root.join(path),
            size,
            modified: None,
            status,
        };
        let report = Report {
            cleanup: vec![root.clone()],
            reference: Vec::new(),
            files: vec![
                file("a/1", 30, Status::Unread),
                file("a/2", 70, Status::Unread),
                file("b/3", 10, Status::Empty),
                file("c/4", 10, Status::Unread),
            ],
            rules: Vec::new(),
            reference_totals: Vec::new(),
            reference_folders: Default::default(),
            twins: Vec::new(),
            reference_problems: Vec::new(),
            bytes_read: 0,
            bytes_cached: 0,
            cache_problem: None,
        };
        let mut results = Results::first(Session::default(), report);
        let view = View::default();
        let rows = ["v Phone", "  > a", "  > c", "  > b"];
        assert_eq!(show(&results, &view), rows);
        let answer = |results: &Results, name: &str| results.answer(find(results, name)).1;
        assert_eq!(answer(&results, "a"), "Checking…");
        assert_eq!(answer(&results, "1"), "Checking…");
        assert_eq!(answer(&results, "b"), "✓ Safe to delete");
        assert_eq!(results.headline_so_far(), "Nothing is missing so far");
        assert_eq!(results.counts(Filter::Safe), 1);
        assert_eq!(results.counts(Filter::Unread), 3);
        assert_eq!(show(&results, &only(Filter::Safe)), ["v Phone", "  > b"]);

        results.learn(vec![(0, Status::Empty)]);
        assert_eq!(answer(&results, "a"), "Checking… 30%");
        assert_eq!(answer(&results, "Phone"), "Checking… 33%");
        // It looked identical, and is not.
        results.learn(vec![(3, Status::Missing)]);
        assert_eq!(answer(&results, "c"), "! Keep: 1 missing");
        assert_eq!(answer(&results, "Phone"), "! Keep: 1 missing");
        let so_far = results.headline_so_far();
        assert_eq!(so_far, "1 file is not in Reference so far");
        assert_eq!(show(&results, &view), rows);

        results.learn(vec![(1, Status::Empty)]);
        assert_eq!(answer(&results, "a"), "✓ Safe to delete");
        results.finish(End::default());
        assert_eq!(
            show(&results, &view),
            ["v Phone", "  > c", "  > a", "  > b"]
        );
        assert_eq!(results.headline().0, "1 file is not in Reference");
    }

    #[test]
    fn long_paths_leave_room_for_the_name() {
        let path = |parts: &[&str]| -> PathBuf {
            let root = if cfg!(windows) { r"K:\" } else { "/" };
            Path::new(root).join(parts.iter().collect::<PathBuf>())
        };
        let text = |parts: &[&str]| before(&path(parts)).replace('\\', "/");
        assert!(text(&["Photos"]).ends_with('/') && text(&["Photos"]).len() <= 3);
        assert_eq!(
            text(&["home", "someone", "photos", "2026", "Ski"]),
            "…/2026/"
        );
        let long = ["home", "a rather long name", "Ski"];
        assert_eq!(text(&long), "…/");
    }
}
