//! Copying the missing files: which ones, where to, and how far it is.
//!
//! The user copies wherever they want, because a copy deletes nothing. A file only becomes safe to delete if
//! the next scan will find its copy.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant, SystemTime};

use gpui_kit::*;
use sleektwin_core::{CopyProgress, Listed, NotCounted, ToCopy, copy, free_space};

use crate::crash;
use crate::results::{Item, Results};
use crate::session::{How, Place, Session, Side, name};
use crate::time_left::Speed;
use crate::window::{MainWindow, Offer};

/// The folder proposed in Reference, so that nothing is mixed with what is already sorted.
const TO_SORT: &str = "To sort";

/// The window for the copy, when it is open.
pub struct Copying {
    /// Only this file or this folder, or everything.
    of: Option<Item>,
    /// Each one with its place in the results.
    files: Vec<(usize, ToCopy)>,
    pub bytes: u64,
    /// Files that could not be read, so nothing says whether they are missing.
    pub unreadable: usize,
    /// Files that will still be missing because of their own name or folder, wherever the copies go.
    pub not_counted: usize,
    pub folder: Destination,
    pub step: Step,
}

/// Where the copies go.
#[derive(Clone)]
pub struct Destination {
    pub place: Place,
    pub is_new: bool,
    /// Otherwise, a scan has to read what it already has.
    is_empty: bool,
    pub free: Option<u64>,
    /// Why a scan does not look there.
    pub why_not: Option<NotCounted>,
    /// Whether to add it to Reference. Only asked when it makes the copies count.
    pub add: Option<bool>,
}

pub enum Step {
    Ask,
    Run(Run),
    Done(Done),
}

pub struct Run {
    progress: Arc<CopyProgress>,
    started: Instant,
    speed: Speed,
    /// The user has closed the app: it waits for the copy to stop.
    is_closing: bool,
    _tasks: [Task<()>; 2],
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Done {
    pub copied: usize,
    /// The first copy, to show it.
    pub first: Option<PathBuf>,
    /// The files that are still missing, from the folder chosen by the user, and why.
    pub failed: Vec<(String, String)>,
    pub is_stopped: bool,
    /// How many of the copies the next scan will not find, and why.
    pub not_counted: usize,
    pub why_not: Option<NotCounted>,
    /// It comes from the folder that the user chose, not from these files.
    pub is_whole_folder: bool,
    /// The folder of the copies is now in Reference.
    pub is_added: bool,
}

/// What happened to each file.
type Outcome = Vec<(usize, Result<(PathBuf, Option<SystemTime>), String>)>;

impl Copying {
    pub fn count(&self) -> usize {
        self.files.len()
    }

    /// The name of the file, when there is only one.
    pub fn only(&self) -> Option<String> {
        match &self.files[..] {
            [(_, file)] => Some(name(&file.from)),
            _ => None,
        }
    }

    /// Where a file goes, from the folder of the copies.
    pub fn inside(&self, file: usize) -> Option<String> {
        let (_, file) = self.files.get(file)?;
        let inside = file.to.strip_prefix(&self.folder.place.real).ok()?;
        Some(inside.display().to_string())
    }

    pub fn has_room(&self) -> bool {
        self.folder.free.is_none_or(|free| self.bytes <= free)
    }

    pub fn can_start(&self) -> bool {
        !self.files.is_empty() && self.has_room()
    }
}

impl Run {
    pub fn files_done(&self) -> usize {
        self.progress.files_done.load(Relaxed) as usize
    }

    /// Each byte is written, then read again.
    pub fn bytes_done(&self) -> u64 {
        self.progress.bytes_done.load(Relaxed) / 2
    }

    pub fn time_left(&self, bytes: u64) -> Option<Duration> {
        self.speed.time_for(bytes.saturating_sub(self.bytes_done()))
    }

    pub fn is_stopping(&self) -> bool {
        self.progress.is_cancelled()
    }
}

/// What the next scan will see in Reference.
fn listed(session: &Session) -> Listed {
    let folders = |side| session.folders(side).iter().map(|f| f.real.clone());
    Listed::new(
        &folders(Side::Cleanup).collect::<Vec<_>>(),
        &folders(Side::Reference).collect::<Vec<_>>(),
        &session.rules(),
    )
}

/// The path without links, also for a folder that does not exist yet.
fn real(path: &Path) -> PathBuf {
    if let Ok(real) = path.canonicalize() {
        return real;
    }
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return path.to_path_buf();
    };
    match parent.canonicalize() {
        Ok(parent) => parent.join(name),
        Err(_) => path.to_path_buf(),
    }
}

/// A name in `to` for the folder of each Cleanup folder. A whole drive has one that is not allowed, two
/// folders can have the same, and it can be the Cleanup folder itself.
fn folder_names(session: &Session, to: &Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let is_cleanup = |path: &Path| {
        let mut folders = session.folders(Side::Cleanup).iter();
        folders.any(|folder| folder.real.starts_with(path))
    };
    for folder in session.folders(Side::Cleanup) {
        let allowed = |c: char| !c.is_control() && !r#"<>:"/\|?*"#.contains(c);
        let name = folder.name().replace(|c| !allowed(c), " ");
        let words: Vec<&str> = name.split_whitespace().collect();
        let name = match words.join(" ").trim_end_matches(['.', ' ']) {
            "" => Side::Cleanup.name().to_string(),
            name => name.to_string(),
        };
        let mut n = 1;
        let mut free = name.clone();
        // Windows does not see the difference between upper and lower case.
        while names
            .iter()
            .any(|n| n.to_lowercase() == free.to_lowercase())
            || is_cleanup(&to.join(&free))
        {
            n += 1;
            free = format!("{name} ({n})");
        }
        names.push(free);
    }
    names
}

impl Destination {
    fn new(session: &Session, place: Place) -> Destination {
        let real = &place.real;
        let why_not = listed(session).why_not(real, false);
        let can_ask = matches!(why_not, Some(NotCounted::Outside | NotCounted::InCleanup));
        let add = can_ask && {
            let mut after = session.clone();
            after.add(Side::Reference, place.clone(), How::Button);
            listed(&after).why_not(real, false).is_none()
        };
        let mut inside = std::fs::read_dir(real).into_iter().flatten();
        Destination {
            is_new: !real.exists(),
            is_empty: inside.next().is_none(),
            free: free_space(real),
            why_not,
            // The copies are usually made to delete the originals.
            add: add.then_some(true),
            place,
        }
    }

    /// The last one of the user while a scan looks there, or the usual one.
    fn first(session: &Session, last: Option<&Path>) -> Option<Destination> {
        let place = |path: PathBuf| Place {
            shown: session.shown(&path),
            real: path,
            is_folder: true,
        };
        let usual = session.folders(Side::Reference).iter();
        let usual = usual.map(|folder| real(&folder.real.join(TO_SORT)));
        let last = last.map(real);
        let mut folders = last.into_iter().chain(usual.clone());
        let listed = listed(session);
        let good = folders.find(|folder| listed.why_not(folder, false).is_none());
        let folder = good.or_else(|| usual.clone().next())?;
        Some(Destination::new(session, place(folder)))
    }
}

/// The missing files, with their place in this folder: `To sort/Phone/Camera/a.jpg`.
fn plan(
    results: &Results,
    session: &Session,
    of: Option<Item>,
    folder: &Path,
) -> Vec<(usize, ToCopy)> {
    let names = folder_names(session, folder);
    let files = results.missing(of).into_iter().filter_map(|id| {
        let file = results.file(id);
        let chosen = session.cleanup_folder_of(&file.path)?;
        let real = &session.folders(Side::Cleanup)[chosen].real;
        let inside = file.path.strip_prefix(real).unwrap_or(&file.path);
        let file = ToCopy {
            from: file.path.clone(),
            size: file.size,
            modified: file.modified,
            to: folder.join(&names[chosen]).join(inside),
        };
        Some((id, file))
    });
    files.collect()
}

impl MainWindow {
    /// Whether there is something to copy, and nothing in the way.
    pub fn can_copy(&self) -> bool {
        self.scan.is_none()
    }

    pub fn open_copy(&mut self, of: Option<Item>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_copy() || self.is_busy() {
            return;
        }
        let last = self.copy_to.as_deref();
        let Some(folder) = Destination::first(&self.session, last) else {
            return;
        };
        self.is_large = false;
        self.set_destination(of, folder);
        // So that Enter starts the copy, and not the button that opened this window.
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn set_destination(&mut self, of: Option<Item>, folder: Destination) {
        let Some(results) = &self.results else {
            return;
        };
        let files = plan(results, &self.session, of, &folder.place.real);
        let mut not_counted = 0;
        // When it is the whole folder, that is what to say.
        if folder.why_not.is_none() {
            let listed = listed(&self.session);
            let is_lost = |(_, file): &&(usize, ToCopy)| listed.why_not(&file.to, true).is_some();
            not_counted = files.iter().filter(is_lost).count();
        }
        self.copying = Some(Copying {
            of,
            bytes: files.iter().map(|(_, file)| file.size).sum(),
            files,
            unreadable: results.unreadable(of),
            not_counted,
            folder,
            step: Step::Ask,
        });
    }

    pub fn choose_copy_folder(&mut self, cx: &mut Context<Self>) {
        self.pick(cx, false, |this, paths, cx| {
            let (Some(copying), Some(path)) = (&this.copying, paths.first()) else {
                return;
            };
            if !matches!(copying.step, Step::Ask) {
                return;
            }
            let of = copying.of;
            match Place::find(path) {
                Ok(place) => {
                    this.copy_to = Some(place.shown.clone());
                    this.save(cx);
                    this.set_destination(of, Destination::new(&this.session, place));
                }
                Err(problem) => this.show_toast(problem, Offer::Nothing, true, cx),
            }
            cx.notify();
        });
    }

    /// Whether the folder of the copies will join Reference.
    pub fn add_copy_folder(&mut self, add: bool, cx: &mut Context<Self>) {
        if let Some(copying) = &mut self.copying
            && copying.folder.add.is_some()
        {
            copying.folder.add = Some(add);
            cx.notify();
        }
    }

    pub fn is_copying(&self) -> bool {
        let step = self.copying.as_ref().map(|copying| &copying.step);
        matches!(step, Some(Step::Run(_)))
    }

    pub fn start_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(copying) = &mut self.copying else {
            return;
        };
        if !copying.can_start() || !matches!(copying.step, Step::Ask) {
            return;
        }
        let progress = Arc::new(CopyProgress::default());
        let files: Vec<ToCopy> = copying.files.iter().map(|(_, file)| file.clone()).collect();
        let work = cx.background_spawn({
            let progress = progress.clone();
            let run = move || {
                let mut outcome = Outcome::new();
                copy(&files, &progress, |i, result| {
                    // Some drives do not keep the date of the original.
                    let date = |path: &PathBuf| path.metadata().ok()?.modified().ok();
                    let result = result.map(|path| {
                        let modified = date(&path);
                        (path, modified)
                    });
                    outcome.push((i, result));
                });
                outcome
            };
            async move { crash::during("a copy", run) }
        });
        let end = cx.spawn_in(window, async move |this, cx| {
            let outcome = work.await;
            this.update_in(cx, |this, window, cx| match outcome {
                Ok(outcome) => this.end_copy(outcome, window, cx),
                Err(report) => {
                    this.copying = None;
                    let text =
                        "The copy stopped by itself. Scan again to see what is still missing.";
                    this.say_stopped(*report, text, cx);
                }
            })
            .ok();
        });
        let show = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let shown = this.update(cx, |this, cx| {
                    if let Some(Step::Run(run)) = this.copying.as_mut().map(|c| &mut c.step) {
                        run.speed.add(run.started.elapsed(), run.bytes_done());
                        cx.notify();
                    }
                });
                if shown.is_err() {
                    break;
                }
            }
        });
        copying.step = Step::Run(Run {
            progress,
            started: Instant::now(),
            speed: Speed::default(),
            is_closing: false,
            _tasks: [end, show],
        });
        cx.notify();
    }

    fn end_copy(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        let Some(copying) = &mut self.copying else {
            return;
        };
        let Step::Run(run) = &copying.step else {
            return;
        };
        let is_closing = run.is_closing;
        let mut done = Done {
            is_stopped: outcome.len() < copying.files.len(),
            ..Done::default()
        };
        let mut copies = Vec::new();
        for (i, result) in outcome {
            match result {
                Ok((copy, modified)) => copies.push((copying.files[i].0, copy, modified)),
                Err(why) => done
                    .failed
                    .extend(copying.inside(i).map(|file| (file, why))),
            }
        }
        done.copied = copies.len();
        done.first = copies.first().map(|(_, copy, _)| copy.clone());
        let folder = copying.folder.clone();
        copying.step = Step::Done(Done::default());
        if folder.add == Some(true) && !copies.is_empty() {
            done.is_added = self.join_reference(&folder, cx);
        }
        // Where they really are: a link could lead them somewhere else.
        let listed = listed(&self.session);
        copies.retain(|(_, copy, _)| {
            let why_not = listed.why_not(copy, true);
            done.why_not = done.why_not.or(why_not);
            why_not.is_none()
        });
        done.not_counted = done.copied - copies.len();
        done.is_whole_folder = listed.why_not(&folder.place.real, false).is_some();
        if let Some(copying) = &mut self.copying {
            copying.step = Step::Done(done);
        }
        if let Some(results) = &mut self.results {
            results.add_copies(&copies);
        }
        self.forget_deletions();
        self.refresh(cx);
        self.show_selected();
        if is_closing {
            window.remove_window();
        }
    }

    /// Adds the folder of the copies to Reference. The answers stay, because one more folder there can only
    /// make more files safe to delete.
    fn join_reference(&mut self, folder: &Destination, cx: &mut Context<Self>) -> bool {
        // It exists now, so its real path can be another one.
        let Ok(place) = Place::find(&folder.place.shown) else {
            return false;
        };
        if let Some(results) = &mut self.results {
            results.add_reference(&place, !folder.is_empty);
        }
        // Any other change closes the window.
        let copying = self.copying.take();
        let said = format!("{} was added to Reference", name(&place.shown));
        self.change(cx, said, None, |session| {
            session.add(Side::Reference, place.clone(), How::Button);
        });
        self.copying = copying;
        let mut folders = self.session.folders(Side::Reference).iter();
        folders.any(|folder| folder.real == place.real)
    }

    pub fn stop_copy(&mut self, cx: &mut Context<Self>) {
        if let Some(Step::Run(run)) = self.copying.as_ref().map(|copying| &copying.step) {
            run.progress.cancel();
            cx.notify();
        }
    }

    pub fn close_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_copying() {
            self.copying = None;
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    pub fn press_in_copy(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        let step = self.copying.as_ref().map(|copying| &copying.step);
        match (&key.key[..], step) {
            ("enter", Some(Step::Ask)) => self.start_copy(window, cx),
            ("enter", Some(Step::Done(_))) | ("escape", _) => self.close_copy(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Stops the copy because the app closes. It closes by itself once this is done.
    pub fn close_after_copy(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(Step::Run(run)) = self.copying.as_mut().map(|copying| &mut copying.step) {
            run.is_closing = true;
            run.progress.cancel();
            cx.notify();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
