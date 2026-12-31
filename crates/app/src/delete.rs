//! Moving files to the Recycle Bin, or to what takes its place: what goes, how far it is, what is left, and how to
//! put a file back.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::*;
use sleektwin_core::text::files;
use sleektwin_core::{
    BIN, DeleteProgress, Deleted, Deletion, Destination, InBin, NotMoved, Removed, Rule, Status,
    ToDelete, delete,
};

use crate::crash::{self, Report};
use crate::results::{Item, Results, Tick, place};
use crate::session::{Session, Side, name};
use crate::synced::Online;
use crate::trash::{Goal, Trash};
use crate::window::{MainWindow, Mode, Offer, Undo};

/// One good copy is enough. The others are only there in case it has changed.
const COPIES: usize = 10;
/// How many lines say where the files are.
const PLACES: usize = 4;
/// How many of the files that have no copy are named.
const NAMES: usize = 4;
/// A single file goes without any window, unless it takes longer.
const SOON: Duration = Duration::from_millis(500);

/// What the user wants to delete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Ticked,
    /// What is safe in a row.
    Safe(Item),
    /// All of a row, although something in it has no copy.
    Anyway(Item),
}

/// The window for the deletion, when it is open.
pub struct Deleting {
    pub what: What,
    pub mode: Mode,
    /// By their place in the results.
    files: Vec<usize>,
    pub bytes: u64,
    /// The name of the file, when there is only one.
    pub only: Option<String>,
    pub places: Vec<Where>,
    pub stays: Stays,
    /// How many of the files are hidden.
    pub hidden: usize,
    /// How many files of the system go with their folder.
    pub leftovers: usize,
    /// The chosen folders that will be empty, with the name that the user knows.
    pub emptied: Vec<(PathBuf, String)>,
    /// Whether they go too.
    pub with_folders: bool,
    /// Where they go.
    pub to: Vec<To>,
    /// The files that stay because nothing can be written on their drive, and one of the folders.
    pub stuck: Option<(usize, String)>,
    /// Those that may also be deleted online.
    pub online: Vec<Online>,
    /// What is lost once the Recycle Bin is emptied.
    pub lost: Option<Lost>,
    pub step: Step,
    pub scroll: ScrollHandle,
}

/// Where some of the files are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Where {
    pub folder: String,
    pub files: usize,
    pub bytes: u64,
}

/// Where some of the files go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct To {
    /// The folder of SleekTwin, or nothing for the Recycle Bin.
    pub trash: Option<Trash>,
    pub files: usize,
    pub bytes: u64,
}

/// What stays in the folders that were ticked whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stays {
    pub missing: usize,
    pub ignored: usize,
    pub unknown: usize,
    /// Files of Reference, seen through another path.
    pub same: usize,
}

/// The files that go without a copy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lost {
    pub missing: usize,
    pub unknown: usize,
    /// Some of them, when there are several.
    pub names: Vec<String>,
}

pub enum Step {
    Ask,
    Run(Run),
    Done(Done),
}

pub struct Run {
    pub progress: Arc<DeleteProgress>,
    started: Instant,
    /// The user has closed the app: it waits for the deletion to stop.
    is_closing: bool,
    _tasks: [Task<()>; 2],
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Done {
    pub moved: usize,
    pub bytes: u64,
    /// Where they are now.
    pub to: Vec<To>,
    /// The files that are still there, and why.
    pub failed: Vec<(String, String)>,
    pub is_stopped: bool,
    /// Nothing is left of these chosen folders.
    pub folders: Vec<String>,
}

/// What the other thread gives back.
struct Outcome {
    said: Vec<(usize, Result<(), NotMoved>)>,
    deleted: Deleted,
    /// Without what is gone.
    results: Results,
    removed: Removed,
}

/// What is needed to undo the deletion of a file.
pub struct PutBack {
    name: String,
    in_bin: Vec<InBin>,
    removed: Removed,
}

impl Deleting {
    pub fn count(&self) -> usize {
        self.files.len()
    }

    pub fn can_start(&self) -> bool {
        !self.files.is_empty()
    }

    /// The user has chosen this very file: a message is enough, with a way to undo it.
    fn is_one_file(&self) -> bool {
        match self.what {
            What::Ticked => false,
            What::Safe(item) | What::Anyway(item) => {
                self.files.len() == 1 && !matches!(item, Item::Folder(_))
            }
        }
    }

    /// Whether there is something to show.
    pub fn has_window(&self) -> bool {
        match &self.step {
            Step::Run(run) => !self.is_one_file() || run.started.elapsed() >= SOON,
            _ => true,
        }
    }

    /// Only to try the texts.
    #[cfg(test)]
    pub fn for_words(files: usize) -> Deleting {
        Deleting {
            what: What::Ticked,
            mode: Mode::Missing,
            files: (0..files).collect(),
            bytes: 0,
            only: None,
            places: Vec::new(),
            stays: Stays::default(),
            hidden: 0,
            leftovers: 0,
            emptied: Vec::new(),
            with_folders: true,
            to: Vec::new(),
            stuck: None,
            online: Vec::new(),
            lost: None,
            step: Step::Ask,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn goal(&self) -> Goal {
        goal(&self.to)
    }
}

pub fn goal(to: &[To]) -> Goal {
    let own = to.iter().filter(|to| to.trash.is_some()).count();
    match own {
        0 => Goal::RecycleBin,
        n if n == to.len() => Goal::OwnTrash,
        _ => Goal::Both,
    }
}

/// Where these files go. The Recycle Bin comes first.
fn places_to(
    results: &Results,
    session: &Session,
    files: impl IntoIterator<Item = usize>,
) -> Vec<To> {
    let mut all: Vec<To> = Vec::new();
    // The files of a folder follow each other.
    let mut last: Option<(&Path, usize)> = None;
    for file in files {
        let file = results.file(file);
        let place = match last {
            Some((folder, place)) if file.path.starts_with(folder) => place,
            _ => {
                let mut chosen = session.folders(Side::Cleanup).iter();
                let chosen = chosen.find(|folder| file.path.starts_with(&folder.real));
                let trash = match (results.destination(&file.path), chosen) {
                    (Destination::OwnTrash(trash), Some(chosen)) => Some(Trash::of(chosen, trash)),
                    _ => None,
                };
                let real = |to: &To| to.trash.as_ref().map(|trash| trash.real.clone());
                let wanted = trash.as_ref().map(|trash| trash.real.clone());
                let known = all.iter().position(|to| real(to) == wanted);
                let place = known.unwrap_or_else(|| {
                    all.push(To {
                        trash,
                        files: 0,
                        bytes: 0,
                    });
                    all.len() - 1
                });
                last = chosen.map(|chosen| (chosen.real.as_path(), place));
                place
            }
        };
        all[place].files += 1;
        all[place].bytes += file.size;
    }
    all.sort_by_key(|to| to.trash.is_some());
    all
}

impl Run {
    pub fn is_stopping(&self) -> bool {
        self.progress.is_cancelled()
    }
}

/// What is about to go, for the window that asks.
fn plan(results: &Results, session: &Session, mode: Mode, what: What) -> Deleting {
    let mut files: Vec<usize> = match what {
        What::Ticked => results.goes(mode).iter().copied().collect(),
        What::Safe(item) => results.safe_files(item),
        What::Anyway(item) => results.all_files(item),
    };
    files.sort_unstable();
    let mut stuck = None;
    for folder in session.folders(Side::Cleanup) {
        if *results.destination(&folder.real) != Destination::Nowhere {
            continue;
        }
        let before = files.len();
        files.retain(|&file| !results.file(file).path.starts_with(&folder.real));
        let more = before - files.len();
        if more > 0 {
            let (count, _) = stuck.get_or_insert((0, folder.shown.display().to_string()));
            *count += more;
        }
    }
    let goes: HashSet<usize> = files.iter().copied().collect();
    let is_hidden = |file: &&usize| {
        let file = results.file(**file);
        file.in_hidden || name(&file.path).starts_with('.')
    };
    let mut deleting = Deleting {
        what,
        mode,
        bytes: files.iter().map(|file| results.file(*file).size).sum(),
        only: match &files[..] {
            [file] => Some(name(&results.file(*file).path)),
            _ => None,
        },
        hidden: files.iter().filter(is_hidden).count(),
        places: Vec::new(),
        stays: Stays::default(),
        leftovers: 0,
        emptied: Vec::new(),
        with_folders: true,
        to: places_to(results, session, files.iter().copied()),
        stuck,
        online: Vec::new(),
        lost: matches!(what, What::Anyway(_)).then(|| lost(results, &files)),
        step: Step::Ask,
        scroll: ScrollHandle::new(),
        files,
    };
    if deleting.is_one_file() {
        // Nothing was asked about the folder around it.
        deleting.with_folders = false;
    }

    // How many of these files are inside each folder, at any level.
    let inside = results.count_inside(&goes);
    let synced = results.synced().filter(|(folder, _)| inside[*folder].0 > 0);
    let online = synced.map(|(folder, synced)| Online {
        files: inside[folder].0,
        folder: synced
            .is_inside
            .then(|| name(&session.shown(&synced.folder))),
        service: synced.service.clone(),
    });
    deleting.online = online.collect();
    let is_whole = |folder: usize| results.is_whole(folder, inside[folder].0);
    let roots = results.roots().iter().copied();
    for root in roots
        .clone()
        .filter(|root| inside[*root].0 > 0 && is_whole(*root))
    {
        let path = &results.folder(root).path;
        // It is not empty when the deleted files stay inside.
        if matches!(results.destination(path), Destination::OwnTrash(trash) if trash.starts_with(path))
        {
            continue;
        }
        deleting
            .emptied
            .push((path.clone(), name(&session.shown(path))));
    }

    // From the chosen folders down, as long as it stays short.
    let mut places: Vec<usize> = roots.filter(|root| inside[*root].0 > 0).collect();
    let children = |folder: usize| {
        let folders = results.folders_inside(folder).into_iter();
        folders
            .filter(|child| inside[*child].0 > 0)
            .collect::<Vec<_>>()
    };
    // Those that are cut into smaller ones only count the files directly inside.
    let mut cut: HashSet<usize> = HashSet::new();
    let own = |folder: usize, cut: &HashSet<usize>| match cut.contains(&folder) {
        false => inside[folder],
        true => children(folder)
            .into_iter()
            .fold(inside[folder], |(n, bytes), child| {
                (n - inside[child].0, bytes - inside[child].1)
            }),
    };
    loop {
        let can_cut = |folder: &&usize| !cut.contains(folder) && !is_whole(**folder);
        let smaller = places.iter().filter(can_cut).filter_map(|&folder| {
            let children = children(folder);
            let direct = children
                .iter()
                .fold(inside[folder].0, |n, child| n - inside[*child].0);
            let lines = children.len() + usize::from(direct > 0);
            (!children.is_empty() && places.len() - 1 + lines <= PLACES)
                .then_some((folder, children))
        });
        let Some((folder, children)) = smaller.max_by_key(|(folder, _)| inside[*folder].1) else {
            break;
        };
        cut.insert(folder);
        places.extend(children);
        places.retain(|&folder| own(folder, &cut).0 > 0);
    }
    for &folder in &places {
        let (files, bytes) = own(folder, &cut);
        let shown = session.shown(&results.folder(folder).path);
        deleting.places.push(Where {
            folder: match shown.parent() {
                Some(_) => place(session, Side::Cleanup, &results.folder(folder).path),
                None => shown.display().to_string(),
            },
            files,
            bytes,
        });
    }
    deleting
        .places
        .sort_by_key(|place| std::cmp::Reverse(place.bytes));

    if let What::Safe(Item::Folder(folder)) | What::Anyway(Item::Folder(folder)) = what {
        deleting.stays.add(results, folder);
    }
    if let Some(lost) = &deleting.lost {
        // These ones go.
        deleting.stays.missing = deleting.stays.missing.saturating_sub(lost.missing);
        deleting.stays.unknown = deleting.stays.unknown.saturating_sub(lost.unknown);
    }
    if what == What::Ticked && mode == Mode::Missing {
        // Only for the folders ticked whole: around a file ticked by itself, it is obvious that the rest stays.
        // Each folder comes after the one around it.
        let mut is_partly_ticked = vec![false; inside.len()];
        for folder in 0..inside.len() {
            let around = results.folder(folder).parent;
            if around.is_some_and(|around| !is_partly_ticked[around]) {
                continue;
            }
            match results.ticked(Item::Folder(folder), false).tick() {
                Tick::Nothing => {}
                Tick::Some => is_partly_ticked[folder] = true,
                Tick::All => deleting.stays.add(results, folder),
            }
        }
    }
    // The largest folders that go whole.
    let whole = (0..inside.len()).filter(|&folder| {
        let is_inside_another = results.folder(folder).parent.is_some_and(is_whole);
        inside[folder].0 > 0 && is_whole(folder) && !is_inside_another
    });
    deleting.leftovers = whole
        .map(|folder| results.folder(folder).totals.leftovers)
        .sum();
    deleting
}

pub fn lost(results: &Results, files: &[usize]) -> Lost {
    let mut lost = Lost::default();
    for &file in files {
        let entry = results.file(file);
        match entry.status {
            Status::Missing => lost.missing += 1,
            Status::CantTell(_) => lost.unknown += 1,
            _ => continue,
        }
        if files.len() > 1 && lost.names.len() < NAMES {
            lost.names.push(name(&entry.path));
        }
    }
    lost
}

impl Stays {
    fn add(&mut self, results: &Results, folder: usize) {
        let totals = results.folder(folder).totals;
        let same = results.same_files(folder);
        self.same += same;
        self.missing += totals.missing - same;
        self.ignored += totals.ignored;
        self.unknown += totals.cant_tell;
    }
}

impl Lost {
    pub fn count(&self) -> usize {
        self.missing + self.unknown
    }
}

/// Everything that the engine has to know. It checks each file again.
fn deletion(results: &Results, session: &Session, deleting: &Deleting) -> Deletion {
    let goes: HashSet<usize> = deleting.files.iter().copied().collect();
    let files = deleting.files.iter().map(|&id| {
        let file = results.file(id);
        let copies = match (deleting.mode, &file.status) {
            (Mode::Missing, Status::Safe(copies)) => {
                let copies = copies.dated().take(COPIES);
                copies
                    .map(|(path, date)| (path.to_path_buf(), date))
                    .collect()
            }
            (Mode::Missing, _) => Vec::new(),
            (Mode::Duplicates, _) => results.copies_that_stay(id, &goes, COPIES),
        };
        ToDelete {
            path: file.path.clone(),
            size: file.size,
            modified: file.modified,
            copies,
            is_anyway: deleting.lost.is_some() && results.is_unsafe(id),
        }
    });
    let chosen = session.folders(Side::Cleanup);
    // Those of Reference, and what the user ignores, even when there is nothing in it.
    let mut keep = results.report().reference.clone();
    for folder in chosen {
        keep.extend(
            folder
                .ignored
                .iter()
                .map(|ignored| folder.real.join(&ignored.path)),
        );
        let is_emptied = deleting
            .emptied
            .iter()
            .any(|(path, _)| *path == folder.real);
        if !is_emptied || !deleting.with_folders {
            keep.push(folder.real.clone());
        }
    }
    let rules = results.report().rules.iter();
    Deletion {
        files: files.collect(),
        folders: chosen.iter().map(|folder| folder.real.clone()).collect(),
        keep,
        leftovers: rules
            .filter(|rule| rule.made_by().is_some())
            .cloned()
            .collect(),
        system: Rule::system().iter().map(Rule::resolved).collect(),
        own_trash: {
            let places = results.destinations().iter();
            let own = places.filter_map(|(folder, place)| match place {
                Destination::OwnTrash(trash) => Some((folder.clone(), trash.clone())),
                _ => None,
            });
            own.collect()
        },
        bin: None,
    }
}

impl MainWindow {
    /// Nothing is deleted while the answers can still change.
    pub fn can_delete(&self) -> bool {
        self.scan.is_none()
    }

    /// Ticks or unticks what is behind the checkbox of a row.
    pub fn tick(&mut self, item: Item, is_inside: bool, cx: &mut Context<Self>) {
        if let Some(results) = &mut self.results {
            results.toggle(item, is_inside);
            self.count_ticks();
            cx.notify();
        }
    }

    /// Everything that the filters show and that can go.
    pub fn tick_shown(&mut self, cx: &mut Context<Self>) {
        if let Some(results) = &mut self.results {
            results.toggle_view(&self.view);
            self.count_ticks();
            cx.notify();
        }
    }

    pub fn untick_all(&mut self, cx: &mut Context<Self>) {
        if let Some(results) = &mut self.results {
            results.untick_all(self.mode);
            self.count_ticks();
            cx.notify();
        }
    }

    /// What the trash icon of a row does, if it has one.
    pub fn bin_action(&self, item: Item) -> Option<What> {
        let results = self.results.as_ref()?;
        if results.safe_count(item) > 0 {
            return Some(What::Safe(item));
        }
        // For a folder, it would not be clear enough: this is only in the menu.
        let can_ask = matches!(item, Item::File(_)) && results.has_unsafe_files(item);
        can_ask.then_some(What::Anyway(item))
    }

    /// Asks first, except for one file that has a copy.
    pub fn delete(&mut self, what: What, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_delete() || self.is_busy() {
            return;
        }
        let Some(results) = &self.results else {
            return;
        };
        let deleting = plan(results, &self.session, self.mode, what);
        if !deleting.can_start() && deleting.stuck.is_none() {
            return;
        }
        let is_now = deleting.is_one_file() && deleting.lost.is_none();
        self.is_large = false;
        self.toast = None;
        self.deleting = Some(deleting);
        self.focus.focus(window, cx);
        cx.notify();
        if is_now {
            self.start_delete(window, cx);
        }
    }

    pub fn remove_emptied(&mut self, remove: bool, cx: &mut Context<Self>) {
        if let Some(deleting) = &mut self.deleting {
            deleting.with_folders = remove;
            cx.notify();
        }
    }

    pub fn is_deleting(&self) -> bool {
        let step = self.deleting.as_ref().map(|deleting| &deleting.step);
        matches!(step, Some(Step::Run(_)))
    }

    pub fn start_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(deleting), Some(results)) = (&mut self.deleting, &self.results) else {
            return;
        };
        if !deleting.can_start() || !matches!(deleting.step, Step::Ask) {
            return;
        }
        let deletion = Deletion {
            bin: self.bin.clone(),
            ..deletion(results, &self.session, deleting)
        };
        let places = deleting.files.clone();
        // Remembered first: the app could be stopped before the end.
        let trashes: Vec<Trash> = deleting
            .to
            .iter()
            .filter_map(|to| to.trash.clone())
            .collect();
        let mut before = results.copy();
        let progress = Arc::new(DeleteProgress::default());
        let work = cx.background_spawn({
            let progress = progress.clone();
            async move {
                // Windows wants a thread of its own for the Recycle Bin.
                let run = move || {
                    let mut said = Vec::new();
                    let tell = |i: usize, result| said.push((places[i], result));
                    let deleted = delete(&deletion, &progress, tell);
                    let (mut gone, mut doubtful) = (HashSet::new(), Vec::new());
                    for (file, result) in &said {
                        match result {
                            Ok(()) | Err(NotMoved::Gone) => drop(gone.insert(*file)),
                            Err(NotMoved::Changed(why)) => doubtful.push((*file, why.clone())),
                            Err(NotMoved::Refused(_)) => {}
                        }
                    }
                    before.doubt(doubtful);
                    let (results, removed) = before.without(&gone, &deleted.folders);
                    Outcome {
                        said,
                        deleted,
                        results,
                        removed,
                    }
                };
                let work = std::thread::spawn(|| crash::during("a deletion", run));
                work.join().expect("its failures are caught")
            }
        });
        let end = cx.spawn_in(window, async move |this, cx| {
            let outcome = work.await;
            this.update_in(cx, |this, window, cx| this.end_delete(outcome, window, cx))
                .ok();
        });
        let show = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        deleting.step = Step::Run(Run {
            progress,
            started: Instant::now(),
            is_closing: false,
            _tasks: [end, show],
        });
        if !trashes.is_empty() {
            trashes
                .into_iter()
                .for_each(|trash| self.trashes.add(trash));
            self.save(cx);
        }
        cx.notify();
    }

    fn end_delete(
        &mut self,
        outcome: Result<Outcome, Box<Report>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(deleting), Some(before)) = (&mut self.deleting, &self.results) else {
            return;
        };
        let Step::Run(run) = &deleting.step else {
            return;
        };
        let is_closing = run.is_closing;
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(report) => {
                // Only a new scan can say what is left.
                self.deleting = None;
                self.results = None;
                self.refresh(cx);
                let text = "The deletion stopped by itself. Scan again to see what is left.";
                return self.say_stopped(*report, text, cx);
            }
        };
        if deleting.is_one_file() {
            self.end_one_file(outcome, cx);
            self.count_trash(cx);
            if is_closing {
                window.remove_window();
            }
            return;
        }
        let mut done = Done {
            is_stopped: outcome.said.len() < deleting.files.len(),
            ..Done::default()
        };
        let mut moved = Vec::new();
        for (id, result) in outcome.said {
            let file = before.file(id);
            match result {
                Ok(()) => {
                    moved.push(id);
                    done.moved += 1;
                    done.bytes += file.size;
                }
                Err(why) => {
                    let file = place(&self.session, Side::Cleanup, &file.path);
                    done.failed.push((file, why.to_string()));
                }
            }
        }
        done.to = places_to(before, &self.session, moved);
        let folders = outcome.deleted.folders.iter();
        done.folders = folders
            .map(|path| name(&self.session.shown(path)))
            .collect();
        let mode = deleting.mode;
        let is_over = deleting.what == What::Ticked && !done.is_stopped;
        let gone = (done.moved > 0).then(|| {
            let only = deleting.only.clone();
            let what = only.unwrap_or_else(|| files(done.moved));
            let said = goal(&done.to).in_sentence(format!("{what} moved"));
            // The Recycle Bin is enough when there are several places: the left side has the other ones.
            let trash = match &done.to[..] {
                [To { trash, .. }] => trash.as_ref().map(|trash| trash.shown.clone()),
                _ => None,
            };
            (said, trash)
        });
        deleting.step = Step::Done(done);
        self.forget(outcome.results, &outcome.deleted.folders, None, cx);
        if let Some((said, trash)) = gone {
            self.end_undo(said, trash);
        }
        if let Some(results) = &mut self.results
            && is_over
        {
            // Those that could not go would not go the next time either.
            results.untick_all(mode);
        }
        self.count_ticks();
        self.count_trash(cx);
        if is_closing {
            window.remove_window();
        }
    }

    /// A message says what happened. The window was not there, or only during the work.
    fn end_one_file(&mut self, mut outcome: Outcome, cx: &mut Context<Self>) {
        let deleting = self.deleting.take();
        let goal = deleting.as_ref().map(Deleting::goal).unwrap_or_default();
        let is_online = deleting.as_ref().is_some_and(|d| !d.online.is_empty());
        let name = deleting.and_then(|deleting| deleting.only);
        let (Some(name), Some((_, result))) = (name, outcome.said.pop()) else {
            // Stopped before the file has moved.
            cx.notify();
            return;
        };
        let (text, undo) = match &result {
            Ok(()) => {
                let in_bin = std::mem::take(&mut outcome.deleted.in_bin);
                let undo = (!in_bin.is_empty()).then(|| Undo {
                    said: goal.in_sentence(format!("{name} moved")),
                    session: self.session.clone(),
                    results: None,
                    selected: self.selected,
                    put_back: Some(PutBack {
                        name: name.clone(),
                        in_bin,
                        removed: outcome.removed,
                    }),
                });
                let online = match is_online {
                    true => " It may also be deleted online.",
                    false => "",
                };
                let moved = goal.in_sentence(format!("{name} moved"));
                (format!("{moved}.{online}"), undo)
            }
            Err(NotMoved::Gone) => (format!("{name} is not there any more."), None),
            Err(why) => (format!("{name} stays where it is: {why}."), None),
        };
        let offer = match undo {
            Some(_) => Offer::Undo,
            None => Offer::Nothing,
        };
        self.forget(outcome.results, &outcome.deleted.folders, undo, cx);
        self.show_toast(text, offer, true, cx);
    }

    /// Takes a file out of the Recycle Bin. The results are those of before, without a new scan.
    pub fn put_back(&mut self, undo: Undo, back: PutBack, cx: &mut Context<Self>) {
        let PutBack {
            name,
            in_bin,
            removed,
        } = back;
        let before = self.results.as_ref().map(Results::copy);
        let run = move || -> std::io::Result<Option<Results>> {
            for item in &in_bin {
                item.put_back()?;
            }
            Ok(before.map(|results| results.with(removed)))
        };
        let work = cx.background_spawn(async move { crash::during("an undo", run) });
        self.toast = None;
        self.putting_back = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                this.putting_back = None;
                let result = match result {
                    Ok(result) => result,
                    Err(report) => {
                        this.forget_deletions();
                        let text = format!(
                            "The undo stopped by itself. Scan again to see whether {name} is back."
                        );
                        return this.say_stopped(*report, text, cx);
                    }
                };
                let text = match result {
                    Ok(results) => {
                        if let Some(results) = results {
                            this.show_again(results, undo, cx);
                        }
                        format!("{name} is back where it was.")
                    }
                    Err(why) => {
                        this.forget_deletions();
                        format!("{name} could not be put back: {why}.")
                    }
                };
                this.show_toast(text, Offer::Nothing, true, cx);
                this.count_trash(cx);
            })
            .ok();
        }));
        cx.notify();
    }

    pub fn stop_delete(&mut self, cx: &mut Context<Self>) {
        if let Some(Step::Run(run)) = self.deleting.as_ref().map(|deleting| &deleting.step) {
            run.progress.cancel();
            cx.notify();
        }
    }

    pub fn close_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_deleting() {
            self.deleting = None;
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    pub fn press_in_delete(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let step = self.deleting.as_ref().map(|deleting| &deleting.step);
        match (&key.key[..], step) {
            // Not before: this key is too easy to press.
            ("enter", Some(Step::Done(_))) | ("escape", _) => self.close_delete(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Stops a deletion because the app closes. It closes by itself once this is done.
    pub fn close_after_delete(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(Step::Run(run)) = self.deleting.as_mut().map(|deleting| &mut deleting.step) {
            run.is_closing = true;
            run.progress.cancel();
            cx.notify();
            return true;
        }
        false
    }

    pub fn open_recycle_bin(&mut self, cx: &mut Context<Self>) {
        let (program, place) = match cfg!(windows) {
            true => ("explorer.exe", "shell:RecycleBinFolder"),
            false => ("xdg-open", "trash:///"),
        };
        if Command::new(program).arg(place).spawn().is_err() {
            let text = format!("The {BIN} could not be opened.");
            self.show_toast(text, Offer::Nothing, true, cx);
        }
    }
}
