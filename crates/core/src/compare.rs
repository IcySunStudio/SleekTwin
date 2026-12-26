use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::hash::Hash as Key;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::cache::Cache;
use crate::identity::{Identity, is_same_place};
use crate::list::{Found, Listing, Problem, Side, list};
use crate::read::{Content, Hash, Part, read_all};
use crate::report::{Copies, FileResult, Report, Status};
use crate::{Error, Options, Progress, Rule, display_path};

/// Looks in Reference for every file of Cleanup.
pub fn check(options: &Options, progress: &Progress) -> Result<Report, Error> {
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
    let search = Search::new(&ours.files, theirs, options.threads, &mut cache, progress)?;

    let mut files: Vec<FileResult> = Vec::with_capacity(ours.files.len() + ours.problems.len());
    files.extend(ours.files.iter().enumerate().map(|(i, file)| FileResult {
        path: file.path.clone(),
        size: file.size,
        modified: file.modified,
        status: search.status(i, file),
    }));
    files.extend(ours.problems.into_iter().map(|problem| FileResult {
        path: problem.path,
        size: 0,
        modified: None,
        status: Status::CantTell(problem.reason),
    }));
    files.extend(ours.ignored.into_iter().map(|ignored| FileResult {
        path: ignored.path,
        size: ignored.size,
        modified: ignored.modified,
        status: match rules[ignored.rule].made_by() {
            Some(_) => Status::Leftover(ignored.rule),
            None => Status::Ignored(ignored.rule),
        },
    }));
    files.sort_by(|a, b| a.path.cmp(&b.path));

    Ok(Report {
        cleanup,
        reference,
        files,
        rules: options.ignore.clone(),
        reference_totals,
        reference_problems: search.problems,
        bytes_read: search.bytes_read,
        bytes_cached: search.bytes_cached,
        cache_problem: cache.problem,
    })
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

struct Search {
    /// What was read of each Cleanup file, up to the point where the answer is known.
    ours: HashMap<usize, Result<Content, String>>,
    /// The Reference files read in full, by content.
    copies: HashMap<(u64, Hash), SameContent>,
    /// Reference files that could not be read, by size.
    unread: HashMap<u64, PathBuf>,
    problems: Vec<Problem>,
    bytes_read: u64,
    bytes_cached: u64,
}

impl Search {
    fn new(
        ours: &[Found],
        theirs: Listing,
        threads: usize,
        cache: &mut Cache,
        progress: &Progress,
    ) -> Result<Search, Error> {
        let mut search = Search {
            ours: HashMap::new(),
            copies: HashMap::new(),
            unread: HashMap::new(),
            problems: theirs.problems,
            bytes_read: 0,
            bytes_cached: 0,
        };
        let theirs = &theirs.files;

        // Only files of the same size can be identical.
        let sizes = |files: &[Found]| {
            let files = files.iter().enumerate().filter(|(_, f)| f.size > 0);
            files.map(|(i, f)| (f.size, i)).collect()
        };
        let (mut left, mut right) = in_both(sizes(ours), sizes(theirs));

        // Then compare the start and the end, and read in full only what still looks identical.
        let mut copies = HashMap::new();
        for part in [Part::Ends, Part::Whole] {
            let files = left.iter().map(|&i| &ours[i]);
            let files: Vec<&Found> = files.chain(right.iter().map(|&i| &theirs[i])).collect();
            let contents = read_all(&files, part, threads, cache, progress)?;
            for content in contents.iter().flatten() {
                let bytes = part.bytes(content.identity.stamp.size);
                match content.cached {
                    true => search.bytes_cached += bytes,
                    false => search.bytes_read += bytes,
                }
            }
            let mut contents = contents.into_iter();

            let mut our_keys = Vec::new();
            for (&i, content) in left.iter().zip(contents.by_ref()) {
                if let Ok(content) = &content
                    && !part.is_whole(ours[i].size)
                {
                    our_keys.push(((ours[i].size, content.hash), i));
                }
                search.ours.insert(i, content);
            }
            let mut their_keys = Vec::new();
            for (&i, content) in right.iter().zip(contents) {
                let file = &theirs[i];
                match content {
                    Ok(content) if part.is_whole(file.size) => {
                        let copies: &mut Vec<_> =
                            copies.entry((file.size, content.hash)).or_default();
                        copies.push((file.path.clone(), content.identity));
                    }
                    Ok(content) => their_keys.push(((file.size, content.hash), i)),
                    Err(reason) => {
                        search.unread.insert(file.size, file.path.clone());
                        let path = file.path.clone();
                        search.problems.push(Problem { path, reason });
                    }
                }
            }
            (left, right) = in_both(our_keys, their_keys);
        }
        let copies = copies.into_iter();
        search.copies = copies.map(|(key, c)| (key, SameContent::new(c))).collect();
        Ok(search)
    }

    fn status(&self, i: usize, file: &Found) -> Status {
        if file.size == 0 {
            return Status::Empty;
        }
        let content = match self.ours.get(&i) {
            Some(Ok(content)) => content,
            Some(Err(reason)) => return Status::CantTell(reason.clone()),
            None => return Status::Missing,
        };
        if let Some(copies) = self.copies.get(&(file.size, content.hash)) {
            return copies.status(&file.path, &content.identity);
        }
        if let Some(path) = self.unread.get(&file.size) {
            let path = display_path(path);
            return Status::CantTell(format!(
                "it could be this one, which cannot be read: {path}"
            ));
        }
        Status::Missing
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
