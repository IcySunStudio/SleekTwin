use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::Hash as Key;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::SystemTime;

use crate::cache::Cache;
use crate::identity::{Identity, is_same_place};
use crate::list::{Found, Problem, Side, list};
use crate::read::{Content, Hash, Part, Reading};
use crate::report::{Copies, Doubt, FileResult, Report, Status, Suspect, Twin, Twins};
use crate::{Error, Options, Progress, Rule, display_path};

/// What a check says on the way.
#[derive(Debug)]
pub enum News {
    /// The first answers, for every file. Only those that are still [`Status::Unread`] will change.
    First(Box<Report>),
    /// The final answer of some files, with their place in the report.
    Files(Vec<(usize, Status)>),
    /// These take the place of the twins of the report, from this one on. There can be more of them.
    Twins(usize, Vec<Vec<Twins>>),
}

/// What is only known at the end of a check.
#[derive(Debug, Default)]
pub struct End {
    /// Like the three others, this replaces the one of the report.
    pub reference_problems: Vec<Problem>,
    pub bytes_read: u64,
    pub bytes_cached: u64,
    pub cache_problem: Option<String>,
}

/// Looks in Reference for every file of Cleanup.
pub fn check(options: &Options, progress: &Progress) -> Result<Report, Error> {
    let mut report = None;
    let end = watch(options, progress, |news| match (news, &mut report) {
        (News::First(first), report) => *report = Some(*first),
        (news, Some(report)) => report.learn(news),
        (_, None) => {}
    })?;
    let mut report = report.expect("the first answers always come");
    report.finish(end);
    Ok(report)
}

/// The same as [`check`], but gives each answer to `tell` as soon as it is known. After a cancelled check,
/// the answers already given are still right.
pub fn watch(
    options: &Options,
    progress: &Progress,
    mut tell: impl FnMut(News),
) -> Result<End, Error> {
    let rules: Vec<Rule> = options.ignore.iter().map(Rule::resolved).collect();
    let cleanup = resolve(&options.cleanup, &rules)?;
    let reference = resolve(&options.reference, &rules)?;
    // The other way round is fine: a backup kept inside the sorted folders is left out of Reference.
    for folder in &reference {
        if let Some(outer) = cleanup.iter().find(|c| folder.starts_with(c)) {
            if is_ignored(folder, outer, &rules) {
                continue; // Its files are listed as ignored in Cleanup, so they stay.
            }
            let why = if folder == outer {
                "this folder is in both Cleanup and Reference".to_string()
            } else {
                let outer = display_path(outer);
                format!("this is inside {outer} and would be deleted with it, unless it is ignored")
            };
            return Err(Error::Folder(folder.clone(), why));
        }
    }

    let ours = list(&cleanup, Side::Cleanup, &rules, progress)?;
    let side = Side::Reference { cleanup: &cleanup };
    let theirs = list(&reference, side, &rules, progress)?;
    let reference_totals = reference.iter().map(|folder| {
        let inside = theirs.files.iter().filter(|f| f.path.starts_with(folder));
        inside.fold((0, 0), |(files, bytes), f| (files + 1, bytes + f.size))
    });
    let reference_totals = reference_totals.collect();
    let mut reference_folders = BTreeMap::new();
    for file in &theirs.files {
        if let Some(folder) = file.path.parent() {
            match reference_folders.get_mut(folder) {
                Some(files) => *files += 1,
                None => _ = reference_folders.insert(folder.to_path_buf(), 1),
            }
        }
    }
    let mut cache = Cache::open(options.cache.as_deref());
    let there = ours.files.iter().chain(&theirs.files);
    cache.forget_all_but(
        there.map(|file| file.path.as_path()),
        &[&cleanup[..], &reference].concat(),
    );
    let mut end = End {
        reference_problems: theirs.problems,
        ..End::default()
    };
    let mut search = Search {
        files: Files {
            ours: &ours.files,
            theirs: &theirs.files,
            duplicates: options.duplicates,
            skip_hidden: options.skip_hidden,
        },
        threads: options.threads,
        cache: &mut cache,
        progress,
        end: &mut end,
        unread: HashMap::new(),
    };
    let mut twins = Vec::new();
    let (statuses, groups, rest) = search.compare(&mut twins)?;

    // Each file with its place in the list of Cleanup, if it has one.
    let mut files: Vec<(FileResult, Option<usize>)> = Vec::new();
    files.extend(
        ours.files
            .iter()
            .zip(statuses)
            .enumerate()
            .map(|(i, (file, status))| {
                let result = FileResult {
                    path: file.path.clone(),
                    size: file.size,
                    modified: file.modified,
                    status,
                    in_hidden: file.in_hidden,
                };
                (result, Some(i))
            }),
    );
    files.extend(ours.problems.into_iter().map(|problem| {
        let result = FileResult {
            path: problem.path,
            size: 0,
            modified: None,
            status: Status::CantTell(Doubt::NotRead(problem.reason)),
            in_hidden: false,
        };
        (result, None)
    }));
    files.extend(ours.ignored.into_iter().map(|ignored| {
        let result = FileResult {
            path: ignored.path,
            size: ignored.size,
            modified: ignored.modified,
            status: match rules[ignored.rule].made_by() {
                Some(_) => Status::Leftover(ignored.rule),
                None => Status::Ignored(ignored.rule),
            },
            in_hidden: false,
        };
        (result, None)
    }));
    let system_folders = ours.system.len() + theirs.system.len();
    files.extend(ours.system.into_iter().map(|(path, rule)| {
        let result = FileResult {
            path,
            size: 0,
            modified: None,
            status: Status::System(rule),
            in_hidden: false,
        };
        (result, None)
    }));
    files.sort_by(|(a, _), (b, _)| a.path.cmp(&b.path));
    let mut places = vec![0; ours.files.len()];
    for (place, (_, file)) in files.iter().enumerate() {
        if let Some(file) = file {
            places[*file] = place;
        }
    }
    let placed = |mut sets: Vec<Twins>| {
        let files = sets.iter_mut().flat_map(|set| &mut set.cleanup);
        files.for_each(|file| *file = places[*file]);
        sets
    };
    let known = twins.len();
    tell(News::First(Box::new(Report {
        cleanup,
        reference,
        files: files.into_iter().map(|(result, _)| result).collect(),
        rules: options.ignore.clone(),
        reference_totals,
        reference_folders,
        system_folders,
        hidden_files: ours
            .files
            .iter()
            .chain(&theirs.files)
            .filter(|f| f.in_hidden)
            .count(),
        skips_hidden: options.duplicates && options.skip_hidden,
        twins: twins.into_iter().map(placed).collect(),
        reference_problems: search.end.reference_problems.clone(),
        bytes_read: 0,
        bytes_cached: 0,
        cache_problem: None,
    })));

    search.confirm(groups, |group, answers, sets| {
        let answers = answers.into_iter();
        let answers = answers.map(|(file, status)| (places[file], status));
        tell(News::Files(answers.collect()));
        if options.duplicates {
            tell(News::Twins(group, vec![placed(sets)]));
        }
    })?;
    if options.duplicates {
        progress.is_answered.store(true, Relaxed);
        let mut twins = Vec::new();
        let groups = search.compare_each_side(rest, known, &mut twins)?;
        let sets = twins.into_iter().map(placed).collect();
        tell(News::Twins(known, sets));
        search.confirm(groups, |group, _, sets| {
            tell(News::Twins(group, vec![placed(sets)]));
        })?;
    }
    end.cache_problem = cache.problem;
    Ok(end)
}

/// The real paths, without the folders that are inside another one of the list.
fn resolve(folders: &[PathBuf], rules: &[Rule]) -> Result<Vec<PathBuf>, Error> {
    let mut paths = Vec::new();
    for folder in folders {
        let path = folder
            .canonicalize()
            .map_err(|e| Error::Folder(folder.clone(), e.to_string()))?;
        if !path.is_dir() {
            return Err(Error::Folder(path, "this is not a folder".into()));
        }
        paths.push(path);
    }
    paths.sort();
    paths.dedup();
    let all = paths.clone();
    for path in &all {
        let mut outer = all.iter().filter(|o| path != *o && path.starts_with(o));
        if let Some(outer) = outer.find(|outer| is_ignored(path, outer, rules)) {
            // Both were asked for: to check it, and to ignore it.
            let why = format!("this folder is ignored in {}", display_path(outer));
            return Err(Error::Folder(path.clone(), why));
        }
    }
    paths.retain(|p| !all.iter().any(|other| p != other && p.starts_with(other)));
    Ok(paths)
}

/// Whether a rule leaves out this folder, or one that contains it, when `outer` is listed.
fn is_ignored(folder: &Path, outer: &Path, rules: &[Rule]) -> bool {
    let mut between = folder.ancestors().take_while(|path| *path != outer);
    between.any(|path| rules.iter().any(|rule| rule.matches(path, false)))
}

struct Search<'a> {
    files: Files<'a>,
    threads: usize,
    cache: &'a mut Cache,
    progress: &'a Progress,
    end: &'a mut End,
    /// Reference files of which nothing could be read, by size.
    unread: HashMap<u64, Arc<Suspect>>,
}

/// Everything that was listed.
#[derive(Clone, Copy)]
struct Files<'a> {
    ours: &'a [Found],
    theirs: &'a [Found],
    /// Whether to look for twins.
    duplicates: bool,
    /// Whether to leave out those that are all in hidden folders.
    skip_hidden: bool,
}

/// Files that have the same size and the same content, or part of it, by their place on each side.
#[derive(Default)]
struct Look {
    ours: Vec<(usize, Identity)>,
    theirs: Vec<(usize, Identity)>,
}

/// By size and content.
type Looks = Vec<((u64, Hash), Look)>;

/// Files to read in full, because they look identical.
struct Group {
    /// The place of their twins in the report.
    twins: usize,
    ours: Vec<usize>,
    theirs: Vec<usize>,
}

type Groups = Vec<Group>;

/// The files that could not be read, and why.
type Failed = Vec<(usize, String)>;

impl Files<'_> {
    /// What has to be read in full. The twins that are already known are added to the ones of the report,
    /// where the first one added here has the place `from`.
    fn groups(&self, looks: Looks, from: usize, twins: &mut Vec<Vec<Twins>>) -> Groups {
        let mut groups = Vec::new();
        for ((size, _), look) in looks {
            let is_sure = Part::Ends.is_whole(size);
            let is_on_both_sides = !look.ours.is_empty() && !look.theirs.is_empty();
            let sets: Vec<Twins> = self.twins(size, &look, is_sure).into_iter().collect();
            if !is_sure && (is_on_both_sides || !sets.is_empty()) {
                let places = |files: Vec<(usize, Identity)>| files.into_iter().map(|(i, _)| i);
                groups.push(Group {
                    twins: from + twins.len(),
                    ours: places(look.ours).collect(),
                    theirs: places(look.theirs).collect(),
                });
                if self.duplicates {
                    twins.push(sets);
                }
            } else if !sets.is_empty() {
                twins.push(sets);
            }
        }
        groups
    }

    /// These files, if there are still several without those that lead to another one of them.
    fn twins(&self, size: u64, look: &Look, is_sure: bool) -> Option<Twins> {
        if !self.duplicates || look.ours.len() + look.theirs.len() < 2 {
            return None;
        }
        let mut ours = look.ours.iter().map(|(i, _)| &self.ours[*i]);
        let mut theirs = look.theirs.iter().map(|(i, _)| &self.theirs[*i]);
        if !ours.any(|file| self.is_listed(file)) && !theirs.any(|file| self.is_listed(file)) {
            return None;
        }
        let theirs = look.theirs.iter().map(|(i, id)| (&self.theirs[*i], id));
        let ours = look.ours.iter().map(|(i, id)| (&self.ours[*i], id));
        // Cleanup first: a file that is there can be deleted, even if Reference shows it too.
        let all: Vec<(&Found, &Identity)> = ours.chain(theirs).collect();
        let copies = all.iter().map(|(file, id)| (*file, **id));
        let copies = SameContent::new(copies.collect());
        let is_first = |place: usize| {
            let (file, identity) = all[place];
            copies.itself(&file.path, identity).iter().min() == Some(&place)
        };
        let theirs = look.theirs.iter().enumerate();
        let theirs = theirs.filter(|(place, _)| is_first(look.ours.len() + place));
        let reference: Vec<Twin> = theirs
            .map(|(_, (i, _))| Twin {
                path: self.theirs[*i].path.clone(),
                modified: self.theirs[*i].modified,
                in_hidden: self.theirs[*i].in_hidden,
            })
            .collect();
        let ours = look.ours.iter().enumerate();
        let ours = ours.filter(|(place, _)| is_first(*place));
        let cleanup: Vec<usize> = ours.map(|(_, (i, _))| *i).collect();
        (cleanup.len() + reference.len() > 1).then_some(Twins {
            size,
            cleanup,
            reference,
            is_sure,
        })
    }

    /// Whether its twins are worth looking for. One such file is enough: the others are then listed too, so
    /// that both questions have the same answer.
    fn is_listed(&self, file: &Found) -> bool {
        !self.skip_hidden || !file.in_hidden
    }

    fn size(&self, group: &Group) -> u64 {
        match group.ours.first() {
            Some(&i) => self.ours[i].size,
            None => self.theirs[group.theirs[0]].size,
        }
    }

    /// What Reference has of this content.
    fn copies(&self, look: &Look) -> SameContent {
        let copies = look.theirs.iter();
        let mut copies = SameContent::new(copies.map(|(i, id)| (&self.theirs[*i], *id)).collect());
        let ours = look.ours.iter();
        let in_cleanup = ours.flat_map(|(i, id)| copies.itself(&self.ours[*i].path, id));
        let in_cleanup: BTreeSet<usize> = in_cleanup.collect();
        copies.in_cleanup = in_cleanup.into_iter().collect();
        copies
    }
}

impl Search<'_> {
    /// Compares the sizes, then the start and the end. This is enough to know which files are missing, and
    /// everything about the small ones. Only the files of the groups are left to read in full. The last
    /// groups can wait: their files are all on the same side.
    fn compare(
        &mut self,
        twins: &mut Vec<Vec<Twins>>,
    ) -> Result<(Vec<Status>, Groups, Groups), Error> {
        // Only files of the same size can be identical.
        let (left, right) = in_both(sizes(self.files.ours), sizes(self.files.theirs));
        let (looks, ours_failed, theirs_failed) = self.look(&left, &right)?;
        for (i, reason) in theirs_failed {
            let file = &self.files.theirs[i];
            let mut suspect = self.unread.remove(&file.size);
            Suspect::add(&mut suspect, &file.path, &reason);
            self.unread
                .extend(suspect.map(|suspect| (file.size, suspect)));
            self.end.problem(file, reason);
        }
        let empty_or_missing = |file: &Found| match file.size {
            0 => Status::Empty,
            _ => Status::Missing,
        };
        let mut statuses: Vec<Status> = self.files.ours.iter().map(empty_or_missing).collect();
        for (i, reason) in ours_failed {
            statuses[i] = Status::CantTell(Doubt::NotRead(reason));
        }
        for ((size, _), look) in &looks {
            let copies = match look.theirs.is_empty() || !Part::Ends.is_whole(*size) {
                true => None,
                false => Some(self.files.copies(look)),
            };
            for (i, identity) in &look.ours {
                statuses[*i] = match &copies {
                    Some(copies) => {
                        let path = &self.files.ours[*i].path;
                        copies.status(path, identity, self.unread.get(size))
                    }
                    None if look.theirs.is_empty() => no_copy(self.unread.get(size)),
                    None => Status::Unread,
                };
            }
        }
        let groups = self.files.groups(looks, 0, twins);
        let (groups, rest) = groups
            .into_iter()
            .partition(|group| !group.ours.is_empty() && !group.theirs.is_empty());
        Ok((statuses, groups, rest))
    }

    /// The files that have copies on their own side only. `rest` is what is already known of them, and
    /// `from` is the place in the report of what is found here.
    fn compare_each_side(
        &mut self,
        mut rest: Groups,
        from: usize,
        twins: &mut Vec<Vec<Twins>>,
    ) -> Result<Groups, Error> {
        let (ours, theirs) = (sizes(self.files.ours), sizes(self.files.theirs));
        let several = |files: &[(u64, usize)], found: &[Found], other: &[(u64, usize)]| {
            let other: HashSet<u64> = other.iter().map(|&(size, _)| size).collect();
            // How many there are, and whether one of them can be shown.
            let mut sizes: HashMap<u64, (usize, bool)> = HashMap::new();
            for &(size, i) in files {
                let (count, is_listed) = sizes.entry(size).or_default();
                *count += 1;
                *is_listed |= self.files.is_listed(&found[i]);
            }
            let files = files.iter().filter(|(size, _)| {
                let (count, is_listed) = sizes[size];
                count > 1 && is_listed && !other.contains(size)
            });
            files.map(|&(_, i)| i).collect::<Vec<usize>>()
        };
        let left = several(&ours, self.files.ours, &theirs);
        let right = several(&theirs, self.files.theirs, &ours);
        // Those that cannot be read are left out: this says nothing about the files of Cleanup.
        let (looks, _, _) = self.look(&left, &right)?;
        rest.extend(self.files.groups(looks, from, twins));
        Ok(rest)
    }

    /// Reads the start and the end of these files.
    fn look(&mut self, left: &[usize], right: &[usize]) -> Result<(Looks, Failed, Failed), Error> {
        let files = left.iter().map(|&i| &self.files.ours[i]);
        let files = files.chain(right.iter().map(|&i| &self.files.theirs[i]));
        let reading = Reading::new(Part::Ends, files.collect(), self.cache, self.progress)?;

        // First those that were read before: it is quick. One at a time is for hard disks: follow the
        // folders, so that the disk head moves less.
        let mut order: Vec<usize> = (0..reading.files.len()).collect();
        match self.threads {
            0 | 1 => order.sort_by_key(|&i| (!reading.is_known(i), &reading.files[i].path)),
            _ => order.sort_by_key(|&i| !reading.is_known(i)),
        }
        let mut contents: Vec<_> = order.iter().map(|_| Err(String::new())).collect();
        let (threads, progress) = (self.threads, self.progress);
        let end = &mut *self.end;
        reading.run(&order, threads, self.cache, progress, |i, content| {
            end.count(&content, Part::Ends);
            contents[i] = content;
        })?;

        let mut looks: HashMap<(u64, Hash), Look> = HashMap::new();
        let [mut ours_failed, mut theirs_failed] = [Vec::new(), Vec::new()];
        for (file, content) in contents.into_iter().enumerate() {
            let size = reading.files[file].size;
            let (i, is_ours) = match file.checked_sub(left.len()) {
                None => (left[file], true),
                Some(file) => (right[file], false),
            };
            match content {
                Ok(content) => {
                    let look = looks.entry((size, content.hash)).or_default();
                    let side = if is_ours {
                        &mut look.ours
                    } else {
                        &mut look.theirs
                    };
                    side.push((i, content.identity));
                }
                Err(reason) if is_ours => ours_failed.push((i, reason)),
                Err(reason) => theirs_failed.push((i, reason)),
            }
        }
        let mut looks: Looks = looks.into_iter().collect();
        for (_, look) in &mut looks {
            look.ours.sort_by_key(|&(i, _)| &self.files.ours[i].path);
            look.theirs
                .sort_by_key(|&(i, _)| &self.files.theirs[i].path);
        }
        // Folder after folder, so that the answers of the folders come one after the other.
        looks.sort_by_key(|(_, look)| match look.ours.first() {
            Some(&(i, _)) => (0, &self.files.ours[i].path),
            None => (1, &self.files.theirs[look.theirs[0].0].path),
        });
        Ok((looks, ours_failed, theirs_failed))
    }

    /// Reads in full the files that look identical, and tells the answers and the twins of each group once
    /// all its files are read. Without files of Reference, there are only twins.
    fn confirm(
        &mut self,
        groups: Groups,
        mut tell: impl FnMut(usize, Vec<(usize, Status)>, Vec<Twins>),
    ) -> Result<(), Error> {
        let mut files = Vec::new();
        let mut group_of = Vec::new();
        let mut ranges = Vec::with_capacity(groups.len());
        for (i, group) in groups.iter().enumerate() {
            let start = files.len();
            files.extend(group.ours.iter().map(|&i| &self.files.ours[i]));
            files.extend(group.theirs.iter().map(|&i| &self.files.theirs[i]));
            group_of.resize(files.len(), i);
            ranges.push(start..files.len());
        }
        let reading = Reading::new(Part::Whole, files, self.cache, self.progress)?;
        // The groups that were read before come first: they are quick, and the time left is then the one
        // of real reading.
        let mut is_known = vec![true; groups.len()];
        for (file, &group) in group_of.iter().enumerate() {
            is_known[group] &= reading.is_known(file);
        }
        let mut order: Vec<usize> = (0..group_of.len()).collect();
        order.sort_by_key(|&file| !is_known[group_of[file]]);

        let mut left: Vec<usize> = ranges.iter().map(ExactSizeIterator::len).collect();
        let mut contents: Vec<_> = order.iter().map(|_| None).collect();
        let (threads, progress, files) = (self.threads, self.progress, self.files);
        let unread = &self.unread;
        let end = &mut *self.end;
        reading.run(&order, threads, self.cache, progress, |i, content| {
            end.count(&content, Part::Whole);
            contents[i] = Some(content);
            let group = group_of[i];
            left[group] -= 1;
            if left[group] > 0 {
                return;
            }
            let contents = &mut contents[ranges[group].clone()];
            let mut contents = contents.iter_mut().filter_map(Option::take);
            let Group {
                twins,
                ours,
                theirs,
            } = &groups[group];
            let both = !ours.is_empty() && !theirs.is_empty();
            let size = files.size(&groups[group]);
            let mut looks: HashMap<Hash, Look> = HashMap::new();
            let mut answers = Vec::new();
            for (&i, content) in ours.iter().zip(contents.by_ref()) {
                match content {
                    Ok(content) => {
                        let look = looks.entry(content.hash).or_default();
                        look.ours.push((i, content.identity));
                    }
                    Err(reason) => {
                        answers.push((i, Status::CantTell(Doubt::NotRead(reason))));
                    }
                }
            }
            let mut unread = unread.get(&size).cloned();
            for (&i, content) in theirs.iter().zip(contents) {
                match content {
                    Ok(content) => {
                        let look = looks.entry(content.hash).or_default();
                        look.theirs.push((i, content.identity));
                    }
                    Err(reason) if both => {
                        Suspect::add(&mut unread, &files.theirs[i].path, &reason);
                        end.problem(&files.theirs[i], reason);
                    }
                    // This says nothing about the files of Cleanup.
                    Err(_) => {}
                }
            }
            // By path: the same check always gives the same order, whatever the order on the disk.
            let first = |look: &Look| {
                let ours = look.ours.first().map(|&(i, _)| &files.ours[i].path);
                ours.or_else(|| look.theirs.first().map(|&(i, _)| &files.theirs[i].path))
            };
            let mut looks: Vec<Look> = looks.into_values().collect();
            looks.sort_by(|a, b| first(a).cmp(&first(b)));
            for look in looks.iter().filter(|_| both) {
                let copies = files.copies(look);
                answers.extend(look.ours.iter().map(|(i, identity)| {
                    let status = match look.theirs.is_empty() {
                        true => no_copy(unread.as_ref()),
                        false => {
                            let path = &files.ours[*i].path;
                            copies.status(path, identity, unread.as_ref())
                        }
                    };
                    (*i, status)
                }));
            }
            answers.sort_by_key(|&(i, _)| &files.ours[i].path);
            let looks = looks.iter();
            let sets = looks.filter_map(|look| files.twins(size, look, true));
            tell(*twins, answers, sets.collect());
        })
    }
}

/// For a file whose content was not found. `unread` is a Reference file that could have it.
fn no_copy(unread: Option<&Arc<Suspect>>) -> Status {
    match unread {
        Some(suspect) => Status::CantTell(Doubt::CouldBe(suspect.clone())),
        None => Status::Missing,
    }
}

impl End {
    fn count(&mut self, content: &Result<Content, String>, part: Part) {
        if let Ok(content) = content {
            let bytes = part.bytes(content.identity.stamp.size);
            match content.cached {
                true => self.bytes_cached += bytes,
                false => self.bytes_read += bytes,
            }
        }
    }

    fn problem(&mut self, file: &Found, reason: String) {
        let path = file.path.clone();
        self.reference_problems.push(Problem { path, reason });
    }
}

/// The Reference files that are all identical.
struct SameContent {
    paths: Arc<[PathBuf]>,
    modified: Arc<[Option<SystemTime>]>,
    identities: Vec<Identity>,
    /// To find a file among thousands of copies without looking at each of them.
    by_number: HashMap<Option<u64>, Vec<usize>>,
    /// Those that lead to a file of Cleanup, through another path. They are not copies, not even for another
    /// file of Cleanup: both would be deleted together.
    in_cleanup: Arc<[usize]>,
}

impl SameContent {
    fn new(copies: Vec<(&Found, Identity)>) -> SameContent {
        let mut by_number: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, (_, identity)) in copies.iter().enumerate() {
            by_number.entry(identity.number()).or_default().push(i);
        }
        let files = copies.iter().map(|(file, _)| file);
        SameContent {
            paths: files.clone().map(|file| file.path.clone()).collect(),
            modified: files.map(|file| file.modified).collect(),
            identities: copies.iter().map(|(_, identity)| *identity).collect(),
            by_number,
            in_cleanup: Arc::default(),
        }
    }

    /// Those that lead to this very file, through another path.
    fn itself(&self, path: &Path, identity: &Identity) -> Vec<usize> {
        let number = identity.number();
        let maybe: Vec<usize> = match number {
            // Without a number, any of them could be this one.
            None => (0..self.paths.len()).collect(),
            Some(_) => {
                let known = [number, None]
                    .into_iter()
                    .filter_map(|n| self.by_number.get(&n));
                known.flatten().copied().collect()
            }
        };
        let is_same = |i: &usize| {
            let theirs = (self.paths[*i].as_path(), &self.identities[*i]);
            is_same_place((path, identity), theirs)
        };
        maybe.into_iter().filter(is_same).collect()
    }

    /// The answer for a file of Cleanup. `unread` is a Reference file that could have the same content.
    fn status(&self, path: &Path, identity: &Identity, unread: Option<&Arc<Suspect>>) -> Status {
        let names_in_common = |i: &usize| {
            let pairs = self.paths[*i].iter().rev().zip(path.iter().rev());
            pairs.take_while(|(a, b)| a == b).count()
        };
        // Any copy will do. Show one with the same name and folders if there is one, without comparing the
        // names of thousands of identical files.
        let copies = (0..self.paths.len()).filter(|i| self.in_cleanup.binary_search(i).is_err());
        let closest = copies.take(100).min_by_key(|i| Reverse(names_in_common(i)));
        match closest {
            Some(closest) => Status::Safe(Copies {
                all: self.paths.clone(),
                modified: self.modified.clone(),
                closest,
                in_cleanup: self.in_cleanup.clone(),
            }),
            None => match self.itself(path, identity).first() {
                Some(&itself) => Status::SameFile(self.paths[itself].clone()),
                None => no_copy(unread),
            },
        }
    }
}

/// The size and the place of the files, without the empty ones.
fn sizes(files: &[Found]) -> Vec<(u64, usize)> {
    let files = files.iter().enumerate().filter(|(_, f)| f.size > 0);
    files.map(|(i, f)| (f.size, i)).collect()
}

/// Keeps the files whose key exists on both sides.
fn in_both<K: Key + Eq + Copy>(
    left: Vec<(K, usize)>,
    right: Vec<(K, usize)>,
) -> (Vec<usize>, Vec<usize>) {
    let keep = |files: &[(K, usize)], other: &[(K, usize)]| {
        let keys: HashSet<K> = other.iter().map(|&(key, _)| key).collect();
        let files = files.iter().filter(|(key, _)| keys.contains(key));
        files.map(|&(_, i)| i).collect()
    };
    (keep(&left, &right), keep(&right, &left))
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};

    use tempfile::TempDir;

    use super::*;
    use crate::identity::identify;

    /// A file with this path, and the identity of a real one. It is the same place as this real file when the
    /// path is another one, because the folder around it does not exist.
    fn found(disk: &TempDir, path: &str, real: &str) -> (Found, Identity) {
        let real = disk.path().join(real);
        fs::write(&real, "same").unwrap();
        let file = Found {
            path: disk.path().join(path),
            size: 4,
            modified: None,
            online_only: false,
            in_hidden: false,
        };
        (file, identify(&File::open(&real).unwrap()).unwrap())
    }

    /// The answers for files of Cleanup that all have the same content, and their duplicates.
    fn answers(
        ours: Vec<(Found, Identity)>,
        theirs: Vec<(Found, Identity)>,
    ) -> (Vec<Status>, Option<Twins>) {
        let split = |files: Vec<(Found, Identity)>| {
            let (files, ids): (Vec<Found>, Vec<Identity>) = files.into_iter().unzip();
            (files, ids.into_iter().enumerate().collect())
        };
        let ((ours, our_ids), (theirs, their_ids)) = (split(ours), split(theirs));
        let look = Look {
            ours: our_ids,
            theirs: their_ids,
        };
        let files = Files {
            ours: &ours,
            theirs: &theirs,
            duplicates: true,
            skip_hidden: false,
        };
        let copies = files.copies(&look);
        let statuses = look.ours.iter();
        let statuses = statuses.map(|(i, id)| copies.status(&ours[*i].path, id, None));
        (statuses.collect(), files.twins(4, &look, true))
    }

    #[test]
    fn a_file_is_not_one_of_its_own_copies() {
        let disk = tempfile::tempdir().unwrap();
        let file = |name| found(&disk, name, name);
        let own = disk.path().join("a.jpg");
        let (statuses, _) = answers(vec![file("a.jpg")], vec![file("a.jpg")]);
        assert_eq!(statuses, [Status::SameFile(own)]);

        let theirs = vec![file("b.jpg"), file("a.jpg"), file("c.jpg")];
        let (statuses, _) = answers(vec![file("a.jpg")], theirs);
        let [Status::Safe(copies)] = &statuses[..] else {
            panic!("there are two copies");
        };
        assert_eq!(copies.closest(), disk.path().join("b.jpg"));
        let others: Vec<_> = copies.others().collect();
        assert_eq!(others, [disk.path().join("c.jpg")]);
        assert_eq!(copies.count_others(), 1);
    }

    /// Reference shows the folder of Cleanup through another path, for example a network drive. Each file
    /// must not be the copy of the other one: both would be deleted.
    #[test]
    fn two_files_seen_twice_are_not_copies_of_each_other() {
        let disk = tempfile::tempdir().unwrap();
        let ours = || {
            vec![
                found(&disk, "a.jpg", "a.jpg"),
                found(&disk, "b.jpg", "b.jpg"),
            ]
        };
        let shown = |name: &str| found(&disk, &format!("network/{name}"), name);
        let network = |name: &str| disk.path().join("network").join(name);

        let (statuses, twins) = answers(ours(), vec![shown("a.jpg"), shown("b.jpg")]);
        let same = [network("a.jpg"), network("b.jpg")].map(Status::SameFile);
        assert_eq!(statuses, same);
        // They are still two files, and one of them can go.
        let twins = twins.unwrap();
        assert_eq!((twins.cleanup, twins.reference.len()), (vec![0, 1], 0));

        // Only one of them is seen twice.
        let (statuses, _) = answers(ours(), vec![shown("a.jpg")]);
        let same = Status::SameFile(network("a.jpg"));
        assert_eq!(statuses, [same, Status::Missing]);

        // With a real copy, both are safe.
        let theirs = vec![
            shown("a.jpg"),
            shown("b.jpg"),
            found(&disk, "c.jpg", "c.jpg"),
        ];
        let (statuses, twins) = answers(ours(), theirs);
        for status in &statuses {
            let Status::Safe(copies) = status else {
                panic!("there is a copy: {status:?}");
            };
            assert_eq!(copies.closest(), disk.path().join("c.jpg"));
            assert_eq!(copies.count_others(), 0);
        }
        let twins = twins.unwrap();
        assert_eq!((twins.cleanup, twins.reference.len()), (vec![0, 1], 1));
    }
}
