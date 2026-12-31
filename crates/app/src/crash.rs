//! When the app itself fails: a report is written on this computer, and nothing is sent. The window shows it at
//! once if it is still there. Otherwise, the next start says that there is one.

use std::any::Any;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, set_hook, take_hook};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use std::{env, fs, io};

use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use sleektwin_core::create_private;
use sleektwin_core::text::several;

use crate::about::VERSION;
#[cfg(test)]
use pretend::open;

/// Where a user can paste a report.
pub const PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new");
const CLOSED: &str = "SleekTwin closed unexpectedly";
const FILE: &str = "last-problem.json";
/// The same report, for a text editor.
const TEXT: &str = "SleekTwin problem.txt";
/// Some errors describe everything they were working on.
const LONGEST: usize = 2000;

/// Only the last one is kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub title: String,
    /// In seconds.
    at: i64,
    /// What was going on, such as `a scan`.
    during: Option<String>,
    /// What the user can copy.
    pub text: String,
    /// The user has already been told.
    is_told: bool,
}

impl Report {
    /// `Today at 21:52, during a scan.`
    pub fn when(&self) -> String {
        let at = Timestamp::from_second(self.at).unwrap_or_default();
        let at = at.to_zoned_datetime(TimeZone::system());
        let is_today = at.date() == ZonedDateTime::now().date();
        let day = if is_today { "Today" } else { "%b %-d" };
        let at = at.strftime(&format!("{day} at %H:%M")).to_string();
        match &self.during {
            Some(works) => format!("{at}, during {works}."),
            None => format!("{at}."),
        }
    }

    fn read(folder: &Path) -> Option<Report> {
        serde_json::from_slice(&fs::read(folder.join(FILE)).ok()?).ok()
    }

    fn write(&self, folder: &Path) -> io::Result<()> {
        create_private(folder)?;
        fs::write(folder.join(FILE), serde_json::to_vec_pretty(self)?)
    }

    /// For the text editor, because there is no window to say it.
    fn write_text(&self, folder: &Path) -> io::Result<PathBuf> {
        let file = folder.join(TEXT);
        let text = format!(
            "{}\n\nNothing has been sent: this report stays on this computer. To help fix the problem, \
             paste it on\nthis page and say what you were doing. Read it first: it can contain the name of \
             a file.\n\n{PAGE}\n\n----\n\n{}\n",
            self.title, self.text
        );
        fs::write(&file, text)?;
        Ok(file)
    }
}

/// The last report, and whether it is the one of an end that the user has not been told about yet. It is not new
/// any more after this.
pub fn last(folder: &Path) -> Option<(Report, bool)> {
    let mut report = Report::read(folder)?;
    let is_new = !std::mem::replace(&mut report.is_told, true);
    if is_new {
        // If it cannot be written, it is said once more.
        let _ = report.write(folder);
    }
    Some((report, is_new))
}

/// What a report needs to know, kept ready: when it is written, everything else may be broken.
struct State {
    folder: Option<PathBuf>,
    system: String,
    started: Option<Instant>,
    /// The window is there, so the next start can speak for this one.
    has_window: bool,
    during: Vec<&'static str>,
    /// The one of now.
    first: Option<Report>,
}

static STATE: Mutex<State> = Mutex::new(State {
    folder: None,
    system: String::new(),
    started: None,
    has_window: false,
    during: Vec::new(),
    first: None,
});

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

thread_local! {
    static IS_EXPECTED: Cell<bool> = const { Cell::new(false) };
}

/// From now on, a failure leaves a report in this folder.
pub fn watch(folder: Option<PathBuf>) {
    {
        let mut state = state();
        state.folder = folder;
        state.system = system();
        state.started = Some(Instant::now());
    }
    let usual = take_hook();
    // This runs first, even on Windows, where the system then ends the app at once.
    set_hook(Box::new(move |failure| {
        usual(failure);
        if IS_EXPECTED.get() {
            return;
        }
        let place = failure.location().map(|at| place(at.file(), at.line()));
        state().fail(message(failure.payload()), place);
    }));
}

/// The first picture of the window is on screen.
pub fn has_window() {
    state().has_window = true;
}

/// The app was closed as usual. If something failed, it was not enough to close it.
pub fn end() {
    let mut state = state();
    if let Some(mut report) = state.first.take() {
        report.title = "Something went wrong".into();
        report.is_told = true;
        state.write(&report);
    }
}

/// Does something long, that the window waits for. If it fails, the window stays open and has the report.
pub fn during<T>(work: &'static str, run: impl FnOnce() -> T) -> Result<T, Box<Report>> {
    state().during.push(work);
    let done = catch_unwind(AssertUnwindSafe(|| {
        #[cfg(test)]
        pretend::fail_if_asked();
        run()
    }));
    let mut state = state();
    let done = done.map_err(|why| {
        let first = state.first.take();
        let mut report = first.unwrap_or_else(|| state.report(message(&*why), None));
        let (_, name) = work.split_once(' ').unwrap_or(("", work));
        report.title = format!("The {name} stopped by itself");
        report.is_told = true;
        state.write(&report);
        Box::new(report)
    });
    if let Some(i) = state.during.iter().position(|other| *other == work) {
        state.during.remove(i);
    }
    done
}

/// Does something that a damaged file can make fail. The app is not the problem.
pub fn expected<T>(run: impl FnOnce() -> T) -> Option<T> {
    let before = IS_EXPECTED.replace(true);
    let done = catch_unwind(AssertUnwindSafe(run));
    IS_EXPECTED.set(before);
    done.ok()
}

impl State {
    fn fail(&mut self, why: &str, place: Option<String>) {
        if let Some(mut report) = self.first.take() {
            // Often only a consequence, so the first one stays above. It can also be what closes the app, much
            // later.
            let next = self.report(why, place);
            if report.text.len() < 5 * LONGEST {
                report.text += &format!("\n\nThen\n\n{}", next.text);
            }
            (report.at, report.during) = (next.at, next.during);
            self.write(&report);
            self.first = Some(report);
            return;
        }
        let mut report = self.report(why, place);
        if !self.has_window {
            report.title = "SleekTwin could not open".into();
            report.is_told = true;
        }
        self.write(&report);
        if !self.has_window
            && let Some(folder) = &self.folder
            && let Ok(file) = report.write_text(folder)
        {
            open(&file);
        }
        self.first = Some(report);
    }

    fn report(&self, why: &str, place: Option<String>) -> Report {
        let now = ZonedDateTime::now();
        let open = self.started.map_or(0, |time| time.elapsed().as_secs()) as usize;
        let open = match open {
            0..60 => several(open, "second"),
            60..3600 => several(open / 60, "minute"),
            _ => several(open / 3600, "hour"),
        };
        let during = match &self.during[..] {
            [] => None,
            works => Some(works.join(" and ")),
        };
        let mut text = format!(
            "SleekTwin {VERSION}\n{}\n{}, open for {open}\n",
            self.system,
            now.strftime("%Y-%m-%d %H:%M")
        );
        text.extend(during.iter().map(|works| format!("During {works}\n")));
        let user = env::home_dir().and_then(|home| Some(home.file_name()?.display().to_string()));
        let why: String = why.chars().take(LONGEST).collect();
        text += &format!("\n{}", without_name(&why, &user.unwrap_or_default()));
        text.extend(place.map(|place| format!("\n{place}")));
        Report {
            title: CLOSED.into(),
            at: now.timestamp().as_second(),
            during,
            text,
            is_told: false,
        }
    }

    fn write(&self, report: &Report) {
        // There is nobody left to say that it could not be written.
        if let Some(folder) = &self.folder {
            let _ = report.write(folder);
        }
    }
}

/// Without the window, which usually does it.
#[cfg(not(test))]
fn open(file: &Path) {
    let program = if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(file).spawn();
}

fn message(why: &(dyn Any + Send)) -> &str {
    let text = why.downcast_ref::<String>().map(String::as_str);
    text.or(why.downcast_ref::<&str>().copied())
        .unwrap_or("no message")
}

/// Where it failed: the same on every computer.
fn place(file: &str, line: u32) -> String {
    let file = file.replace('\\', "/");
    // For a component, the name of the folder of all of them says nothing.
    let component = file.split_once("/registry/src/");
    let component = component.and_then(|(_, file)| Some(file.split_once('/')?.1));
    format!("{}, line {line}", component.unwrap_or(&file))
}

/// The folder of a user often has the name of a person, and most paths go through it.
fn without_name(text: &str, user: &str) -> String {
    if user.is_empty() {
        return text.into();
    }
    let mut out = String::new();
    let mut from = 0;
    for (at, _) in text.match_indices(user) {
        let end = at + user.len();
        let is_whole = !text[end..].starts_with(char::is_alphanumeric);
        if text[..at].ends_with(['/', '\\']) && is_whole {
            out += &text[from..at];
            out += "[user]";
            from = end;
        }
    }
    out + &text[from..]
}

#[cfg(windows)]
fn system() -> String {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..OSVERSIONINFOW::default()
    };
    #[allow(unsafe_code)] // It only fills this structure, whose size it knows.
    let _ = unsafe { RtlGetVersion(&mut version) };
    let build = version.dwBuildNumber;
    // Windows 11 calls itself 10.
    let name = if build >= 22000 { 11 } else { 10 };
    format!("Windows {name} (build {build}), {}", env::consts::ARCH)
}

#[cfg(not(windows))]
fn system() -> String {
    let about = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let mut lines = about.lines();
    let name = lines.find_map(|line| line.strip_prefix("PRETTY_NAME="));
    let screen = match env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty()) {
        true => "Wayland",
        false => "X11",
    };
    let name = name.map_or("Linux", |name| name.trim_matches('"'));
    format!("{name}, {}, {screen}", env::consts::ARCH)
}

/// For the tests: nothing really fails there.
#[cfg(test)]
pub mod pretend {
    use std::cell::Cell;

    use super::*;

    thread_local! {
        static FAILS: Cell<bool> = const { Cell::new(false) };
    }

    /// The next work of this thread fails.
    pub fn fails() {
        FAILS.set(true);
    }

    pub fn fail_if_asked() {
        if FAILS.take() {
            panic!("on purpose");
        }
    }

    pub fn open(file: &Path) {
        fs::write(file.with_extension("opened"), "").unwrap();
    }

    /// The app has closed by itself.
    pub fn closed(folder: &Path) {
        let report = Report {
            title: CLOSED.into(),
            at: Timestamp::now().as_second(),
            during: Some("a scan".into()),
            text: "SleekTwin 0.0.0\non purpose".into(),
            is_told: false,
        };
        report.write(folder).unwrap();
    }
}

#[cfg(test)]
mod tests;
