//! Copying the missing files to Reference: which ones, where to, and how far it is.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use gpui_kit::*;
use sleektwin_core::text::size;
use sleektwin_core::{CopyProgress, Listed, Refusal, ToCopy, copy, display_path, free_space};

use crate::results::{Item, Results};
use crate::session::{Session, Side, name};
use crate::time_left::Speed;
use crate::window::MainWindow;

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
    /// Files whose copy would not count, because of their name or of their folder.
    pub left_out: usize,
    pub folder: Destination,
    pub step: Step,
}

/// Where the copies go.
pub struct Destination {
    pub path: PathBuf,
    pub is_new: bool,
    pub free: Option<u64>,
    /// Why nothing can be copied there.
    pub problem: Option<String>,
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
}

/// What happened to each file.
type Outcome = Vec<(usize, Result<PathBuf, String>)>;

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
        let inside = file.to.strip_prefix(&self.folder.path).ok()?;
        Some(inside.display().to_string())
    }

    pub fn can_start(&self) -> bool {
        !self.files.is_empty() && self.folder.problem.is_none()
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

/// A name for the folder of each Cleanup folder. A whole drive has one that is not allowed, and two folders
/// can have the same.
fn folder_names(session: &Session) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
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
        {
            n += 1;
            free = format!("{name} ({n})");
        }
        names.push(free);
    }
    names
}

impl Destination {
    fn new(path: PathBuf, listed: &Listed) -> Destination {
        let problem = listed.refuses(&path, false).map(|why| {
            let why = match why {
                Refusal::Outside => "This folder is not in Reference",
                Refusal::InCleanup => "This folder is in Cleanup",
                Refusal::InRecycleBin => "This folder is in a recycle bin",
                Refusal::Ignored => "This folder is ignored",
            };
            format!("{why}, so the copies would not count.")
        });
        Destination {
            is_new: !path.exists(),
            free: free_space(&path),
            problem,
            path,
        }
    }

    /// The last one of the user, or the usual one.
    fn first(session: &Session, last: Option<&Path>, listed: &Listed) -> Option<Destination> {
        let last = last.map(real);
        let usual = session.folders(Side::Reference).iter();
        let usual = usual.map(|folder| real(&folder.real.join(TO_SORT)));
        let mut folders = last.into_iter().chain(usual);
        let mut first = None;
        let is_good = |folder: &PathBuf| listed.refuses(folder, false).is_none();
        let good = folders.find(|folder| {
            first.get_or_insert_with(|| folder.clone());
            is_good(folder)
        });
        Some(Destination::new(good.or(first)?, listed))
    }
}

/// The missing files, with their place in this folder: `To sort/Phone/Camera/a.jpg`. Then how many would not
/// count there.
fn plan(
    results: &Results,
    session: &Session,
    of: Option<Item>,
    folder: &Path,
    listed: &Listed,
) -> (Vec<(usize, ToCopy)>, usize) {
    let names = folder_names(session);
    let mut left_out = 0;
    let mut files = Vec::new();
    for id in results.missing(of) {
        let file = results.file(id);
        let Some(chosen) = session.cleanup_folder_of(&file.path) else {
            continue;
        };
        let real = &session.folders(Side::Cleanup)[chosen].real;
        let inside = file.path.strip_prefix(real).unwrap_or(&file.path);
        let to = folder.join(&names[chosen]).join(inside);
        let is_refused = listed.refuses(&to, true);
        // When the whole folder is refused, that is what to say.
        if is_refused.is_some() && listed.refuses(folder, false).is_none() {
            left_out += 1;
            continue;
        }
        let file = ToCopy {
            from: file.path.clone(),
            size: file.size,
            modified: file.modified,
            to,
        };
        files.push((id, file));
    }
    (files, left_out)
}

impl MainWindow {
    /// Whether there is something to copy, and nothing in the way.
    pub fn can_copy(&self) -> bool {
        self.scan.is_none()
    }

    pub fn open_copy(&mut self, of: Option<Item>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_copy() || self.is_copying() {
            return;
        }
        let listed = listed(&self.session);
        let last = self.copy_to.as_deref();
        let Some(folder) = Destination::first(&self.session, last, &listed) else {
            return;
        };
        self.is_large = false;
        self.set_destination(of, folder, &listed);
        // So that Enter starts the copy, and not the button that opened this window.
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn set_destination(&mut self, of: Option<Item>, mut folder: Destination, listed: &Listed) {
        let Some(results) = &self.results else {
            return;
        };
        let (files, left_out) = plan(results, &self.session, of, &folder.path, listed);
        let bytes = files.iter().map(|(_, file)| file.size).sum();
        if let Some(free) = folder.free.filter(|free| *free < bytes) {
            let (needed, free) = (size(bytes), size(free));
            let problem = format!("Not enough space: {needed} needed, {free} free.");
            folder.problem.get_or_insert(problem);
        }
        self.copying = Some(Copying {
            of,
            files,
            bytes,
            unreadable: results.unreadable(of),
            left_out,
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
            let listed = listed(&this.session);
            let folder = Destination::new(real(path), &listed);
            if folder.problem.is_none() {
                this.copy_to = Some(display_path(&folder.path).into());
                this.save(cx);
            }
            this.set_destination(of, folder, &listed);
            cx.notify();
        });
    }

    pub fn is_copying(&self) -> bool {
        let step = self.copying.as_ref().map(|copying| &copying.step);
        matches!(step, Some(Step::Run(_)))
    }

    pub fn start_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let listed = listed(&self.session);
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
            async move {
                let mut outcome = Outcome::new();
                copy(&files, &listed, &progress, |i, result| {
                    outcome.push((i, result))
                });
                outcome
            }
        });
        let end = cx.spawn_in(window, async move |this, cx| {
            let outcome = work.await;
            this.update_in(cx, |this, window, cx| this.end_copy(outcome, window, cx))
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
                Ok(copy) => copies.push((copying.files[i].0, copy)),
                Err(why) => done
                    .failed
                    .extend(copying.inside(i).map(|file| (file, why))),
            }
        }
        done.copied = copies.len();
        done.first = copies.first().map(|(_, copy)| copy.clone());
        copying.step = Step::Done(done);
        if let Some(results) = &mut self.results {
            results.add_copies(&copies);
        }
        self.refresh(cx);
        self.show_selected();
        if is_closing {
            window.remove_window();
        }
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

    /// Whether the window can close now. If not, it closes by itself once the copy has stopped.
    pub fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(Step::Run(run)) = self.copying.as_mut().map(|copying| &mut copying.step) {
            run.is_closing = true;
            run.progress.cancel();
            cx.notify();
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests;
