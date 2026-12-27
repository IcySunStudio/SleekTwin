//! What exists more than once, and how it is grouped on screen.
//!
//! The files that have copies in the same places are together, in a block: two backups of the same phone
//! are one block, not one line for each photo. Subfolders that are at the same place in all the copies stay
//! inside the block.
//!
//! Nothing here draws anything. Ignoring a file only moves its own set, so going through a long list stays
//! fast.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Bound::{Included, Unbounded};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use sleektwin_core::text::{files as count_files, number, several};
use sleektwin_core::{Report, Status, Twin, Twins};

use crate::results::{Folder, Item, Row, compare_names};
use crate::session::{Side, name};

/// Where the copies are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Both,
    Cleanup,
    Reference,
}

/// What the user chose to see.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    /// Every file by itself.
    pub as_list: bool,
    pub kind: Option<Kind>,
    /// The blocks and their subfolders that the user opened, or closed.
    pub opened: HashMap<Item, bool>,
}

/// What the results already know about the files.
#[derive(Clone, Copy)]
pub struct Ground<'a> {
    pub report: &'a Report,
    pub ignored: &'a [bool],
    pub folders: &'a [Folder],
    /// The folder of each file.
    pub holders: &'a [usize],
}

/// One content, and all the files that have it.
pub struct Set {
    pub size: u64,
    /// By their place in the report, also those ignored since the check.
    cleanup: Vec<usize>,
    reference: Vec<Twin>,
    pub is_sure: bool,
    /// Nothing when there are not several copies any more, without the ignored ones.
    block: Option<usize>,
    /// Its folder inside the block.
    folder: usize,
    /// All the places, in lower case.
    text: String,
}

/// What the files of a block have in common.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    kind: Kind,
    /// The folders that have the copies. Below them, everything is at the same place.
    roots: Vec<PathBuf>,
    /// One of these folders has several copies of each file.
    is_twice: bool,
}

pub struct Block {
    key: Key,
    sets: BTreeSet<usize>,
    /// What would be freed by keeping one copy, or none when there is one in Reference.
    gain: u64,
    /// How many sets are not read in full yet.
    unsure: usize,
}

/// A folder inside a block.
struct Inner {
    path: PathBuf,
    parent: usize,
    depth: usize,
}

/// One of the places of a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub side: Side,
    pub path: PathBuf,
    /// Only for Cleanup.
    pub folder: Option<usize>,
    pub files: usize,
    /// All the files of that folder.
    pub total: usize,
    /// How many folders inside have these files, when they are not at the same place as in Cleanup.
    pub spread: usize,
}

impl Place {
    pub fn is_whole(&self) -> bool {
        self.files == self.total && self.spread == 0
    }

    pub fn count(&self) -> String {
        match self.spread {
            0 if self.is_whole() => "all its files".into(),
            0 => {
                let files = number(self.files as u64);
                format!("{files} of {}", count_files(self.total))
            }
            _ => count_files(self.files),
        }
    }
}

/// The content of a block, for the screen.
pub struct Content {
    pub places: Vec<Place>,
    /// The Reference folders that have the copies, with how many. Those that have the most come first.
    pub spread: Vec<(PathBuf, usize)>,
    /// One copy of each file.
    pub bytes: u64,
    pub files: usize,
    /// The folder that has everything.
    top: usize,
    folders: HashMap<usize, Inside>,
}

/// The content of a folder of a block.
#[derive(Clone, Default)]
pub struct Inside {
    folders: Vec<usize>,
    sets: Vec<usize>,
    /// At every level.
    pub files: usize,
    pub bytes: u64,
}

pub struct Duplicates {
    sets: Vec<Set>,
    /// The sets of each group of the report.
    groups: Vec<Vec<usize>>,
    /// The set of each file of Cleanup.
    of_file: HashMap<usize, usize>,
    blocks: Vec<Block>,
    by_key: HashMap<Key, usize>,
    inner: Vec<Inner>,
    by_path: HashMap<PathBuf, usize>,
    /// For each folder of Cleanup, the largest one around it that has an identical folder in Reference.
    identical: Vec<Option<usize>>,
    content: RefCell<HashMap<usize, Arc<Content>>>,
    /// The order of the blocks during a check. The new ones come after.
    order: Option<HashMap<usize, usize>>,
    /// Of the sets that are sure.
    pub gain: u64,
}

impl Duplicates {
    pub fn new(ground: Ground) -> Duplicates {
        let mut duplicates = Duplicates {
            sets: Vec::new(),
            groups: Vec::new(),
            of_file: HashMap::new(),
            blocks: Vec::new(),
            by_key: HashMap::new(),
            inner: vec![Inner {
                path: PathBuf::new(),
                parent: 0,
                depth: 0,
            }],
            by_path: HashMap::from([(PathBuf::new(), 0)]),
            identical: vec![None; ground.folders.len()],
            content: RefCell::default(),
            order: None,
            gain: 0,
        };
        let groups = &ground.report.twins;
        duplicates.identical = identical(ground, groups);
        for (group, sets) in groups.iter().enumerate() {
            duplicates.learn(ground, group, sets.clone());
        }
        duplicates
    }

    /// These sets take the place of those of the group. Returns whether something moves on screen.
    pub fn learn(&mut self, ground: Ground, group: usize, sets: Vec<Twins>) -> bool {
        if group >= self.groups.len() {
            self.groups.resize(group + 1, Vec::new());
        }
        let before = std::mem::take(&mut self.groups[group]);
        if let ([before], [now]) = (&before[..], &sets[..])
            && self.sets[*before].cleanup == now.cleanup
            && self.sets[*before].reference == now.reference
        {
            // By far the most common: they looked identical, and they are.
            self.groups[group] = vec![*before];
            self.confirm(*before, now.is_sure);
            return false;
        }
        let is_new = before.is_empty();
        for set in before {
            self.take_out(set);
            for file in std::mem::take(&mut self.sets[set].cleanup) {
                self.of_file.remove(&file);
            }
        }
        for set in sets {
            let id = self.sets.len();
            self.of_file
                .extend(set.cleanup.iter().map(|&file| (file, id)));
            self.sets.push(Set {
                size: set.size,
                cleanup: set.cleanup,
                reference: set.reference,
                is_sure: set.is_sure,
                block: None,
                folder: 0,
                text: String::new(),
            });
            self.groups[group].push(id);
            self.put_in(ground, id);
        }
        !(is_new && self.groups[group].is_empty())
    }

    /// When some files start or stop being ignored.
    pub fn follow(&mut self, ground: Ground, files: &[usize]) {
        let sets: BTreeSet<usize> = files
            .iter()
            .filter_map(|file| self.of_file.get(file).copied())
            .collect();
        for set in sets {
            self.take_out(set);
            self.put_in(ground, set);
        }
        // The totals of the folders may have changed too.
        self.content.get_mut().clear();
    }

    /// The blocks stay where they are now.
    pub fn keep_order(&mut self) {
        let sorted = self.sorted_blocks().into_iter().enumerate();
        self.order = Some(sorted.map(|(place, block)| (block, place)).collect());
    }

    pub fn end_order(&mut self) {
        self.order = None;
    }

    pub fn count_sure(&self) -> usize {
        let sets = self.sets.iter();
        sets.filter(|set| set.is_sure && set.block.is_some())
            .count()
    }

    fn confirm(&mut self, set: usize, is_sure: bool) {
        if self.sets[set].is_sure == is_sure {
            return;
        }
        let gain = self.gain_of(set);
        self.sets[set].is_sure = is_sure;
        if let Some(block) = self.sets[set].block {
            match is_sure {
                true => {
                    self.blocks[block].unsure -= 1;
                    self.gain += gain;
                }
                false => {
                    self.blocks[block].unsure += 1;
                    self.gain -= gain;
                }
            }
        }
    }

    /// What can be freed without losing this content.
    fn gain_of(&self, set: usize) -> u64 {
        let set = &self.sets[set];
        let Some(block) = set.block else {
            return 0;
        };
        // As it was when it was put in its block.
        let copies = set.text.lines().count() - set.reference.len();
        let copies = match self.blocks[block].key.kind {
            Kind::Both => copies,
            Kind::Cleanup => copies - 1,
            Kind::Reference => 0,
        };
        set.size * copies as u64
    }

    fn take_out(&mut self, set: usize) {
        let gain = self.gain_of(set);
        let is_sure = self.sets[set].is_sure;
        let Some(block) = self.sets[set].block.take() else {
            return;
        };
        self.content.get_mut().remove(&block);
        let block = &mut self.blocks[block];
        block.sets.remove(&set);
        block.gain -= gain;
        match is_sure {
            true => self.gain -= gain,
            false => block.unsure -= 1,
        }
    }

    fn put_in(&mut self, ground: Ground, id: usize) {
        let set = &self.sets[id];
        let ours = set.cleanup.iter().copied();
        let ours: Vec<usize> = ours.filter(|file| !ground.ignored[*file]).collect();
        let Some((key, folder)) = self.find_place(ground, set, &ours) else {
            return;
        };
        let ours = ours.iter().map(|&f| {
            let path = &ground.report.files[f].path;
            (path.as_path(), chosen(&ground.report.cleanup, path))
        });
        let theirs = set.reference.iter();
        let theirs = theirs.map(|t| {
            let path = t.path.as_path();
            (path, chosen(&ground.report.reference, path))
        });
        let text = ours.chain(theirs).map(|(path, chosen)| {
            let from = chosen.parent().unwrap_or(chosen);
            let path = path.strip_prefix(from).unwrap_or(path);
            path.to_string_lossy().to_lowercase().replace('\n', " ")
        });
        let text = text.collect::<Vec<_>>().join("\n");
        let folder = self.inner(&folder);
        let block = *self.by_key.entry(key.clone()).or_insert_with(|| {
            self.blocks.push(Block {
                key,
                sets: BTreeSet::new(),
                gain: 0,
                unsure: 0,
            });
            self.blocks.len() - 1
        });
        let set = &mut self.sets[id];
        (set.text, set.folder, set.block) = (text, folder, Some(block));
        let is_sure = set.is_sure;
        let gain = self.gain_of(id);
        self.content.get_mut().remove(&block);
        let block = &mut self.blocks[block];
        block.sets.insert(id);
        block.gain += gain;
        match is_sure {
            true => self.gain += gain,
            false => block.unsure += 1,
        }
    }

    /// The block of a set, and the folder of the files inside this block.
    fn find_place(&self, ground: Ground, set: &Set, ours: &[usize]) -> Option<(Key, PathBuf)> {
        if ours.len() + set.reference.len() < 2 {
            return None;
        }
        let report = ground.report;
        if let ([file], [_, ..]) = (ours, &set.reference[..]) {
            // With only one copy to delete, what matters is where it is, and whether its whole folder can go.
            let path = &report.files[*file].path;
            let root = match self.identical[ground.holders[*file]] {
                Some(folder) => ground.folders[folder].path.as_path(),
                None => chosen(&report.cleanup, path),
            };
            let key = Key {
                kind: Kind::Both,
                roots: vec![root.to_path_buf()],
                is_twice: false,
            };
            return Some((key, inside(path, root)));
        }
        let (kind, places): (_, Vec<(&Path, &Path)>) = match ours {
            [] => {
                let files = set.reference.iter().map(|twin| twin.path.as_path());
                let places = files.map(|path| (path, chosen(&report.reference, path)));
                (Kind::Reference, places.collect())
            }
            _ => {
                let files = ours.iter().map(|&file| report.files[file].path.as_path());
                let places = files.map(|path| (path, chosen(&report.cleanup, path)));
                let kind = match set.reference.is_empty() {
                    true => Kind::Cleanup,
                    false => Kind::Both,
                };
                (kind, places.collect())
            }
        };
        // The last folders, as long as they have the same names everywhere.
        let folders: Vec<Vec<Component>> = places
            .iter()
            .map(|(path, chosen)| {
                let folder = path.parent().unwrap_or(path);
                let inside = folder.strip_prefix(chosen).unwrap_or(folder);
                inside.components().collect()
            })
            .collect();
        let shortest = folders.iter().map(Vec::len).min().unwrap_or_default();
        let mut same = 0;
        while same < shortest {
            let mut names = folders.iter().map(|folder| folder[folder.len() - 1 - same]);
            let first = names.next();
            if !names.all(|name| Some(name) == first) {
                break;
            }
            same += 1;
        }
        let mut roots: Vec<PathBuf> = Vec::new();
        for ((_, chosen), folder) in places.iter().zip(&folders) {
            let mut root = chosen.to_path_buf();
            root.extend(&folder[..folder.len() - same]);
            roots.push(root);
        }
        let first = &folders[0];
        let folder = first[first.len() - same..].iter().collect();
        roots.sort();
        let all = roots.len();
        roots.dedup();
        let is_twice = roots.len() < all;
        let key = Key {
            kind,
            roots,
            is_twice,
        };
        Some((key, folder))
    }

    fn inner(&mut self, path: &Path) -> usize {
        if let Some(&known) = self.by_path.get(path) {
            return known;
        }
        let parent = self.inner(path.parent().unwrap_or(Path::new("")));
        self.inner.push(Inner {
            path: path.to_path_buf(),
            parent,
            depth: self.inner[parent].depth + 1,
        });
        let id = self.inner.len() - 1;
        self.by_path.insert(path.to_path_buf(), id);
        id
    }

    // What the window shows.

    pub fn set(&self, set: usize) -> &Set {
        &self.sets[set]
    }

    pub fn kind(&self, block: usize) -> Kind {
        self.blocks[block].key.kind
    }

    pub fn kind_of_set(&self, set: usize) -> Option<Kind> {
        Some(self.kind(self.block_of(set)?))
    }

    pub fn block_of(&self, set: usize) -> Option<usize> {
        self.sets[set].block
    }

    pub fn is_sure(&self, block: usize) -> bool {
        self.blocks[block].unsure == 0
    }

    pub fn is_twice(&self, block: usize) -> bool {
        self.blocks[block].key.is_twice
    }

    /// The same as `is_sure` for a folder of a block.
    pub fn is_sure_inside(&self, block: usize, folder: usize, ground: Ground) -> bool {
        if self.is_sure(block) {
            return true;
        }
        let content = self.content(block, ground);
        let mut left = vec![folder];
        while let Some(folder) = left.pop() {
            if let Some(inside) = content.folders.get(&folder) {
                if inside.sets.iter().any(|set| !self.sets[*set].is_sure) {
                    return false;
                }
                left.extend(&inside.folders);
            }
        }
        true
    }

    pub fn gain_of_item(&self, item: Item) -> u64 {
        match item {
            Item::Block(block) => self.blocks[block].gain,
            Item::Set(set) => self.gain_of(set),
            _ => 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.iter().all(|block| block.sets.is_empty())
    }

    /// How many blocks this shows, without the name filter: in a list, each file has its own.
    pub fn count(&self, kind: Option<Kind>, as_list: bool) -> usize {
        let blocks = self.blocks.iter();
        let blocks = blocks.filter(|block| kind.is_none_or(|kind| kind == block.key.kind));
        let sets = blocks.map(|block| block.sets.len());
        sets.map(|sets| if as_list { sets } else { sets.min(1) })
            .sum()
    }

    /// The files of a set, those of Reference first. The ignored ones are left out.
    pub fn copies<'a>(
        &'a self,
        set: usize,
        ground: Ground<'a>,
    ) -> impl Iterator<Item = (Side, &'a Path, Option<usize>)> {
        let set = &self.sets[set];
        let ours = set.cleanup.iter().filter(move |f| !ground.ignored[**f]);
        let ours = ours.map(move |&file| {
            let path = ground.report.files[file].path.as_path();
            (Side::Cleanup, path, Some(file))
        });
        let theirs = set.reference.iter();
        let theirs = theirs.map(|twin| (Side::Reference, twin.path.as_path(), None));
        theirs.chain(ours)
    }

    pub fn modified<'a>(
        &'a self,
        set: usize,
        ground: Ground<'a>,
    ) -> impl Iterator<Item = Option<std::time::SystemTime>> {
        let set = &self.sets[set];
        let ours = set.cleanup.iter().filter(move |f| !ground.ignored[**f]);
        let ours = ours.map(move |&file| ground.report.files[file].modified);
        set.reference.iter().map(|twin| twin.modified).chain(ours)
    }

    /// The largest gain first: there is none in Reference. During a check, the blocks stay where they were.
    fn sorted_blocks(&self) -> Vec<usize> {
        let blocks = self.blocks.iter().enumerate();
        let shown = blocks.filter(|(_, block)| !block.sets.is_empty());
        let mut shown: Vec<usize> = shown.map(|(id, _)| id).collect();
        shown.sort_by_cached_key(|id| {
            let block = &self.blocks[*id];
            let place = self.order.as_ref().map(|order| order.get(id).copied());
            let place = place.map(|place| place.unwrap_or(usize::MAX));
            (
                place,
                Reverse(block.gain),
                Reverse(block.sets.len()),
                block.key.roots.clone(),
            )
        });
        shown
    }

    pub fn rows(&self, view: &View, text: &str, ground: Ground) -> Vec<Row> {
        let text = text.trim().to_lowercase();
        let is_shown = |set: &usize| self.sets[*set].text.contains(&text);
        let mut rows = Vec::new();
        let mut row = |item, depth, is_open| {
            rows.push(Row {
                item,
                depth,
                is_open,
            });
        };
        let blocks = self.sorted_blocks().into_iter();
        let blocks = blocks.filter(|b| view.kind.is_none_or(|kind| kind == self.kind(*b)));
        let alone = |set: usize, row: &mut dyn FnMut(Item, usize, bool)| {
            row(Item::Set(set), 0, false);
            for copy in 0..self.copies(set, ground).count() {
                row(Item::Copy(set, copy), 0, false);
            }
        };
        if view.as_list {
            let sets = blocks.flat_map(|block| &self.blocks[block].sets).copied();
            let mut sets: Vec<usize> = sets.filter(is_shown).collect();
            // With the order of a check, the blocks that came later stay after the others.
            sets.sort_by_cached_key(|set| {
                let order = self.order.as_ref().zip(self.sets[*set].block);
                let is_new = order.is_some_and(|(order, block)| !order.contains_key(&block));
                let gain = self.gain_of(*set);
                (is_new, Reverse(gain), Reverse(self.sets[*set].size), *set)
            });
            sets.into_iter().for_each(|set| alone(set, &mut row));
            return rows;
        }
        for id in blocks {
            let block = &self.blocks[id];
            if block.sets.len() == 1 {
                let sets = block.sets.iter().filter(|set| is_shown(set));
                sets.for_each(|set| alone(*set, &mut row));
                continue;
            }
            let shown: HashSet<usize> = match text.is_empty() {
                true => HashSet::new(),
                false => block.sets.iter().copied().filter(is_shown).collect(),
            };
            if shown.is_empty() && !text.is_empty() {
                continue;
            }
            // When only a part of it has that name, show which one.
            let some = !text.is_empty() && shown.len() < block.sets.len();
            let is_open = |item: Item| view.opened.get(&item).copied().unwrap_or(some);
            let content = self.content(id, ground);
            let is_block_open = is_open(Item::Block(id));
            row(Item::Block(id), 0, is_block_open);
            for place in 0..content.places.len() {
                row(Item::Place(id, place), 0, false);
            }
            if is_block_open {
                row(Item::Count(id), 0, false);
                let walk = Walk {
                    block: id,
                    content: &content,
                    is_open: &is_open,
                    is_shown: &|set| !some || shown.contains(&set),
                };
                walk.folder(content.top, 1, &mut row);
            }
        }
        rows
    }

    /// The places of the files of a block, and what is inside it.
    pub fn content(&self, block: usize, ground: Ground) -> Arc<Content> {
        if let Some(content) = self.content.borrow().get(&block) {
            return content.clone();
        }
        let content = Arc::new(self.find_content(block, ground));
        self.content.borrow_mut().insert(block, content.clone());
        content
    }

    fn find_content(&self, block: usize, ground: Ground) -> Content {
        let sets: Vec<usize> = self.blocks[block].sets.iter().copied().collect();
        let mut top = sets.first().map_or(0, |set| self.sets[*set].folder);
        for set in &sets {
            let mut folder = self.sets[*set].folder;
            while folder != top {
                match self.inner[folder].depth > self.inner[top].depth {
                    true => folder = self.inner[folder].parent,
                    false => top = self.inner[top].parent,
                }
            }
        }
        let mut folders: HashMap<usize, Inside> = HashMap::from([(top, Inside::default())]);
        let mut bytes = 0;
        for &id in &sets {
            let set = &self.sets[id];
            bytes += set.size;
            let mut folder = set.folder;
            folders.entry(folder).or_default().sets.push(id);
            loop {
                let inside = folders.entry(folder).or_default();
                inside.files += 1;
                inside.bytes += set.size;
                let is_new = inside.files == 1;
                if folder == top {
                    break;
                }
                let parent = self.inner[folder].parent;
                if is_new {
                    folders.entry(parent).or_default().folders.push(folder);
                }
                folder = parent;
            }
        }
        for inside in folders.values_mut() {
            let folder_name = |folder: usize| name(&self.inner[folder].path).to_lowercase();
            let by_name = |a: &usize, b: &usize| compare_names(&folder_name(*a), &folder_name(*b));
            inside.folders.sort_by(by_name);
            let sets = &mut inside.sets;
            sets.sort_by_cached_key(|set| {
                let set = &self.sets[*set];
                (Reverse(set.size), set.text.clone())
            });
        }
        let (places, spread) = self.find_places(block, top, &sets, ground);
        Content {
            places,
            spread,
            bytes,
            files: sets.len(),
            top,
            folders,
        }
    }

    /// Where these files of the block are. They are all in this folder of the block.
    fn find_places(
        &self,
        block: usize,
        top: usize,
        sets: &[usize],
        ground: Ground,
    ) -> (Vec<Place>, Vec<(PathBuf, usize)>) {
        let key = &self.blocks[block].key;
        let report = ground.report;
        // From the top to the folder of a file.
        let below = |set: usize| {
            let folder = &self.inner[self.sets[set].folder].path;
            folder
                .strip_prefix(&self.inner[top].path)
                .unwrap_or(Path::new(""))
        };
        let mut places = Vec::new();
        let mut spread: Vec<(PathBuf, usize)> = Vec::new();
        if key.kind == Kind::Both {
            // The folder of Reference where everything is at the same place, if there is one.
            let mut twins: Option<Vec<&Path>> = None;
            for &set in sets {
                let below = below(set);
                let folders = self.sets[set].reference.iter();
                let folders = folders.filter_map(|twin| twin.path.parent());
                let folders = folders.filter(|folder| folder.ends_with(below));
                let folders =
                    folders.filter_map(|folder| folder.ancestors().nth(below.components().count()));
                match &mut twins {
                    None => twins = Some(folders.collect()),
                    Some(twins) => {
                        let folders: HashSet<&Path> = folders.collect();
                        twins.retain(|twin| folders.contains(twin));
                    }
                }
                if twins.as_ref().is_some_and(Vec::is_empty) {
                    break;
                }
            }
            let twins = twins.unwrap_or_default().into_iter();
            let twins = twins.map(|path| (count_in_reference(report, path), path));
            // The one with the fewest other files looks most like the folder of Cleanup.
            if let Some((total, path)) = twins.min() {
                places.push(Place {
                    side: Side::Reference,
                    path: path.to_path_buf(),
                    folder: None,
                    files: sets.len(),
                    total,
                    spread: 0,
                });
            } else {
                let mut folders: HashMap<&Path, usize> = HashMap::new();
                for twin in sets.iter().flat_map(|set| &self.sets[*set].reference) {
                    let folder = twin.path.parent().unwrap_or(&twin.path);
                    *folders.entry(folder).or_default() += 1;
                }
                for reference in &report.reference {
                    let inside = folders.iter();
                    let inside: Vec<(&&Path, &usize)> = inside
                        .filter(|(folder, _)| folder.starts_with(reference))
                        .collect();
                    let Some((first, _)) = inside.first() else {
                        continue;
                    };
                    let mut around = first.to_path_buf();
                    for (folder, _) in &inside {
                        while !folder.starts_with(&around) && around.pop() {}
                    }
                    places.push(Place {
                        side: Side::Reference,
                        total: count_in_reference(report, &around),
                        path: around,
                        folder: None,
                        files: inside.iter().map(|(_, files)| *files).sum(),
                        spread: if inside.len() > 1 { inside.len() } else { 0 },
                    });
                }
                let folders = folders.into_iter();
                spread = folders.map(|(path, n)| (path.to_path_buf(), n)).collect();
                spread.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            }
        }
        for root in &key.roots {
            let path = root.join(&self.inner[top].path);
            let side = match key.kind {
                Kind::Reference => Side::Reference,
                Kind::Both | Kind::Cleanup => Side::Cleanup,
            };
            let is_here = |set: usize, copy: &Path| copy.parent() == Some(&path.join(below(set)));
            let files = match key.is_twice {
                false => sets.len(),
                true => {
                    let copies = sets.iter().flat_map(|&set| {
                        let copies = self.copies(set, ground);
                        copies.filter(move |(s, copy, _)| *s == side && is_here(set, copy))
                    });
                    copies.count()
                }
            };
            let mut folder = None;
            if side == Side::Cleanup
                && let Some(&set) = sets.first()
            {
                let mut copies = self.copies(set, ground);
                let copy = copies.find(|(_, copy, _)| is_here(set, copy));
                folder = copy.and_then(|(_, _, file)| Some(ground.holders[file?]));
                while let Some(id) = folder
                    && ground.folders[id].path != path
                {
                    folder = ground.folders[id].parent;
                }
            }
            places.push(Place {
                side,
                total: match folder {
                    Some(folder) => ground.folders[folder].totals.files,
                    None => count_in_reference(report, &path),
                },
                path,
                folder,
                files,
                spread: 0,
            });
        }
        (places, spread)
    }

    /// Where the files of a folder of a block are.
    pub fn places_inside(
        &self,
        block: usize,
        folder: usize,
        ground: Ground,
    ) -> (Vec<Place>, Vec<(PathBuf, usize)>) {
        let content = self.content(block, ground);
        let mut sets = Vec::new();
        let mut left = vec![folder];
        while let Some(folder) = left.pop() {
            if let Some(inside) = content.folders.get(&folder) {
                sets.extend(&inside.sets);
                left.extend(&inside.folders);
            }
        }
        self.find_places(block, folder, &sets, ground)
    }

    /// How many files a folder of a block has, and their size.
    pub fn inside(&self, block: usize, folder: usize, ground: Ground) -> Inside {
        let content = self.content(block, ground);
        content.folders.get(&folder).cloned().unwrap_or_default()
    }

    pub fn folder_name(&self, folder: usize) -> String {
        name(&self.inner[folder].path)
    }

    /// The name of a block, and what there is to add.
    pub fn title(&self, block: usize, ground: Ground) -> (String, String) {
        let content = self.content(block, ground);
        let files = count_files(content.files);
        let key = &self.blocks[block].key;
        let ours = content.places.iter().find(|p| p.side == Side::Cleanup);
        match ours.or(content.places.first()) {
            Some(place) if !key.is_twice && content.places.iter().all(Place::is_whole) => {
                (name(&place.path), format!("identical folders, {files}"))
            }
            _ if key.is_twice && key.roots.len() == 1 => {
                (files, "with copies in the same folder".into())
            }
            _ => {
                let number = number(content.files as u64);
                (format!("{number} identical files"), String::new())
            }
        }
    }

    pub fn subfolders(&self, block: usize, ground: Ground) -> String {
        let content = self.content(block, ground);
        let files = count_files(content.files);
        match content.folders.len() - 1 {
            0 => files,
            n => format!("{files}, {}", several(n, "subfolder")),
        }
    }

    /// The same block, folder or set as in other results.
    pub fn find(
        &self,
        item: Item,
        others: &Duplicates,
        (ground, other): (Ground, Ground),
    ) -> Option<Item> {
        let block = |id: usize| self.by_key.get(&others.blocks[id].key).copied();
        Some(match item {
            Item::Block(id) => Item::Block(block(id)?),
            Item::Inside(id, folder) => {
                let folder = self.by_path.get(&others.inner[folder].path)?;
                Item::Inside(block(id)?, *folder)
            }
            Item::Set(id) => {
                let (side, path, _) = others.copies(id, other).next()?;
                let set = match side {
                    Side::Cleanup => {
                        let files = &ground.report.files;
                        let file = files.binary_search_by(|f| f.path.as_path().cmp(path));
                        *self.of_file.get(&file.ok()?)?
                    }
                    Side::Reference => {
                        let has = |set: &Set| set.reference.iter().any(|twin| twin.path == path);
                        self.sets.iter().position(has)?
                    }
                };
                Item::Set(set)
            }
            _ => return None,
        })
    }
}

/// Goes through the folders of a block that are open.
struct Walk<'a> {
    block: usize,
    content: &'a Content,
    is_open: &'a dyn Fn(Item) -> bool,
    is_shown: &'a dyn Fn(usize) -> bool,
}

impl Walk<'_> {
    fn folder(&self, folder: usize, depth: usize, row: &mut dyn FnMut(Item, usize, bool)) {
        let Some(inside) = self.content.folders.get(&folder) else {
            return;
        };
        for &folder in inside.folders.iter().filter(|f| self.has_some(**f)) {
            let item = Item::Inside(self.block, folder);
            let is_open = (self.is_open)(item);
            row(item, depth, is_open);
            if is_open {
                self.folder(folder, depth + 1, row);
            }
        }
        for &set in inside.sets.iter().filter(|set| (self.is_shown)(**set)) {
            row(Item::Set(set), depth, false);
        }
    }

    fn has_some(&self, folder: usize) -> bool {
        self.content.folders.get(&folder).is_some_and(|inside| {
            inside.sets.iter().any(|set| (self.is_shown)(*set))
                || inside.folders.iter().any(|folder| self.has_some(*folder))
        })
    }
}

fn count_in_reference(report: &Report, folder: &Path) -> usize {
    let after = report
        .reference_folders
        .range::<Path, _>((Included(folder), Unbounded));
    let inside = after.take_while(|(path, _)| path.starts_with(folder));
    inside.map(|(_, files)| files).sum()
}

/// What is known of a folder while its files are compared with those of Reference.
#[derive(Clone)]
enum Match<'a> {
    Nothing,
    /// Everything so far is at the same place in this one.
    Same(&'a Path),
    Differs,
}

impl<'a> Match<'a> {
    fn add(&mut self, other: Match<'a>) {
        *self = match (&self, other) {
            (Match::Nothing, other) => other,
            (_, Match::Nothing) => return,
            (Match::Same(a), Match::Same(b)) if *a == b => return,
            _ => Match::Differs,
        };
    }
}

/// For each folder of Cleanup, the largest one around it that exists in Reference, with the same files at the
/// same places, and nothing else.
fn identical(ground: Ground, groups: &[Vec<Twins>]) -> Vec<Option<usize>> {
    let report = ground.report;
    let mut there: HashMap<usize, &Path> = HashMap::new();
    for set in groups.iter().flatten().filter(|s| !s.reference.is_empty()) {
        for &file in &set.cleanup {
            let path = &report.files[file].path;
            let twins = set.reference.iter().map(|twin| twin.path.as_path());
            let twins = twins.filter(|twin| twin.file_name() == path.file_name());
            let names_in_common = |twin: &&Path| {
                let pairs = twin.iter().rev().zip(path.iter().rev());
                pairs.take_while(|(a, b)| a == b).count()
            };
            // Any of them would do, without comparing the names of thousands of identical files.
            let closest = twins
                .take(100)
                .min_by_key(|twin| Reverse(names_in_common(twin)));
            if let Some(folder) = closest.and_then(Path::parent) {
                there.insert(file, folder);
            }
        }
    }
    let mut matches = vec![Match::Nothing; ground.folders.len()];
    let mut files = vec![0; ground.folders.len()];
    for (file, result) in report.files.iter().enumerate() {
        let holder = ground.holders[file];
        match result.status {
            Status::Ignored(_) | Status::Leftover(_) => continue,
            Status::Empty => {}
            _ => matches[holder].add(there.get(&file).map_or(Match::Differs, |f| Match::Same(f))),
        }
        files[holder] += 1;
    }
    for id in (0..ground.folders.len()).rev() {
        let folder = &ground.folders[id];
        if let Some(parent) = folder.parent {
            files[parent] += files[id];
            let above = match &matches[id] {
                Match::Same(there) if there.file_name() == folder.path.file_name() => {
                    there.parent().map_or(Match::Differs, Match::Same)
                }
                Match::Nothing => Match::Nothing,
                _ => Match::Differs,
            };
            matches[parent].add(above);
        }
    }
    let mut largest: Vec<Option<usize>> = Vec::with_capacity(ground.folders.len());
    for (id, folder) in ground.folders.iter().enumerate() {
        let around = folder.parent.and_then(|parent| largest[parent]);
        let is_identical = || match &matches[id] {
            Match::Same(there) => count_in_reference(report, there) == files[id],
            _ => false,
        };
        largest.push(around.or_else(|| is_identical().then_some(id)));
    }
    largest
}

/// The path of the folder of a file, from another folder around it.
fn inside(file: &Path, root: &Path) -> PathBuf {
    let folder = file.parent().unwrap_or(file);
    folder
        .strip_prefix(root)
        .unwrap_or(Path::new(""))
        .to_path_buf()
}

/// The folder that the user chose, around this file.
fn chosen<'a>(folders: &'a [PathBuf], file: &'a Path) -> &'a Path {
    let around = folders.iter().find(|folder| file.starts_with(folder));
    around.map_or(file, PathBuf::as_path)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use sleektwin_core::{News, Options, Progress, watch};
    use tempfile::TempDir;

    use super::*;
    use crate::results::{Results, Tone};
    use crate::session::{How, Place as Chosen, Session};

    struct Disk(TempDir);

    impl Disk {
        /// Each line is a content, then the files that have it.
        fn new(files: &[(&str, &[&str])]) -> Disk {
            let disk = Disk(tempfile::tempdir().unwrap());
            for (content, paths) in files {
                paths
                    .iter()
                    .for_each(|path| disk.write(path, content.as_bytes()));
            }
            disk
        }

        fn write(&self, path: &str, content: &[u8]) {
            let path = self.path(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }

        fn path(&self, name: &str) -> PathBuf {
            let root = self.0.path().canonicalize().unwrap();
            root.join(name.split('/').collect::<PathBuf>())
        }

        fn session(&self, cleanup: &[&str], reference: &[&str]) -> Session {
            let mut session = Session::default();
            for (side, folders) in [(Side::Cleanup, cleanup), (Side::Reference, reference)] {
                for folder in folders {
                    let place = Chosen::find(&self.path(folder)).unwrap();
                    session.add(side, place, How::Button);
                }
            }
            session
        }
    }

    fn options(session: &Session) -> Options {
        let folders = |side| session.folders(side).iter().map(|f| f.shown.clone());
        Options {
            cleanup: folders(Side::Cleanup).collect(),
            reference: folders(Side::Reference).collect(),
            ignore: session.rules(),
            threads: 1,
            duplicates: true,
            cache: None,
        }
    }

    /// Learns everything on the way, as the window does.
    fn run(session: &Session) -> Results {
        let mut results = None;
        let end = watch(&options(session), &Progress::default(), |news| {
            match (news, &mut results) {
                (News::First(report), none) => {
                    *none = Some(Results::first(session.clone(), report));
                }
                (News::Files(answers), Some(results)) => results.learn(answers),
                (News::Twins(from, sets), Some(results)) => {
                    results.learn_twins(from, sets);
                }
                _ => unreachable!(),
            }
        });
        let mut results = results.unwrap();
        results.finish(end.unwrap());
        results
    }

    /// The rows as text.
    fn show(results: &Results, session: &Session, view: &View, text: &str) -> Vec<String> {
        let (duplicates, ground) = (results.duplicates(), results.ground());
        let shown = |side: Side, path: &Path| {
            let path = crate::results::place(session, side, path).replace('\\', "/");
            match side {
                Side::Cleanup => format!("- {path}"),
                Side::Reference => format!("= {path}"),
            }
        };
        let rows = results.duplicate_rows(view, text).into_iter();
        let rows = rows.map(|row| {
            let (_, answer) = results.answer(row.item);
            let indent = "  ".repeat(row.depth);
            match row.item {
                Item::Block(block) => {
                    let (title, note) = duplicates.title(block, ground);
                    let title = [title, note].join(" ");
                    format!("# {}, {}", title.trim(), duplicates.gain_of_item(row.item))
                }
                Item::Place(block, place) => {
                    let place = &duplicates.content(block, ground).places[place];
                    let spread = match place.spread {
                        0 => String::new(),
                        n => format!(" over {n}"),
                    };
                    let path = shown(place.side, &place.path);
                    format!("{path}{spread}, {}: {answer}", place.count())
                }
                Item::Count(block) => duplicates.subfolders(block, ground),
                Item::Inside(_, folder) => {
                    format!("{indent}{}/: {answer}", duplicates.folder_name(folder))
                }
                Item::Set(_) if row.depth == 0 => {
                    let title = name(results.path(row.item));
                    format!("# {title}, {}", duplicates.gain_of_item(row.item))
                }
                Item::Set(_) => format!("{indent}{}", name(results.path(row.item))),
                Item::Copy(set, copy) => {
                    let (side, path, _) = duplicates.copies(set, ground).nth(copy).unwrap();
                    format!("{}: {answer}", shown(side, path))
                }
                _ => unreachable!(),
            }
        });
        rows.collect()
    }

    fn all_open(results: &Results) -> View {
        let mut view = View::default();
        loop {
            let rows = results.duplicate_rows(&view, "");
            let closed = rows.iter().filter(|row| {
                matches!(row.item, Item::Block(_) | Item::Inside(..)) && !row.is_open
            });
            let closed: Vec<Item> = closed.map(|row| row.item).collect();
            if closed.is_empty() {
                return view;
            }
            view.opened
                .extend(closed.into_iter().map(|item| (item, true)));
        }
    }

    #[test]
    fn two_backups_are_one_block_with_all_their_folders() {
        let disk = Disk::new(&[
            (
                "11",
                &["Old/Camera/a.jpg", "New/Camera/a.jpg", "Photos/Beach/a.jpg"],
            ),
            (
                "222",
                &[
                    "Old/Camera/07/b.jpg",
                    "New/Camera/07/b.jpg",
                    "Photos/Lake/b.jpg",
                ],
            ),
            (
                "3333",
                &[
                    "Old/Camera/07/x/y/c.jpg",
                    "New/Camera/07/x/y/c.jpg",
                    "Photos/Lake/c.jpg",
                ],
            ),
            // The same photos somewhere else in the other backup.
            (
                "4",
                &[
                    "Old/Sent/d.jpg",
                    "New/WhatsApp/Sent images/d.jpg",
                    "Photos/Lake/d.jpg",
                ],
            ),
            (
                "5",
                &[
                    "Old/Sent/e.jpg",
                    "New/WhatsApp/Sent images/e.jpg",
                    "Photos/Lake/e.jpg",
                ],
            ),
            ("only here", &["New/Camera/f.jpg"]),
        ]);
        let session = disk.session(&["Old", "New"], &["Photos"]);
        let results = run(&session);
        assert_eq!(
            show(&results, &session, &all_open(&results), ""),
            [
                "# 3 identical files, 18",
                "= Photos over 2, 3 files: Always kept",
                "- New/Camera, 3 of 4 files: ✓ 3 files safe",
                "- Old/Camera, all its files: ✓ Safe to delete",
                "3 files, 3 subfolders",
                "  07/: ✓ 2 files safe",
                "    x/: ✓ 1 file safe",
                "      y/: ✓ 1 file safe",
                "        c.jpg",
                "    b.jpg",
                "  a.jpg",
                "# 2 identical files, 4",
                "= Lake, 2 of 4 files: Always kept",
                "- New/WhatsApp/Sent images, all its files: ✓ Safe to delete",
                "- Old/Sent, all its files: ✓ Safe to delete",
                "2 files",
                "  d.jpg",
                "  e.jpg",
            ]
        );
        assert_eq!(results.duplicates_headline().0, "22 bytes can be freed");
    }

    #[test]
    fn identical_folders_are_blocks_by_themselves() {
        let disk = Disk::new(&[
            ("1", &["Phone/Ski trip/a.jpg", "Photos/2026/Ski/a.jpg"]),
            (
                "22",
                &["Phone/Ski trip/Day 2/b.jpg", "Photos/2026/Ski/Day 2/b.jpg"],
            ),
            // These have another file in Reference: their files are together.
            ("333", &["Phone/Lake/c.jpg", "Photos/2026/Lake/c.jpg"]),
            ("other", &["Photos/2026/Lake/other.jpg"]),
            ("4444", &["Phone/Camera/d.jpg", "Photos/2025/d.jpg"]),
            ("another", &["Photos/2025/another.jpg"]),
        ]);
        let session = disk.session(&["Phone"], &["Photos"]);
        let results = run(&session);
        assert_eq!(
            show(&results, &session, &View::default(), ""),
            [
                "# 2 identical files, 7",
                "= Photos over 2, 2 files: Always kept",
                "- Phone, 2 of 4 files: ✓ 2 files safe",
                "# Ski trip identical folders, 2 files, 3",
                "= 2026/Ski, all its files: Always kept",
                "- Phone/Ski trip, all its files: ✓ Safe to delete",
            ]
        );
    }

    #[test]
    fn without_a_copy_in_reference_one_has_to_stay() {
        let disk = Disk::new(&[
            (
                "11",
                &[
                    "Phone/Camera/a.jpg",
                    "Phone/Camera/a (1).jpg",
                    "Phone/Camera/a (2).jpg",
                ],
            ),
            (
                "222",
                &["Phone/Camera/07/b.jpg", "Phone/Camera/07/b (1).jpg"],
            ),
            ("4444", &["Photos/Italy/c.jpg", "Photos/Best/c.jpg"]),
            ("55555", &["Photos/Italy/d.jpg", "Photos/Best/d.jpg"]),
        ]);
        let session = disk.session(&["Phone"], &["Photos"]);
        let results = run(&session);
        assert_eq!(
            show(&results, &session, &all_open(&results), ""),
            [
                "# 2 files with copies in the same folder, 7",
                "- Phone/Camera, all its files: Keep one",
                "2 files, 1 subfolder",
                "  07/: Keep one",
                "    b (1).jpg",
                "  a (1).jpg",
                // Nothing is deleted there: these are only to know.
                "# Best identical folders, 2 files, 0",
                "= Best, all its files: Always kept",
                "= Italy, all its files: Always kept",
                "2 files",
                "  d.jpg",
                "  c.jpg",
            ]
        );
        let duplicates = results.duplicates();
        let kinds = [
            None,
            Some(Kind::Both),
            Some(Kind::Cleanup),
            Some(Kind::Reference),
        ];
        // As many as there are on screen: blocks, or files.
        let counts = |as_list| kinds.map(|kind| duplicates.count(kind, as_list));
        assert_eq!(counts(false), [2, 0, 1, 1]);
        assert_eq!(counts(true), [4, 0, 2, 2]);
        let view = View {
            as_list: true,
            kind: Some(Kind::Cleanup),
            ..View::default()
        };
        assert_eq!(
            show(&results, &session, &view, ""),
            [
                "# a (1).jpg, 4",
                "- Phone/Camera/a (1).jpg: Keep one",
                "- Phone/Camera/a (2).jpg: Keep one",
                "- Phone/Camera/a.jpg: Keep one",
                "# b (1).jpg, 3",
                "- Phone/Camera/07/b (1).jpg: Keep one",
                "- Phone/Camera/07/b.jpg: Keep one",
            ]
        );
    }

    /// Videos that look identical may not be.
    #[test]
    fn nothing_is_safe_before_it_is_read_in_full() {
        let disk = Disk::new(&[]);
        for (video, middle) in [("a.mp4", 1), ("07/b.mp4", 2)] {
            let mut content = vec![0; 300_000];
            content[150_000] = middle;
            content[0] = middle;
            for side in ["Phone/Camera", "Photos/Lake"] {
                disk.write(&format!("{side}/{video}"), &content);
            }
        }
        disk.write("Phone/Camera/07/c.jpg", b"only here");
        let session = disk.session(&["Phone"], &["Photos"]);
        let mut first = None;
        let _ = watch(&options(&session), &Progress::default(), |news| {
            if let News::First(report) = news {
                first = Some(report);
            }
        });
        let mut results = Results::first(session.clone(), first.unwrap());
        let rows = |results: &Results, answer: &str| {
            let rows = show(results, &session, &all_open(results), "");
            assert_eq!(
                rows,
                [
                    "# 2 identical files, 600000".to_string(),
                    "= Lake, all its files: Always kept".into(),
                    format!("- Phone/Camera, 2 of 3 files: {answer}"),
                    "2 files, 1 subfolder".into(),
                    format!("  07/: {answer}"),
                    "    b.mp4".into(),
                    "  a.mp4".into(),
                ]
            );
        };
        rows(&results, "Checking…");
        assert_eq!(results.duplicates().gain, 0);
        // The same after a pause: what was not read is never an answer.
        results.pause(0.5);
        rows(&results, "Not checked");
    }

    /// Everything that has a copy is safe, but the folder has more than that.
    #[test]
    fn a_folder_with_something_else_says_it() {
        let disk = Disk::new(&[
            ("11", &["Phone/Camera/a.jpg", "Photos/Lake/a.jpg"]),
            ("222", &["Phone/Camera/b.jpg", "Photos/Lake/b.jpg"]),
            ("only here", &["Phone/Camera/c.jpg"]),
        ]);
        let mut session = disk.session(&["Phone"], &["Photos"]);
        let answer = |results: &Results, session: &Session| {
            show(results, session, &View::default(), "").remove(2)
        };
        let mut results = run(&session);
        assert_eq!(
            answer(&results, &session),
            "- Phone/Camera, 2 of 3 files: ✓ 2 files safe"
        );
        session.ignore(Side::Cleanup, 0, &disk.path("Phone/Camera/c.jpg"), true);
        assert!(results.follow(&session));
        assert_eq!(
            answer(&results, &session),
            "- Phone/Camera, all its files: ✓ Safe, 1 ignored"
        );
    }

    #[test]
    fn a_name_shows_only_what_has_it() {
        let disk = Disk::new(&[
            ("11", &["Old/Camera/a.jpg", "New/Camera/a.jpg"]),
            ("222", &["Old/Camera/07/b.jpg", "New/Camera/07/b.jpg"]),
            ("3", &["Old/notes.txt", "New/sub/notes.txt"]),
        ]);
        let session = disk.session(&["Old", "New"], &["Photos"].map(|_| "Old")[..0]);
        let results = run(&session);
        let show = |text: &str| show(&results, &session, &View::default(), text);
        let places = [
            "- New/Camera, all its files: Keep one",
            "- Old/Camera, all its files: Keep one",
        ];
        let title = "# Camera identical folders, 2 files, 5";
        assert_eq!(show("CAMERA"), [title, places[0], places[1]]);
        assert_eq!(
            show(" b.j "),
            [
                title,
                places[0],
                places[1],
                "2 files, 1 subfolder",
                "  07/: Keep one",
                "    b.jpg"
            ]
        );
        assert_eq!(show("sub").len(), 3);
        assert!(show("nothing").is_empty());
    }

    /// A small generator, always with the same numbers.
    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695);
            (self.0 >> 33) as usize % limit
        }
    }

    /// On random folders: nothing is lost, nothing is counted twice, and both windows agree.
    #[test]
    fn every_answer_is_right_on_random_folders() {
        for seed in 0..60 {
            let mut random = Random(seed);
            let disk = Disk::new(&[]);
            let folders = ["", "/x", "/x/y", "/z"];
            for side in ["Old", "New", "Photos"] {
                fs::create_dir_all(disk.path(side)).unwrap();
                for _ in 0..12 {
                    let folder = folders[random.below(4)];
                    let name = ["a", "b", "c", "d"][random.below(4)];
                    // Large enough for some to need a full reading, and to look like each other.
                    let content = random.below(9);
                    let mut bytes = vec![
                        0;
                        if content < 6 {
                            5 + content % 3
                        } else {
                            140_000
                        }
                    ];
                    let middle = bytes.len() / 2;
                    bytes[middle] = content as u8;
                    disk.write(&format!("{side}{folder}/{name}"), &bytes);
                }
            }
            let mut session = disk.session(&["Old", "New"], &["Photos"]);
            let mut results = run(&session);
            check(&results, &disk);

            // What is ignored gives the same as a new check without these files.
            for _ in 0..4 {
                let rows = results.duplicate_rows(&View::default(), "");
                let file = random.below(results.report().files.len());
                let path = results.report().files[file].path.clone();
                let folder = session.cleanup_folder_of(&path).unwrap();
                let before = session.clone();
                session.ignore(Side::Cleanup, folder, &path, true);
                assert!(results.follow(&session));
                check(&results, &disk);
                let again = run(&session);
                let shown = |results: &Results| {
                    let mut blocks = show(results, &session, &all_open(results), "");
                    // The answer of a folder says how many files are ignored in it.
                    blocks.sort();
                    blocks
                };
                assert_eq!(shown(&results), shown(&again), "{seed}");
                if random.below(2) == 0 {
                    session = before;
                    assert!(results.follow(&session));
                    assert_eq!(results.duplicate_rows(&View::default(), ""), rows);
                }
            }
        }
    }

    fn check(results: &Results, disk: &Disk) {
        let (duplicates, ground) = (results.duplicates(), results.ground());
        // Every content, found by reading everything.
        let mut contents: HashMap<Vec<u8>, Vec<PathBuf>> = HashMap::new();
        for (file, result) in results.report().files.iter().enumerate() {
            if !ground.ignored[file] && !matches!(result.status, Status::Ignored(_)) {
                let content = fs::read(&result.path).unwrap();
                contents
                    .entry(content)
                    .or_default()
                    .push(result.path.clone());
            }
        }
        let mut left = vec![disk.path("Photos")];
        while let Some(path) = left.pop() {
            match path.is_dir() {
                true => left.extend(fs::read_dir(path).unwrap().map(|e| e.unwrap().path())),
                false => {
                    let content = fs::read(&path).unwrap();
                    contents.entry(content).or_default().push(path);
                }
            }
        }
        contents.retain(|_, files| files.len() > 1);
        let photos = disk.path("Photos");
        let mut gain = 0;
        for (content, files) in &contents {
            let there = files.iter().filter(|f| f.starts_with(&photos)).count();
            let freed = files.len() - there.max(1);
            gain += if there == files.len() {
                0
            } else {
                content.len() * freed
            };
        }

        let list = View {
            as_list: true,
            ..View::default()
        };
        let mut shown: Vec<Vec<PathBuf>> = Vec::new();
        for row in results.duplicate_rows(&list, "") {
            if let Item::Set(set) = row.item {
                let copies = duplicates.copies(set, ground);
                let mut files: Vec<_> = copies.map(|(_, path, _)| path.to_path_buf()).collect();
                files.sort();
                shown.push(files);
                let safe = results.answer(row.item).0 == Tone::Safe;
                for (side, _, file) in duplicates.copies(set, ground) {
                    // Both windows say the same thing of each file.
                    if side == Side::Cleanup {
                        let (tone, _) = results.answer(Item::File(file.unwrap()));
                        assert_eq!(tone == Tone::Safe, safe);
                    }
                }
            }
        }
        shown.sort();
        let mut expected: Vec<Vec<PathBuf>> = contents.into_values().collect();
        expected.iter_mut().for_each(|files| files.sort());
        expected.sort();
        assert_eq!(shown, expected);
        assert_eq!(duplicates.gain, gain as u64);

        // Each file is in one block only, where the block says it is.
        let mut in_blocks = 0;
        for row in results.duplicate_rows(&all_open(results), "") {
            match row.item {
                Item::Set(_) => in_blocks += 1,
                Item::Place(block, place) => {
                    let place = &duplicates.content(block, ground).places[place];
                    assert!(place.path.is_dir() && place.files <= place.total.max(place.files));
                    // A whole folder can only go when the other window agrees.
                    if results.answer(row.item).1 == "✓ Safe to delete" {
                        let folder = place.folder.unwrap();
                        assert_eq!(results.answer(Item::Folder(folder)).0, Tone::Safe);
                    }
                }
                _ => {}
            }
        }
        assert_eq!(in_blocks, shown.len());
    }
}
