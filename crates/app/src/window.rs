//! The main window: what it knows, and everything the user can do. The parts of the screen are drawn in
//! `views`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::available_parallelism;
use std::time::{Duration, Instant};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{TitleBar, VirtualListScrollHandle};
use gpui_kit::*;
use jiff::ZonedDateTime;
use sleektwin_core::text::{files, several};
use sleektwin_core::{End, Error, News, Options, Phase, Progress, Status, Twins, watch};

use crate::colors;
use crate::copy::Copying;
use crate::crash::{self, Report};
use crate::delete::{Deleting, PutBack};
use crate::duplicates;
use crate::export::{Shown, Table, separator};
use crate::kind::Kind;
use crate::panels::{Layout, Panel, Widths};
use crate::preview::{Preview, Previews};
use crate::report::Reported;
use crate::results::{Filter, Item, Results, Row, Sort, Ticked, View};
use crate::rules::Rules;
use crate::session::{Effect, How, Place, Session, Side, name};
use crate::store::{Settings, Store};
use crate::time_left::Speed;
use crate::trash::{Goal, Trashes};
use crate::updates::Updates;
use crate::views;

const TITLE: &str = "SleekTwin";
/// How many changes can be undone.
const UNDO: usize = 100;
/// How often a filter follows the answers of a scan. More often would be hard to read.
const REDRAW: Duration = Duration::from_secs(1);

/// The question that the window answers. One scan answers both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Is everything already in Reference?
    #[default]
    Missing,
    /// What exists more than once?
    Duplicates,
}

pub struct MainWindow {
    pub mode: Mode,
    pub session: Session,
    /// Nothing before the first check, or when the folders have changed since.
    pub results: Option<Results>,
    pub scan: Option<Scan>,
    /// Why the last check could not be done.
    pub problem: Option<String>,
    pub last_scan: Option<ZonedDateTime>,
    /// For the missing files. The text is for both.
    pub view: View,
    pub duplicates: duplicates::View,
    pub rows: Vec<Row>,
    /// Only for the duplicates: their rows do not all have the same height.
    pub heights: Rc<Vec<Size<Pixels>>>,
    pub selected: Option<Item>,
    /// The one of the other mode.
    selected_there: Option<Item>,
    pub toast: Option<Toast>,
    /// The last one that the user chose.
    export_folder: Option<PathBuf>,
    /// What the mouse holds, and what dropping it would do.
    pub drop: Option<Dropping>,
    pub name: Entity<InputState>,
    /// The window itself, for the keyboard.
    pub focus: FocusHandle,
    pub list: UniformListScrollHandle,
    pub blocks: VirtualListScrollHandle,
    /// The file with the whole list of its copies on screen.
    pub all_copies_of: Option<Item>,
    pub previews: Previews,
    /// Whether the details start with a picture. While one is read, they stay as they were for the file before.
    pub has_picture: bool,
    /// The selected file is shown in large, over everything else.
    pub is_large: bool,
    /// The window about the app is open.
    pub is_about: bool,
    pub reported: Reported,
    pub updates: Updates,
    /// The window for what is always ignored, when it is open.
    pub rules: Option<Rules>,
    /// The window for the copy of the missing files, when it is open.
    pub copying: Option<Copying>,
    /// The window for the deletion, when it is open.
    pub deleting: Option<Deleting>,
    /// Another Recycle Bin than the one of the user, for the tests.
    pub bin: Option<PathBuf>,
    /// What is ticked in the results of now.
    pub ticks: Ticks,
    /// The last folder that the user chose for the copies.
    pub copy_to: Option<PathBuf>,
    /// The results have left the screen because these rules have changed.
    pub rules_changed: bool,
    pub widths: Widths,
    pub resizing: Option<Resizing>,
    /// The folders opened without any filter, while there is one.
    opened: HashMap<usize, bool>,
    undo: Vec<Undo>,
    /// What was deleted last, when it was more than one file.
    gone: Option<Gone>,
    /// What is left to delete by hand.
    pub trashes: Trashes,
    pub putting_back: Option<Task<()>>,
    dark: Option<bool>,
    pub store: Store,
    _subscriptions: [Subscription; 3],
}

/// What the checkboxes of the list say together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ticks {
    /// For the checkbox above the list. Only in Missing files.
    pub shown: Ticked,
    pub files: usize,
    pub bytes: u64,
    /// How many of these files the filters hide.
    pub hidden: usize,
    pub goal: Goal,
}

/// Files that were deleted together.
struct Gone {
    said: String,
    /// The folder where they are, when they are not in the Recycle Bin.
    trash: Option<PathBuf>,
}

/// How to come back on the last thing that was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    CanUndo,
    /// The files only come back from the Recycle Bin.
    InBin,
    /// The same, from this folder.
    InTrash(PathBuf),
}

pub struct Scan {
    pub progress: Arc<Progress>,
    started: Instant,
    speed: Speed,
    /// The speed is the one of the files that only have copies on their own side.
    was_answered: bool,
    news: Receiver<Message>,
    /// The first answers, while those of before a pause are still on screen.
    first: Option<Box<(Session, Results)>>,
    /// The results on screen are the ones of this scan.
    pub has_results: bool,
    /// The filter may show other rows now.
    has_new_rows: bool,
    /// Other files may be safe now.
    has_new_answers: bool,
    drawn: Option<Instant>,
    /// Shown again if the user stops this scan before its first answers.
    previous: Option<Results>,
    _tasks: [Task<()>; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScanAction {
    Scan,
    /// Before the first answers: there is nothing to keep.
    Stop,
    Pause,
    Resume,
    ScanAgain,
}

/// From the thread of the scan.
pub enum Message {
    First(Box<(Session, Results)>),
    Answers(Vec<(usize, Status)>),
    Twins(usize, Vec<Vec<Twins>>),
}

impl Scan {
    /// Once in a while, to know the speed.
    fn measure(&mut self) {
        if self.progress.is_answered() != self.was_answered {
            // The count starts again.
            self.was_answered = true;
            self.speed = Speed::default();
            self.started = Instant::now();
        }
        if self.progress.phase() == Phase::Confirming {
            self.speed.add(self.started.elapsed(), self.bytes_read());
        }
    }

    /// Without those that were known.
    fn bytes_read(&self) -> u64 {
        let [done, cached] = [&self.progress.bytes_done, &self.progress.bytes_cached];
        done.load(Relaxed).saturating_sub(cached.load(Relaxed))
    }

    pub fn time_left(&self) -> Option<Duration> {
        let [done, total] = [&self.progress.bytes_done, &self.progress.bytes_total];
        let left = total.load(Relaxed).saturating_sub(done.load(Relaxed));
        self.speed.time_for(left)
    }
}

/// The last change is always the first one to be undone: each one is about the results that it has left.
pub struct Undo {
    /// What was done, for the top of the window.
    pub said: String,
    pub session: Session,
    /// Only when the change made them useless.
    pub results: Option<Results>,
    pub selected: Option<Item>,
    /// The change is a file that went to the Recycle Bin.
    pub put_back: Option<PutBack>,
}

pub struct Toast {
    pub text: SharedString,
    pub offer: Offer,
    _hide: Option<Task<()>>,
}

/// What a message proposes to do.
pub enum Offer {
    Nothing,
    Undo,
    Show(PathBuf),
    Report,
}

/// The side that the mouse is making larger or smaller.
#[derive(Clone, Copy)]
pub struct Resizing {
    pub panel: Panel,
    mouse: Pixels,
    width: f32,
}

pub struct Dropping {
    pub side: Side,
    pub paths: ExternalPaths,
    pub effects: Vec<Effect>,
}

impl MainWindow {
    pub fn new(store: Store, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let Settings {
            dark,
            widths,
            copy_to,
            trashes,
            no_updates,
            session,
        } = store.load();
        colors::apply(dark, window, cx);
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Filter by name"));
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // The system closes the window. On Linux, our own button does it too.
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            let may_close = this.update(cx, |this, cx| this.may_close(cx));
            may_close.unwrap_or(true)
        });
        window.on_next_frame(|_, _| crash::has_window());
        let (report, is_new) = store.cache.as_deref().and_then(crash::last).unzip();
        cx.defer_in(window, move |this, _, cx| {
            this.count_trash(cx);
            this.look_for_update(cx);
            if is_new == Some(true) {
                let text = "SleekTwin closed unexpectedly last time.";
                this.show_toast(text, Offer::Report, false, cx);
            }
        });
        Self {
            _subscriptions: [
                // Follow the system when it switches between light and dark while the app is open.
                cx.observe_window_appearance(window, |this, window, cx| {
                    colors::apply(this.dark, window, cx);
                    cx.notify();
                }),
                // The user may have deleted something in the file explorer.
                cx.observe_window_activation(window, |this, window, cx| {
                    if window.is_window_active() {
                        this.count_trash(cx);
                    }
                }),
                cx.subscribe(&name, |this, name, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        let text = name.read(cx).value().to_string();
                        this.change_view(cx, |view| view.name = text);
                    }
                }),
            ],
            mode: Mode::default(),
            session,
            results: None,
            scan: None,
            problem: None,
            last_scan: None,
            view: View::default(),
            duplicates: duplicates::View::default(),
            rows: Vec::new(),
            heights: Rc::default(),
            selected: None,
            selected_there: None,
            toast: None,
            export_folder: None,
            drop: None,
            name,
            focus,
            list: UniformListScrollHandle::new(),
            blocks: VirtualListScrollHandle::new(),
            all_copies_of: None,
            previews: Previews::default(),
            has_picture: false,
            is_large: false,
            is_about: false,
            reported: Reported {
                last: report,
                ..Reported::default()
            },
            updates: Updates::new(no_updates),
            rules: None,
            copying: None,
            deleting: None,
            bin: None,
            ticks: Ticks::default(),
            copy_to,
            rules_changed: false,
            widths,
            resizing: None,
            opened: HashMap::new(),
            undo: Vec::new(),
            gone: None,
            trashes: Trashes::new(trashes),
            putting_back: None,
            dark,
            store,
        }
    }

    // The folders.

    /// Changes the folders, or what is ignored in them. The results stay if they are still right.
    pub fn change(
        &mut self,
        cx: &mut Context<Self>,
        said: impl Into<String>,
        toast: Option<String>,
        edit: impl FnOnce(&mut Session),
    ) -> bool {
        if self.is_busy() {
            return false;
        }
        self.copying = None;
        self.deleting = None;
        self.listen(cx);
        let before = self.session.clone();
        edit(&mut self.session);
        if self.session == before {
            return false;
        }
        let has_answers = self.results.is_some() || self.scan.is_some();
        let has_new_rules = self.session.always != before.always;
        // Ignoring something more does not stop a scan. Other folders do.
        if !self.is_scan_right() {
            self.drop_scan(cx);
        }
        let still_right = match &mut self.results {
            Some(results) => results.follow(&self.session),
            None => true,
        };
        let undo = Undo {
            said: said.into(),
            session: before,
            results: if still_right {
                None
            } else {
                self.results.take()
            },
            selected: self.selected,
            put_back: None,
        };
        self.remember(undo);
        if has_answers && self.results.is_none() {
            self.rules_changed = has_new_rules;
        }
        self.problem = None;
        self.toast = None;
        if let Some(text) = toast {
            // Emptying the lists is the largest change: it can be undone for as long as nothing else is.
            let hide = !self.session.is_empty();
            self.show_toast(text, Offer::Undo, hide, cx);
        }
        self.save(cx);
        self.refresh(cx);
        true
    }

    fn remember(&mut self, undo: Undo) {
        self.gone = None;
        self.undo.push(undo);
        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }
    }

    /// The last thing that was done, for the top of the window.
    pub fn last_change(&self) -> Option<(&str, Change)> {
        let gone = self.gone.as_ref().map(|gone| {
            let trash = gone.trash.clone();
            (&gone.said[..], trash.map_or(Change::InBin, Change::InTrash))
        });
        gone.or_else(|| Some((&self.undo.last()?.said[..], Change::CanUndo)))
    }

    /// Several files were deleted, and only come back from the Recycle Bin, or from this folder. `Undo` would be
    /// about something else, that the user has forgotten.
    pub fn end_undo(&mut self, said: String, trash: Option<PathBuf>) {
        self.undo.clear();
        self.gone = Some(Gone { said, trash });
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if self.is_busy() {
            return;
        }
        self.listen(cx);
        let Some(mut undo) = self.undo.pop() else {
            return;
        };
        if let Some(back) = undo.put_back.take() {
            return self.put_back(undo, back, cx);
        }
        self.session = undo.session;
        if undo.results.is_some() || !self.is_scan_right() {
            self.drop_scan(cx);
        }
        if undo.results.is_some() {
            self.results = undo.results;
        }
        self.keep_right_results();
        self.toast = None;
        self.problem = None;
        self.save(cx);
        self.refresh(cx);
        if let Some(item) = undo.selected {
            self.select(item, cx);
        }
    }

    /// Whether the scan that goes on answers for the folders as they are now.
    fn is_scan_right(&mut self) -> bool {
        let results = self.results.as_mut().filter(|_| self.scan.is_some());
        results.is_some_and(|results| results.follow(&self.session))
    }

    fn keep_right_results(&mut self) {
        if let Some(results) = &mut self.results
            && !results.follow(&self.session)
        {
            self.results = None;
        }
    }

    pub fn start_over(&mut self, cx: &mut Context<Self>) {
        let said = "Both lists were emptied";
        let text = format!("{said}. Your files are not touched.");
        self.change(cx, said, Some(text), |session| {
            *session = session.emptied();
        });
    }

    pub fn remove_folder(&mut self, side: Side, folder: usize, cx: &mut Context<Self>) {
        let name = self.session.folders(side)[folder].name();
        let said = format!("{name} was removed from {}", side.name());
        let text = format!("{said}. It is still on your disk.");
        self.change(cx, said, Some(text), |session| session.remove(side, folder));
    }

    pub fn add_folders(&mut self, side: Side, paths: &[PathBuf], how: How, cx: &mut Context<Self>) {
        let mut places = Vec::new();
        let mut refused = None;
        for path in paths {
            match Place::find(path) {
                Ok(place) => places.push(place),
                Err(why) => refused = Some(why),
            }
        }
        let (mut added, mut done) = (Vec::new(), Vec::new());
        let is_changed = self.change(cx, "", None, |session| {
            for place in places {
                let name = name(&place.shown);
                match session.add(side, place, how) {
                    Effect::Nothing(why) => refused = Some(why),
                    Effect::Ignore { .. } => done.push(format!("{name} is ignored for now")),
                    Effect::AddAndIgnore { .. } => {
                        done.push(format!("{name} is in Reference, and ignored in Cleanup"));
                    }
                    Effect::StopIgnoring { .. } => {
                        done.push(format!("{name} is not ignored any more"));
                    }
                    Effect::Add => added.push(name),
                }
            }
        });
        if let Some(undo) = self.undo.last_mut().filter(|_| is_changed) {
            undo.said = match (&added[..], &done[..]) {
                ([name], []) => format!("{name} was added to {}", side.name()),
                ([], [text]) => text.clone(),
                (added, []) => format!("{} folders were added to {}", added.len(), side.name()),
                ([], done) => format!("{} folders are ignored for now", done.len()),
                (added, done) => format!("{} folders were dropped", added.len() + done.len()),
            };
        }
        // The new cards say the rest.
        match (refused, &done[..]) {
            (Some(why), _) => self.show_toast(why, Offer::Nothing, true, cx),
            (None, [text]) => self.show_toast(format!("{text}."), Offer::Undo, true, cx),
            (None, []) => {}
            (None, several) => {
                let text = format!("{} folders are ignored for now.", several.len());
                self.show_toast(text, Offer::Undo, true, cx);
            }
        }
    }

    pub fn choose_folders(&mut self, side: Side, cx: &mut Context<Self>) {
        self.pick(cx, true, move |this, paths, cx| {
            this.add_folders(side, &paths, How::Button, cx);
        });
    }

    pub fn choose_ignored(&mut self, side: Side, folder: usize, cx: &mut Context<Self>) {
        let Some(chosen) = self.session.folders(side).get(folder).cloned() else {
            return;
        };
        self.pick(cx, true, move |this, paths, cx| {
            this.ignore_inside(side, &chosen.real, &paths, cx);
        });
    }

    fn ignore_inside(
        &mut self,
        side: Side,
        folder: &Path,
        paths: &[PathBuf],
        cx: &mut Context<Self>,
    ) {
        // The list may have changed while the user was choosing.
        let folders = self.session.folders(side);
        let Some(folder) = folders.iter().position(|f| f.real == folder) else {
            return;
        };
        let outside = |place: &Place| {
            let effect = self.session.effect(side, place, How::Drop);
            effect != Effect::Ignore { folder }
        };
        let wrong = paths.iter().find_map(|path| match Place::find(path) {
            Ok(place) if outside(&place) => {
                Some(match self.session.effect(side, &place, How::Drop) {
                    Effect::Nothing(why) => why,
                    _ => format!("{} is not inside {}.", name(path), folders[folder].name()),
                })
            }
            Ok(_) => None,
            Err(why) => Some(why),
        });
        match wrong {
            Some(why) => self.show_toast(why, Offer::Nothing, true, cx),
            None => self.add_folders(side, paths, How::Drop, cx),
        }
    }

    pub fn pick(
        &mut self,
        cx: &mut Context<Self>,
        multiple: bool,
        then: impl FnOnce(&mut Self, Vec<PathBuf>, &mut Context<Self>) + 'static,
    ) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |this, cx| match answer {
                Ok(Ok(Some(paths))) => then(this, paths, cx),
                Ok(Err(error)) => {
                    let text = format!(
                        "The folders could not be shown ({error}). Drop them here instead."
                    );
                    this.show_toast(text, Offer::Nothing, true, cx);
                }
                Ok(Ok(None)) | Err(_) => {} // Closed by the user.
            })
            .ok();
        })
        .detach();
    }

    /// Several paths at once for the ignored files, which are shown together.
    pub fn stop_ignoring(
        &mut self,
        side: Side,
        folder: usize,
        paths: &[PathBuf],
        cx: &mut Context<Self>,
    ) {
        let mut refused = None;
        let said = match paths {
            [path] => format!("{} is not ignored any more", name(path)),
            paths => format!("{} are not ignored any more", files(paths.len())),
        };
        self.change(cx, said, None, |session| {
            for path in paths {
                if let Err(why) = session.stop_ignoring(side, folder, path) {
                    refused = Some(why);
                }
            }
        });
        if let Some(why) = refused {
            self.show_toast(why, Offer::Nothing, true, cx);
        }
    }

    pub fn hover_drop(&mut self, side: Side, paths: &ExternalPaths, cx: &mut Context<Self>) {
        let known = |drop: &Dropping| drop.side == side && drop.paths == *paths;
        if self.drop.as_ref().is_some_and(known) {
            return;
        }
        // On a copy, because one path can change what the next one does.
        let mut session = self.session.clone();
        let effects = paths.paths().iter().map(|path| match Place::find(path) {
            Ok(place) => session.add(side, place, How::Drop),
            Err(why) => Effect::Nothing(why),
        });
        self.drop = Some(Dropping {
            side,
            effects: effects.collect(),
            paths: paths.clone(),
        });
        cx.notify();
    }

    pub fn leave_drop(&mut self, side: Side, cx: &mut Context<Self>) {
        if self.drop.as_ref().is_some_and(|drop| drop.side == side) {
            self.drop = None;
            cx.notify();
        }
    }

    // The check.

    pub fn can_scan(&self) -> bool {
        let has_none = Side::BOTH.map(|side| self.session.folders(side).is_empty());
        match self.mode {
            Mode::Missing => has_none == [false, false],
            Mode::Duplicates => has_none != [true, true],
        }
    }

    /// The results, if they answer the question of this mode. The other one can be asked without Reference.
    pub fn answers(&self) -> Option<&Results> {
        let has_reference = !self.session.folders(Side::Reference).is_empty();
        let has_answer = has_reference || self.mode == Mode::Duplicates;
        self.results.as_ref().filter(|_| has_answer)
    }

    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.is_large = false;
        std::mem::swap(&mut self.selected, &mut self.selected_there);
        self.refresh(cx);
        self.show_selected();
    }

    /// What the button does now. It follows what is on screen.
    pub fn scan_action(&self) -> ScanAction {
        match (&self.scan, &self.results) {
            (None, None) => ScanAction::Scan,
            (Some(_), None) => ScanAction::Stop,
            (Some(_), Some(_)) => ScanAction::Pause,
            (None, Some(results)) if results.paused_at().is_some() => ScanAction::Resume,
            (None, Some(_)) => ScanAction::ScanAgain,
        }
    }

    pub fn folders_to_scan(&self) -> &Session {
        match &self.results {
            Some(results) if results.paused_at().is_some() => results.to_resume(&self.session),
            _ => &self.session,
        }
    }

    pub fn start_scan(&mut self, cx: &mut Context<Self>) {
        if !self.can_scan() || self.scan.is_some() || self.is_busy() {
            return;
        }
        let progress = Arc::new(Progress::default());
        let session = self.folders_to_scan().clone();
        let cache = self.store.cache.clone();
        let (tell, news) = channel();
        let work = cx.background_spawn({
            let progress = progress.clone();
            async move { crash::during("a scan", || scan(&session, cache, &progress, &tell)) }
        });
        self.follow_scan(progress, news, work, cx);
    }

    pub fn follow_scan(
        &mut self,
        progress: Arc<Progress>,
        news: Receiver<Message>,
        work: Task<Result<Result<End, Error>, Box<Report>>>,
        cx: &mut Context<Self>,
    ) {
        let end = cx.spawn(async move |this, cx| {
            let outcome = work.await;
            this.update(cx, |this, cx| match outcome {
                Ok(outcome) => this.end_scan(outcome, cx),
                Err(report) => {
                    // What it had already found is right.
                    this.stop_scan(cx);
                    this.say_stopped(*report, "The scan stopped by itself.", cx);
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
                    this.scan.iter_mut().for_each(Scan::measure);
                    this.listen(cx);
                    cx.notify();
                });
                if shown.is_err() {
                    break;
                }
            }
        });
        self.forget_deletions();
        // After a pause, the results stay on screen.
        let previous = self.results.take_if(|r| r.paused_at().is_none());
        self.scan = Some(Scan {
            progress,
            started: Instant::now(),
            speed: Speed::default(),
            was_answered: false,
            news,
            first: None,
            has_results: false,
            has_new_rows: false,
            has_new_answers: false,
            drawn: None,
            previous,
            _tasks: [end, show],
        });
        self.problem = None;
        self.rules_changed = false;
        self.toast = None;
        self.previews.clear(cx);
        self.refresh(cx);
    }

    /// What the scan has said since the last time.
    fn listen(&mut self, cx: &mut Context<Self>) {
        let Some(scan) = &mut self.scan else {
            return;
        };
        // Before the news, so that all the answers are there.
        let is_answered = scan.progress.is_answered();
        let news: Vec<Message> = scan.news.try_iter().collect();
        for message in news {
            match message {
                Message::First(first) => scan.first = Some(first),
                Message::Answers(answers) => {
                    let results = match &mut scan.first {
                        Some(first) => Some(&mut first.1),
                        None => self.results.as_mut(),
                    };
                    if let Some(results) = results {
                        results.learn(answers);
                    }
                    scan.has_new_answers = true;
                    // Without a filter, the rows stay the same: only their answers change.
                    let has_filter = self.view.filter != Filter::All;
                    scan.has_new_rows |= has_filter && self.mode == Mode::Missing;
                }
                Message::Twins(from, sets) => {
                    let results = match &mut scan.first {
                        Some(first) => Some(&mut first.1),
                        None => self.results.as_mut(),
                    };
                    if let Some(results) = results {
                        let has_moved = results.learn_twins(from, sets);
                        scan.has_new_rows |= has_moved && self.mode == Mode::Duplicates;
                    }
                    scan.has_new_answers = true;
                }
            }
        }
        // After a pause, what was already read is found again first. Until then, the results of before say more.
        let is_reading = scan.progress.phase() == Phase::Confirming && scan.bytes_read() > 0;
        let before = self.results.as_ref();
        let first = scan.first.take_if(|first| {
            // A file that was safe and is not any more does not wait for what is left to compare.
            let is_better = |before| {
                first.1.knows_as_much(before) || is_answered && first.1.has_lost_copies(before)
            };
            is_reading || before.is_none_or(is_better)
        });
        if let Some(first) = first {
            self.show_first(*first, cx);
        }
        let Some(scan) = &mut self.scan else {
            return;
        };
        let has_news = scan.has_new_rows || scan.has_new_answers;
        if has_news && scan.drawn.is_none_or(|time| time.elapsed() >= REDRAW) {
            let has_new_rows = std::mem::take(&mut scan.has_new_rows);
            scan.has_new_answers = false;
            scan.drawn = Some(Instant::now());
            match has_new_rows {
                true => self.refresh(cx),
                // More files can be ticked now.
                false => self.count_ticks(),
            }
        }
    }

    fn show_first(&mut self, first: (Session, Results), cx: &mut Context<Self>) {
        let (session, mut results) = first;
        if let Some(before) = &self.results {
            if !results.follow(&self.session) {
                // For example, an ignored folder has to be checked after all.
                self.drop_scan(cx);
                self.session = self.session.refreshed();
                self.keep_right_results();
                return self.show_final_rows(cx);
            }
            results.go_on_from(before);
            results.take_ticks(before);
            for undo in &mut self.undo {
                let selected = undo.selected;
                undo.selected = selected.and_then(|item| results.find(item, before));
            }
            self.find_again(&results);
        } else {
            self.session = session;
            // The files do not have the same places any more.
            self.undo.iter_mut().for_each(|undo| undo.selected = None);
            self.view.opened.clear();
            self.opened.clear();
            self.duplicates.opened.clear();
            self.selected = None;
            self.selected_there = None;
            self.list.scroll_to_item(0, ScrollStrategy::Top);
            self.blocks.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.results = Some(results);
        // The older ones are not worth their memory any more.
        self.undo.iter_mut().for_each(|undo| undo.results = None);
        if let Some(scan) = &mut self.scan {
            scan.previous = None;
            scan.has_results = true;
            scan.has_new_rows = true;
        }
    }

    fn end_scan(&mut self, outcome: Result<End, Error>, cx: &mut Context<Self>) {
        self.listen(cx);
        // The answers of before a pause are too old now, even if they said more: a copy may have disappeared.
        let first = self.scan.as_mut().and_then(|scan| scan.first.take());
        if let Some(first) = first.filter(|_| outcome.is_ok()) {
            self.show_first(*first, cx);
        }
        if self.scan.take().is_none() {
            return;
        }
        match outcome {
            Ok(end) => {
                if let Some(results) = &mut self.results {
                    results.finish(end);
                }
                self.last_scan = Some(ZonedDateTime::now());
            }
            Err(error) => {
                self.results = None;
                self.problem = Some(error.to_string());
            }
        }
        self.show_final_rows(cx);
    }

    /// What is already known stays. Before the first answers, goes back to the results of the scan before,
    /// if there are some.
    pub fn stop_scan(&mut self, cx: &mut Context<Self>) {
        self.listen(cx);
        self.drop_scan(cx);
    }

    /// Without listening to what it still has to say: it could bring back the folders as they were.
    fn drop_scan(&mut self, cx: &mut Context<Self>) {
        let Some(scan) = self.scan.take() else {
            return;
        };
        scan.progress.cancel();
        match &mut self.results {
            Some(results) if scan.has_results => {
                results.pause(scan.share_done());
                self.last_scan = Some(ZonedDateTime::now());
            }
            // Still those of before the pause.
            Some(_) => {}
            None => self.results = scan.previous,
        }
        self.show_final_rows(cx);
    }

    /// In the usual order again.
    fn show_final_rows(&mut self, cx: &mut Context<Self>) {
        let unread = self.results.as_ref().map(|r| r.totals().unread);
        if self.view.filter == Filter::Unread && unread.unwrap_or_default() == 0 {
            self.view.filter = Filter::All;
        }
        self.refresh(cx);
        self.show_selected();
        self.count_trash(cx);
    }

    // The results.

    /// Finds the rows again after a change of the results or of the view.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.rows = match (self.answers(), self.mode) {
            (Some(results), Mode::Missing) => results.rows(&self.view),
            (Some(results), Mode::Duplicates) => {
                results.duplicate_rows(&self.duplicates, &self.view.name)
            }
            (None, _) => Vec::new(),
        };
        self.heights = Rc::new(match self.mode {
            Mode::Missing => Vec::new(),
            Mode::Duplicates => {
                let rows = self.rows.iter();
                let heights = rows.map(|row| size(px(0.), views::duplicates::height(row)));
                let mut heights: Vec<Size<Pixels>> = heights.collect();
                if let Some(last) = heights.last_mut() {
                    last.height += views::duplicates::GAP;
                }
                heights
            }
        });
        let is_there = |item: Item| self.rows.iter().any(|row| row.item == item);
        if !self.selected.is_some_and(is_there) {
            self.selected = self.rows.first().map(|row| row.item);
        }
        self.count_ticks();
        cx.notify();
    }

    /// To do after each change of the answers, of the filters or of the checkboxes.
    pub fn count_ticks(&mut self) {
        let Some(results) = self.answers() else {
            self.ticks = Ticks::default();
            return;
        };
        self.ticks = Ticks {
            shown: results.ticked_in_view(&self.view),
            files: results.goes(self.mode).len(),
            bytes: results.bytes_that_go(self.mode),
            hidden: results.hidden_by(self.mode, &self.view, &self.duplicates),
            goal: results.goal(|| results.goes(self.mode).iter().copied().collect()),
        };
    }

    /// Files are being copied or deleted: nothing else can change.
    pub fn is_busy(&self) -> bool {
        self.is_copying() || self.is_deleting() || self.putting_back.is_some()
    }

    /// Whether the window can close now. If not, it closes by itself once the work has stopped.
    pub fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        let is_waiting = self.close_after_copy(cx) || self.close_after_delete(cx);
        !is_waiting
    }

    /// Takes the results without what has been deleted, and how to undo this. Nothing else moves on screen.
    pub fn forget(
        &mut self,
        mut results: Results,
        folders: &[PathBuf],
        undo: Option<Undo>,
        cx: &mut Context<Self>,
    ) {
        let place = self.position().unwrap_or_default();
        if let Some(before) = &self.results {
            results.take_ticks(before);
        }
        self.find_again(&results);
        match undo {
            Some(undo) => self.remember(undo),
            None => self.forget_places(self.undo.len()),
        }
        for folder in (0..self.session.folders(Side::Cleanup).len()).rev() {
            if folders.contains(&self.session.folders(Side::Cleanup)[folder].real) {
                self.session.remove(Side::Cleanup, folder);
            }
        }
        self.results = results.follow(&self.session).then_some(results);
        self.previews.clear(cx);
        self.save(cx);
        let selected = self.selected;
        self.refresh(cx);
        if selected.is_none() && !self.rows.is_empty() {
            // The next one, at the same height.
            let row = &self.rows[place.min(self.rows.len() - 1)];
            self.selected = Some(row.item.owner());
        }
    }

    /// A deletion cannot be undone in other results: its file is still in the Recycle Bin.
    pub fn forget_deletions(&mut self) {
        self.gone = None;
        let last = self.undo.iter().rposition(|undo| undo.put_back.is_some());
        if let Some(last) = last {
            self.forget_places(last + 1);
            self.toast = None;
        }
    }

    /// The first changes only bring back the folders of before: the files do not have the same places any
    /// more.
    fn forget_places(&mut self, count: usize) {
        for undo in &mut self.undo[..count] {
            undo.results = None;
            undo.selected = None;
        }
        self.undo.retain(|undo| undo.put_back.is_none());
    }

    /// The results of before a deletion, once its file is back.
    pub fn show_again(&mut self, mut results: Results, undo: Undo, cx: &mut Context<Self>) {
        if let Some(now) = &self.results {
            results.take_ticks(now);
        }
        self.find_again(&results);
        self.results = results.follow(&self.session).then_some(results);
        self.previews.clear(cx);
        self.refresh(cx);
        if let Some(item) = undo.selected {
            self.select(item, cx);
        }
    }

    /// The same folders stay open, and the same row selected, in other results.
    fn find_again(&mut self, results: &Results) {
        let Some(before) = &self.results else {
            return;
        };
        let find = |item| results.find(item, before);
        for opened in [&mut self.view.opened, &mut self.opened] {
            let now = opened.drain().filter_map(|(folder, is_open)| {
                let Item::Folder(folder) = find(Item::Folder(folder))? else {
                    return None;
                };
                Some((folder, is_open))
            });
            *opened = now.collect();
        }
        let opened = self.duplicates.opened.drain();
        let opened = opened.filter_map(|(item, is_open)| Some((find(item)?, is_open)));
        self.duplicates.opened = opened.collect();
        self.selected = self.selected.and_then(find);
        self.selected_there = self.selected_there.and_then(find);
        self.all_copies_of = self.all_copies_of.and_then(find);
    }

    pub fn change_view(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut View)) {
        let before = self.view.clone();
        edit(&mut self.view);
        let whole = |view: &View| view.filter == Filter::All && view.name.trim().is_empty();
        match (whole(&before), whole(&self.view)) {
            (true, false) => self.opened = std::mem::take(&mut self.view.opened),
            (false, true) => self.view.opened = std::mem::take(&mut self.opened),
            (false, false)
                if (before.filter, &before.name) != (self.view.filter, &self.view.name) =>
            {
                self.view.opened.clear();
            }
            _ => {}
        }
        self.refresh(cx);
        self.show_selected();
    }

    pub fn change_duplicates(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut duplicates::View),
    ) {
        edit(&mut self.duplicates);
        self.refresh(cx);
        self.show_selected();
    }

    pub fn sort_by(&mut self, sort: Sort, cx: &mut Context<Self>) {
        self.change_view(cx, |view| {
            view.reversed = view.sort == sort && !view.reversed;
            view.sort = sort;
        });
    }

    /// Opens or closes a folder or a block.
    pub fn toggle(&mut self, item: Item, is_open: bool, cx: &mut Context<Self>) {
        self.selected = Some(item);
        match item {
            Item::Folder(folder) => self.change_view(cx, |view| {
                view.opened.insert(folder, !is_open);
            }),
            _ => {
                self.duplicates.opened.insert(item, !is_open);
                // The block stays where the mouse is.
                self.refresh(cx);
            }
        }
    }

    fn position(&self) -> Option<usize> {
        let selected = self.selected?;
        self.rows.iter().position(|row| row.item == selected)
    }

    pub fn show_selected(&self) {
        if let Some(row) = self.position() {
            match self.mode {
                Mode::Missing => self.list.scroll_to_item(row, ScrollStrategy::Center),
                Mode::Duplicates => self.blocks.scroll_to_item(row, ScrollStrategy::Center),
            }
        }
    }

    /// Scrolls as little as possible to show this row, with the lines that say more about it.
    fn show_block(&self, row: usize) {
        let height = |rows: &[Size<Pixels>]| {
            let heights = rows.iter().map(|size| size.height);
            heights.fold(px(0.), |sum, height| sum + height)
        };
        let item = self.rows[row].item;
        let lines = self.rows[row..].iter();
        let lines = lines.take_while(|line| line.item.owner() == item).count();
        let top = height(&self.heights[..row]);
        let bottom = top + height(&self.heights[row..row + lines]);
        let bottom = match self.rows[row].depth {
            0 => bottom + views::duplicates::GAP,
            _ => bottom,
        };

        let screen = self.blocks.bounds().size.height;
        let offset = self.blocks.base_handle().offset();
        let y = if top < -offset.y || bottom - top > screen {
            -top // Without enough room for everything, the title comes first.
        } else if bottom > screen - offset.y {
            screen - bottom
        } else {
            return;
        };
        self.blocks.base_handle().set_offset(point(offset.x, y));
    }

    pub fn select(&mut self, item: Item, cx: &mut Context<Self>) {
        self.selected = Some(item);
        self.show_selected();
        cx.notify();
    }

    /// Ignores a file or a folder until its Cleanup folder is removed, and goes to the next one. For a file
    /// with several copies in Cleanup, they all stay.
    pub fn ignore(&mut self, item: Item, cx: &mut Context<Self>) {
        if !self.can_ignore(item) {
            return;
        }
        let Some(results) = &self.results else {
            return;
        };
        let paths: Vec<PathBuf> = match item {
            Item::Set(set) => {
                let copies = results.duplicates().copies(set, results.ground());
                let ours = copies.filter(|(side, ..)| *side == Side::Cleanup);
                ours.map(|(_, path, _)| path.to_path_buf()).collect()
            }
            _ => vec![results.path(item).to_path_buf()],
        };
        let Some(first) = paths.first() else {
            return;
        };
        let next = self.after(item);
        let said = match paths.len() {
            1 => format!("{} is ignored for now", name(first)),
            n => format!(
                "{} and its copies are ignored for now ({n} files)",
                name(first)
            ),
        };
        let text = format!("{said}.");
        let is_file = item.is_file();
        self.change(cx, said, Some(text), |session| {
            for path in &paths {
                if let Some(folder) = session.cleanup_folder_of(path) {
                    session.ignore(Side::Cleanup, folder, path, is_file);
                }
            }
        });
        let is_there = |item: &Item| self.rows.iter().any(|row| row.item == *item);
        if let Some(next) = next.into_iter().find(is_there) {
            self.select(next, cx);
        }
    }

    /// The items to select when this one leaves the list, the best one first.
    fn after(&self, item: Item) -> Vec<Item> {
        let items = self.rows.iter().map(|row| row.item);
        let Some(place) = items.clone().position(|other| other == item) else {
            return Vec::new();
        };
        let before = items.clone().take(place).rev();
        let mut next: Vec<Item> = items.skip(place + 1).chain(before).collect();
        next.retain(|item| item.owner() == *item);
        if item.is_file() {
            // From one file to the next, without stopping at the folders. The order stays the same.
            next.sort_by_key(|item| !item.is_file());
        }
        next
    }

    pub fn open(&self, path: &Path, cx: &mut Context<Self>) {
        cx.open_with_system(&self.session.shown(path));
    }

    pub fn show_in_folder(&self, path: &Path, cx: &mut Context<Self>) {
        cx.reveal_path(&self.session.shown(path));
    }

    pub fn copy_path(&self, path: &Path, cx: &mut Context<Self>) {
        let text = self.session.shown(path).display().to_string();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    /// The path of an item, on the Cleanup side.
    pub fn path_of(&self, item: Item) -> Option<PathBuf> {
        let path = self.results.as_ref()?.path(item);
        (path != Path::new("")).then(|| path.to_path_buf())
    }

    pub fn can_ignore(&self, item: Item) -> bool {
        match item {
            Item::Folder(_) | Item::File(_) => {}
            Item::Set(set) => {
                let kind = self.results.as_ref();
                let kind = kind.and_then(|results| results.duplicates().kind_of_set(set));
                return kind.is_some_and(|kind| kind != duplicates::Kind::Reference);
            }
            _ => return false,
        }
        let stays = |results: &Results| {
            results.is_root(item) || results.is_kept(item) || results.is_system(item)
        };
        !self.results.as_ref().is_none_or(stays)
            && self.ignored_by(item).is_none()
            && self.rule_of(item).is_none()
    }

    /// The Cleanup folder, and the path in it, that keep this item ignored for now.
    pub fn ignored_by(&self, item: Item) -> Option<(usize, PathBuf)> {
        let results = self.results.as_ref().filter(|r| !r.is_kept(item))?;
        let path = results.path(item);
        let folder = self.session.cleanup_folder_of(path)?;
        let chosen = &self.session.folders(Side::Cleanup)[folder];
        let inside = path.strip_prefix(&chosen.real).ok()?;
        Some((folder, chosen.ignoring(inside)?.to_path_buf()))
    }

    pub fn press(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = key.modifiers;
        // These two can be over all the others.
        if self.reported.is_open {
            if key.key == "escape" {
                self.close_report(cx);
            }
            return;
        }
        if self.is_about {
            if key.key == "escape" {
                self.close_about(cx);
            }
            return;
        }
        if self.copying.is_some() {
            return self.press_in_copy(key, window, cx);
        }
        if self.deleting.is_some() {
            return self.press_in_delete(key, window, cx);
        }
        if self.rules.is_some() {
            if key.key == "escape" {
                self.close_rules(window, cx);
            }
            return;
        }
        if modifiers.secondary(cx) && key.key == "z" {
            return self.undo(cx);
        }
        if modifiers.secondary(cx) && key.key == "f" && !self.is_large {
            return self.name.update(cx, |name, cx| name.focus(window, cx));
        }
        if key.key == "f5" {
            return self.start_scan(cx);
        }
        if self.is_large {
            return self.press_in_large(key, cx);
        }
        let is_typing = self.name.focus_handle(cx).is_focused(window);
        if is_typing && key.key == "escape" {
            return self.focus.focus(window, cx);
        }
        if is_typing || modifiers.modified() {
            return;
        }
        let Some(place) = self.position() else {
            return;
        };
        let Row { item, is_open, .. } = self.rows[place];
        let last = self.rows.len() - 1;
        let is_folder = matches!(item, Item::Folder(_) | Item::Block(_) | Item::Inside(..));
        let to = match &key.key[..] {
            "up" => place.saturating_sub(1),
            "down" => (place + 1).min(last),
            "pageup" => place.saturating_sub(10),
            "pagedown" => (place + 10).min(last),
            "home" => 0,
            "end" => last,
            "left" if is_folder && is_open => return self.toggle(item, true, cx),
            "left" => {
                let depth = self.rows[place].depth;
                let above = self.rows[..place].iter().rposition(|row| row.depth < depth);
                above.unwrap_or(place)
            }
            "right" if is_folder && !is_open => return self.toggle(item, false, cx),
            "right" => (place + 1).min(last),
            // A button has its own use of this key.
            "enter" if self.focus.is_focused(window) => return self.activate(item, is_open, cx),
            "space" if self.focus.is_focused(window) => return self.show_large(window, cx),
            "i" => return self.ignore(item, cx),
            _ => return,
        };
        cx.stop_propagation();
        // Some lines only say more about the one above them.
        let is_line = |row: &Row| row.item.owner() != row.item;
        let mut to = to;
        while to > place && to < last && is_line(&self.rows[to]) {
            to += 1;
        }
        while is_line(&self.rows[to]) {
            to -= 1;
        }
        self.selected = Some(self.rows[to].item);
        match self.mode {
            Mode::Missing => self.list.scroll_to_item(to, ScrollStrategy::Nearest),
            Mode::Duplicates => self.show_block(to),
        }
        cx.notify();
    }

    /// Double click, or Enter.
    pub fn activate(&mut self, item: Item, is_open: bool, cx: &mut Context<Self>) {
        match item {
            Item::File(_) | Item::Set(_) => {
                if let Some(path) = self.path_of(item) {
                    self.open(&path, cx);
                }
            }
            _ => self.toggle(item, is_open, cx),
        }
    }

    // The pictures.

    pub fn show_large(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_some_and(|item| self.has_content(item)) {
            self.is_large = true;
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    /// Whether it is a file that can be shown.
    pub fn has_content(&self, item: Item) -> bool {
        let is_system = |results: &Results| results.is_system(item);
        item.is_file() && !self.results.as_ref().is_some_and(is_system)
    }

    pub fn close_large(&mut self, cx: &mut Context<Self>) {
        self.is_large = false;
        self.show_selected();
        cx.notify();
    }

    fn press_in_large(&mut self, key: &Keystroke, cx: &mut Context<Self>) {
        let Some(item) = self.selected.filter(|_| !key.modifiers.modified()) else {
            return;
        };
        match &key.key[..] {
            "space" | "escape" => self.close_large(cx),
            "left" | "up" => self.step(false, cx),
            "right" | "down" => self.step(true, cx),
            "enter" => self.activate(item, false, cx),
            "i" => self.ignore(item, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Goes to the next file on screen, or to the one before. Folders have nothing to show.
    pub fn step(&mut self, is_forward: bool, cx: &mut Context<Self>) {
        let [before, after] = self.files_around();
        if let Some(file) = if is_forward { after } else { before } {
            self.select(file, cx);
        }
    }

    pub fn files_around(&self) -> [Option<Item>; 2] {
        let Some(place) = self.position() else {
            return [None, None];
        };
        let is_file = |item: &Item| self.has_content(*item) && item.owner() == *item;
        let mut before = self.rows[..place].iter().rev().map(|row| row.item);
        let mut after = self.rows[place + 1..].iter().map(|row| row.item);
        [before.find(is_file), after.find(is_file)]
    }

    /// Reads what is on screen, then what the next key would show.
    fn read_pictures(&mut self, with_details: bool, cx: &mut Context<Self>) {
        let mut items = Vec::new();
        if with_details || self.is_large {
            items.extend(self.selected);
        }
        if self.is_large {
            let [before, after] = self.files_around();
            items.extend(after.into_iter().chain(before));
        }
        let files = items.into_iter().filter(|item| self.has_content(*item));
        let files = files.filter_map(|item| {
            let path = self.path_of(item)?;
            let shown = self.session.shown(&path);
            Some((path, shown))
        });
        let files = files.collect();
        self.previews.want(files, cx);
    }

    /// Before each drawing.
    pub fn prepare(&mut self, layout: Layout, cx: &mut Context<Self>) {
        let has_content = self.selected.is_some_and(|item| self.has_content(item));
        self.is_large &= has_content && self.answers().is_some();
        self.read_pictures(layout.right.is_some(), cx);
        let file = self.selected.filter(|item| self.has_content(*item));
        if let Some(path) = file.and_then(|item| self.path_of(item)) {
            self.has_picture = match self.previews.get(&path) {
                Preview::Ready(_) => true,
                Preview::Nothing => false,
                // Only these are worth waiting for.
                Preview::Reading { is_long: true } => {
                    matches!(Kind::of(&path), Kind::Photo | Kind::Video)
                }
                Preview::Reading { is_long: false } => self.has_picture,
            };
        }
    }

    // The two sides.

    pub fn layout(&self, window: &Window) -> Layout {
        self.widths.layout(inner_width(window))
    }

    pub fn start_resizing(
        &mut self,
        panel: Panel,
        event: &MouseDownEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if event.click_count == 2 {
            self.widths.reset(panel);
            self.save(cx);
            return cx.notify();
        }
        let layout = self.layout(window);
        self.resizing = Some(Resizing {
            panel,
            mouse: event.position.x,
            width: match panel {
                Panel::Left => layout.left,
                Panel::Right => layout.right.unwrap_or_default(),
            },
        });
        cx.notify();
    }

    pub fn resize(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) {
        let Some(from) = self.resizing else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            // The button was released outside the window.
            return self.stop_resizing(cx);
        }
        let moved = f32::from(event.position.x - from.mouse);
        let width = match from.panel {
            Panel::Left => from.width + moved,
            Panel::Right => from.width - moved,
        };
        self.widths.resize(from.panel, width, inner_width(window));
        cx.notify();
    }

    pub fn stop_resizing(&mut self, cx: &mut Context<Self>) {
        if self.resizing.take().is_some() {
            self.save(cx);
            cx.notify();
        }
    }

    // The list, as a file.

    pub fn export(&mut self, cx: &mut Context<Self>) {
        let shown = Shown {
            mode: self.mode,
            view: self.view.clone(),
            duplicates: self.duplicates.clone(),
        };
        let folder = self.export_folder.clone().unwrap_or_else(documents);
        let answer = cx.prompt_for_new_path(&folder, Some(shown.file_name()));
        cx.spawn(async move |this, cx| {
            let path = match answer.await {
                Ok(Ok(Some(path))) => path,
                Ok(Err(error)) => {
                    let text = format!("The window to save a file could not be shown ({error}).");
                    return this.update(cx, |this, cx| {
                        this.show_toast(text, Offer::Nothing, true, cx);
                    });
                }
                Ok(Ok(None)) | Err(_) => return Ok(()), // Closed by the user.
            };
            let table = this.update(cx, |this, _| {
                this.export_folder = path.parent().map(Path::to_path_buf);
                let results = this.results.as_ref()?;
                Some(Table::new(results, &this.session, &shown, separator()))
            })?;
            let Some(table) = table else {
                return Ok(()); // The results have changed in the meantime.
            };
            let rows = several(table.rows, "row");
            let file = name(&path);
            let saved =
                cx.background_spawn(async move { crash::during("an export", || table.save(path)) });
            let saved = saved.await;
            this.update(cx, |this, cx| match saved {
                Err(report) => this.say_stopped(*report, "The export stopped by itself.", cx),
                Ok(Ok(path)) => {
                    let text = format!("{rows} saved in {}.", name(&path));
                    this.show_toast(text, Offer::Show(path), true, cx);
                }
                Ok(Err(error)) => {
                    let text = format!("{file} could not be saved: {error}");
                    this.show_toast(text, Offer::Nothing, true, cx);
                }
            })
        })
        .detach_and_log_err(cx);
    }

    // The rest.

    pub fn show_toast(
        &mut self,
        text: impl Into<SharedString>,
        offer: Offer,
        hide: bool,
        cx: &mut Context<Self>,
    ) {
        let hide = hide.then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_secs(10))
                    .await;
                this.update(cx, |this, cx| {
                    this.toast = None;
                    cx.notify();
                })
                .ok();
            })
        });
        self.toast = Some(Toast {
            text: text.into(),
            offer,
            _hide: hide,
        });
        cx.notify();
    }

    pub fn flip_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::component::ActiveTheme;
        let dark = !cx.theme().is_dark();
        // Back to what the system says: follow it again.
        let system = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        self.dark = (dark != system).then_some(dark);
        colors::apply(self.dark, window, cx);
        self.save(cx);
        cx.notify();
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        let settings = Settings {
            dark: self.dark,
            widths: self.widths,
            copy_to: self.copy_to.clone(),
            trashes: self.trashes.places.clone(),
            no_updates: self.updates.is_off,
            session: self.session.clone(),
        };
        if let Err(error) = self.store.save(&settings) {
            let text = format!("Your folders will not be remembered: {error}");
            self.show_toast(text, Offer::Nothing, true, cx);
        }
    }
}

/// Where to save a file, until the user chooses another folder.
fn documents() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    let documents = home.join("Documents");
    if documents.is_dir() { documents } else { home }
}

fn scan(
    session: &Session,
    cache: Option<PathBuf>,
    progress: &Progress,
    tell: &Sender<Message>,
) -> Result<End, Error> {
    let session = session.refreshed();
    let folders = |side| session.folders(side).iter().map(|f| f.shown.clone());
    let options = Options {
        cleanup: folders(Side::Cleanup).collect(),
        reference: folders(Side::Reference).collect(),
        ignore: session.rules(),
        threads: available_parallelism().map_or(4, |cores| cores.get().min(16)),
        duplicates: true,
        skip_hidden: session.always.hidden,
        cache,
    };
    watch(&options, progress, |news| {
        let message = match news {
            News::First(report) => {
                let results = Results::first(session.clone(), *report);
                Message::First(Box::new((session.clone(), results)))
            }
            News::Files(answers) => Message::Answers(answers),
            News::Twins(from, sets) => Message::Twins(from, sets),
        };
        // Nobody listens after a stop.
        let _ = tell.send(message);
    })
}

/// Without the shadow that the app draws around itself on Linux.
fn inner_width(window: &Window) -> f32 {
    let is_alone = !window.is_maximized() && !window.is_fullscreen();
    let shadow = match window.window_decorations() {
        Decorations::Client { .. } if is_alone => window.client_inset().unwrap_or_default(),
        _ => px(0.),
    };
    f32::from(window.viewport_size().width - shadow * 2.)
}

fn options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(1440.), px(860.)), cx)),
        window_min_size: Some(size(px(960.), px(600.))),
        titlebar: Some(TitlebarOptions {
            title: Some(TITLE.into()),
            ..TitleBar::title_bar_options()
        }),
        // On Linux, this title bar instead of the one of the desktop.
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some("sleektwin".into()),
        ..TitleBar::window_options()
    }
}

pub fn open(cx: &mut App) {
    let options = options(cx);
    let window = gpui_kit::open_window(options, cx, |window, cx| {
        #[cfg(target_os = "linux")]
        crate::processor::draw_with_opengl(window, cx);
        cx.new(|cx| MainWindow::new(Store::of_the_user(), window, cx))
    });
    cx.spawn(async move |_| {
        if let Err(error) = window.await {
            // For example, without the driver of the graphics card. The app would stay there, without a window.
            panic!("The window could not be opened: {error:#}");
        }
    })
    .detach();
}
