use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::hash::Hash as Key;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::cache::Cache;
use crate::identity::{Identity, is_same_place};
use crate::list::{Found, Problem, Side, list};
use crate::read::{Content, Hash, Part, Reading};
use crate::report::{Copies, FileResult, Report, Status};
use crate::{Error, Options, Progress, Rule, display_path};

/// What a check says on the way.
#[derive(Debug)]
pub enum News {
    /// The first answers, for every file. Only those that are still [`Status::Unread`] will change.
    First(Report),
    /// The final answer of some files, with their place in the report.
    Files(Vec<(usize, Status)>),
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

impl Report {
    pub fn finish(&mut self, end: End) {
        self.reference_problems = end.reference_problems;
        self.bytes_read = end.bytes_read;
        self.bytes_cached = end.bytes_cached;
        self.cache_problem = end.cache_problem;
    }
}

/// Looks in Reference for every file of Cleanup.
pub fn check(options: &Options, progress: &Progress) -> Result<Report, Error> {
    let mut report = None;
    let end = watch(options, progress, |news| match (news, &mut report) {
        (News::First(first), report) => *report = Some(first),
        (News::Files(files), Some(report)) => {
            for (file, status) in files {
                report.files[file].status = status;
            }
        }
        (News::Files(_), None) => {}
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
        ours: &ours.files,
        theirs: &theirs.files,
        threads: options.threads,
        cache: &mut cache,
        progress,
        end: &mut end,
        unread: HashMap::new(),
    };
    let (statuses, groups) = search.compare()?;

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
                };
                (result, Some(i))
            }),
    );
    files.extend(ours.problems.into_iter().map(|problem| {
        let result = FileResult {
            path: problem.path,
            size: 0,
            modified: None,
            status: Status::CantTell(problem.reason),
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
    tell(News::First(Report {
        cleanup,
        reference,
        files: files.into_iter().map(|(result, _)| result).collect(),
        rules: options.ignore.clone(),
        reference_totals,
        reference_problems: search.end.reference_problems.clone(),
        bytes_read: 0,
        bytes_cached: 0,
        cache_problem: None,
    }));

    search.confirm(groups, |answers| {
        let answers = answers.into_iter();
        let answers = answers.map(|(file, status)| (places[file], status));
        tell(News::Files(answers.collect()));
    })?;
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
    ours: &'a [Found],
    theirs: &'a [Found],
    threads: usize,
    cache: &'a mut Cache,
    progress: &'a Progress,
    end: &'a mut End,
    /// Reference files of which nothing could be read, by size.
    unread: HashMap<u64, PathBuf>,
}

/// Files that look identical, by their place on each side.
#[derive(Default)]
struct Group {
    ours: Vec<usize>,
    theirs: Vec<usize>,
}

impl Search<'_> {
    /// Compares the sizes, then the start and the end. This is enough to know which files are missing, and
    /// everything about the small ones. Only the files of the groups are left to read in full.
    fn compare(&mut self) -> Result<(Vec<Status>, Vec<Group>), Error> {
        // Only files of the same size can be identical.
        let sizes = |files: &[Found]| {
            let files = files.iter().enumerate().filter(|(_, f)| f.size > 0);
            files.map(|(i, f)| (f.size, i)).collect()
        };
        let (left, right) = in_both(sizes(self.ours), sizes(self.theirs));
        let files = left.iter().map(|&i| &self.ours[i]);
        let files = files.chain(right.iter().map(|&i| &self.theirs[i]));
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

        let mut groups: HashMap<(u64, Hash), Group> = HashMap::new();
        let mut copies: HashMap<(u64, Hash), Vec<_>> = HashMap::new();
        let (our_contents, their_contents) = contents.split_at(left.len());
        for (&i, content) in right.iter().zip(their_contents) {
            let file = &self.theirs[i];
            match content {
                Ok(content) if Part::Ends.is_whole(file.size) => {
                    let copies = copies.entry((file.size, content.hash)).or_default();
                    copies.push((file.path.clone(), content.identity));
                }
                Ok(content) => {
                    let group = groups.entry((file.size, content.hash)).or_default();
                    group.theirs.push(i);
                }
                Err(reason) => {
                    self.unread.insert(file.size, file.path.clone());
                    self.end.problem(file, reason.clone());
                }
            }
        }
        let copies = copies.into_iter();
        let copies: HashMap<_, _> = copies.map(|(key, c)| (key, SameContent::new(c))).collect();

        let empty_or_missing = |file: &Found| match file.size {
            0 => Status::Empty,
            _ => Status::Missing,
        };
        let mut statuses: Vec<Status> = self.ours.iter().map(empty_or_missing).collect();
        for (&i, content) in left.iter().zip(our_contents) {
            let file = &self.ours[i];
            statuses[i] = match content {
                Err(reason) => Status::CantTell(reason.clone()),
                Ok(content) => {
                    let key = (file.size, content.hash);
                    if let Some(group) = groups.get_mut(&key) {
                        group.ours.push(i);
                        Status::Unread
                    } else if let Some(copies) = copies.get(&key) {
                        copies.status(&file.path, &content.identity)
                    } else {
                        no_copy(self.unread.get(&file.size))
                    }
                }
            };
        }
        let groups = groups.into_values().filter(|group| !group.ours.is_empty());
        Ok((statuses, groups.collect()))
    }

    /// Reads in full the files that look identical, and tells the answers of each group once all its files
    /// are read.
    fn confirm(
        &mut self,
        mut groups: Vec<Group>,
        mut tell: impl FnMut(Vec<(usize, Status)>),
    ) -> Result<(), Error> {
        // Folder after folder, so that the answers of the folders come one after the other.
        for group in &mut groups {
            group.ours.sort_by_key(|&i| &self.ours[i].path);
        }
        groups.sort_by_key(|group| &self.ours[group.ours[0]].path);

        let mut files = Vec::new();
        let mut group_of = Vec::new();
        let mut ranges = Vec::with_capacity(groups.len());
        for (i, group) in groups.iter().enumerate() {
            let start = files.len();
            files.extend(group.ours.iter().map(|&i| &self.ours[i]));
            files.extend(group.theirs.iter().map(|&i| &self.theirs[i]));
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
        let (threads, progress) = (self.threads, self.progress);
        let (ours, theirs, unread) = (self.ours, self.theirs, &self.unread);
        let end = &mut *self.end;
        reading.run(&order, threads, self.cache, progress, |i, content| {
            end.count(&content, Part::Whole);
            contents[i] = Some(content);
            let group = group_of[i];
            left[group] -= 1;
            if left[group] > 0 {
                return;
            }
            let Group {
                ours: our_files,
                theirs: their_files,
            } = &groups[group];
            let mut contents = contents[ranges[group].clone()]
                .iter_mut()
                .filter_map(Option::take);
            let our_contents: Vec<_> = contents.by_ref().take(our_files.len()).collect();
            let mut copies: HashMap<Hash, Vec<_>> = HashMap::new();
            let mut unread = unread.get(&ours[our_files[0]].size);
            for (&i, content) in their_files.iter().zip(contents) {
                let file = &theirs[i];
                match content {
                    Ok(content) => {
                        let copies = copies.entry(content.hash).or_default();
                        copies.push((file.path.clone(), content.identity));
                    }
                    Err(reason) => {
                        unread = Some(&file.path);
                        end.problem(file, reason);
                    }
                }
            }
            let copies = copies.into_iter();
            let copies: HashMap<_, _> = copies.map(|(key, c)| (key, SameContent::new(c))).collect();
            let answers = our_files.iter().zip(our_contents).map(|(&i, content)| {
                let status = match content {
                    Err(reason) => Status::CantTell(reason),
                    Ok(content) => match copies.get(&content.hash) {
                        Some(copies) => copies.status(&ours[i].path, &content.identity),
                        None => no_copy(unread),
                    },
                };
                (i, status)
            });
            tell(answers.collect());
        })
    }
}

/// For a file whose content was not found. `unread` is a Reference file that could have it.
fn no_copy(unread: Option<&PathBuf>) -> Status {
    match unread {
        Some(path) => {
            let path = display_path(path);
            Status::CantTell(format!(
                "it could be this one, which cannot be read: {path}"
            ))
        }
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
    identities: Vec<Identity>,
    /// To find a file among thousands of copies without looking at each of them.
    by_number: HashMap<Option<u64>, Vec<usize>>,
}

impl SameContent {
    fn new(copies: Vec<(PathBuf, Identity)>) -> SameContent {
        let mut by_number: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, (_, identity)) in copies.iter().enumerate() {
            by_number.entry(identity.number()).or_default().push(i);
        }
        let (paths, identities): (Vec<PathBuf>, _) = copies.into_iter().unzip();
        SameContent {
            paths: paths.into(),
            identities,
            by_number,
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

    fn status(&self, path: &Path, identity: &Identity) -> Status {
        let itself = self.itself(path, identity);
        let names_in_common = |i: &usize| {
            let pairs = self.paths[*i].iter().rev().zip(path.iter().rev());
            pairs.take_while(|(a, b)| a == b).count()
        };
        // Any copy will do. Show one with the same name and folders if there is one, without comparing the
        // names of thousands of identical files.
        let copies = (0..self.paths.len()).filter(|i| !itself.contains(i));
        let closest = copies.take(100).min_by_key(|i| Reverse(names_in_common(i)));
        match closest {
            Some(closest) => Status::Safe(Copies {
                all: self.paths.clone(),
                closest,
                itself,
            }),
            None => Status::SameFile(self.paths[0].clone()),
        }
    }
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

    use super::*;
    use crate::identity::identify;

    #[test]
    fn a_file_is_not_one_of_its_own_copies() {
        let folder = tempfile::tempdir().unwrap();
        let file = |name: &str| {
            let path = folder.path().join(name);
            fs::write(&path, "same").unwrap();
            let identity = identify(&File::open(&path).unwrap()).unwrap();
            (path, identity)
        };
        let (own, copy, other) = (file("a.jpg"), file("b.jpg"), file("c.jpg"));
        let status = |copies: &[&(PathBuf, Identity)]| {
            let copies = copies.iter().map(|copy| (*copy).clone()).collect();
            SameContent::new(copies).status(&own.0, &own.1)
        };

        assert_eq!(status(&[&own]), Status::SameFile(own.0.clone()));
        let Status::Safe(copies) = status(&[&copy, &own, &other]) else {
            panic!("there are two copies");
        };
        assert_eq!(copies.closest(), copy.0);
        assert_eq!(copies.others().collect::<Vec<_>>(), [other.0.as_path()]);
        assert_eq!(copies.count_others(), 1);
    }
}
