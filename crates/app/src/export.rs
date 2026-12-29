//! The list on screen, as a CSV file for a spreadsheet.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use sleektwin_core::Status;

use crate::duplicates;
use crate::results::{Filter, Item, Results, View};
use crate::session::{Session, Side};
use crate::window::Mode;

/// What the user sees in the list. The folders of the tree have no line of their own.
#[derive(Clone)]
pub struct Shown {
    pub mode: Mode,
    pub view: View,
    pub duplicates: duplicates::View,
}

impl Shown {
    /// The name of the file, that the user can change.
    pub fn file_name(&self) -> &'static str {
        match (self.mode, self.view.filter) {
            (Mode::Duplicates, _) => "Duplicates.csv",
            (Mode::Missing, Filter::Missing) => "Missing files.csv",
            (Mode::Missing, _) => "SleekTwin.csv",
        }
    }
}

pub struct Table {
    pub rows: usize,
    text: String,
    separator: char,
    zone: TimeZone,
}

impl Table {
    /// The files of the list, in the same order.
    pub fn new(results: &Results, session: &Session, shown: &Shown, separator: char) -> Table {
        let mut table = Table {
            rows: 0,
            // Without this first character, Excel does not read the accents well.
            text: "\u{feff}".into(),
            separator,
            zone: TimeZone::system(),
        };
        match shown.mode {
            Mode::Missing => table.files(results, session, &shown.view),
            Mode::Duplicates => table.duplicates(results, session, shown),
        }
        table
    }

    fn files(&mut self, results: &Results, session: &Session, view: &View) {
        self.line(&[
            "Status",
            "Cleanup",
            "Size (bytes)",
            "Modified",
            "Reference",
            "Other copies",
            "Note",
        ]);
        let as_list = View {
            as_list: true,
            ..view.clone()
        };
        for row in results.rows(&as_list) {
            let Item::File(id) = row.item else {
                continue;
            };
            let file = results.file(id);
            let rule = results.rule_of(row.item);
            let (copy, others, note) = match (&file.status, rule) {
                (_, Some(rule)) => (None, None, rule),
                (Status::Safe(copies), _) => {
                    let (copy, others) = (copies.closest(), copies.count_others());
                    (Some(copy), Some(others), String::new())
                }
                (Status::Missing, _) => (None, None, String::new()),
                (Status::SameFile(path), _) => {
                    let path = session.shown(path);
                    let note = format!("This very file, through {}", path.display());
                    (None, None, note)
                }
                (Status::CantTell(doubt), _) => (None, None, doubt.to_string()),
                _ => (None, None, results.twin(row.item, session).note),
            };
            // Nothing is known of what is inside a folder of the system.
            let size = (!results.is_system(row.item)).then(|| file.size.to_string());
            self.line(&[
                &answer(results, row.item),
                &path(session, &file.path),
                &size.unwrap_or_default(),
                &self.date(file.modified),
                &copy.map(|copy| path(session, copy)).unwrap_or_default(),
                &others.map(|others| others.to_string()).unwrap_or_default(),
                &note,
            ]);
            self.rows += 1;
        }
    }

    /// One line for each copy. Those of the same content have the same number.
    fn duplicates(&mut self, results: &Results, session: &Session, shown: &Shown) {
        self.line(&[
            "Group",
            "Folder",
            "Path",
            "Size (bytes)",
            "Modified",
            "Status",
        ]);
        let (duplicates, ground) = (results.duplicates(), results.ground());
        let as_list = duplicates::View {
            as_list: true,
            ..shown.duplicates.clone()
        };
        let rows = results.duplicate_rows(&as_list, &shown.view.name);
        let sets = rows.into_iter().filter_map(|row| match row.item {
            Item::Set(set) => Some(set),
            _ => None,
        });
        for (group, set) in sets.enumerate() {
            let group = (group + 1).to_string();
            let size = duplicates.set(set).size.to_string();
            let ours = answer(results, Item::Set(set));
            let dates = duplicates.modified(set, ground);
            for ((side, copy, _), modified) in duplicates.copies(set, ground).zip(dates) {
                let answer = match side {
                    Side::Cleanup => &ours,
                    Side::Reference => "Always kept",
                };
                self.line(&[
                    &group,
                    side.name(),
                    &path(session, copy),
                    &size,
                    &self.date(modified),
                    answer,
                ]);
                self.rows += 1;
            }
        }
    }

    fn line(&mut self, cells: &[&str]) {
        for (i, cell) in cells.iter().enumerate() {
            if i > 0 {
                self.text.push(self.separator);
            }
            // LibreOffice cuts at all of these, whatever the separator is.
            match cell.contains([',', ';', '\t', '|', '"', '\n', '\r']) {
                true => {
                    self.text.push('"');
                    self.text.push_str(&cell.replace('"', "\"\""));
                    self.text.push('"');
                }
                false => self.text.push_str(cell),
            }
        }
        self.text.push_str("\r\n");
    }

    /// In the time zone of the computer, the way that every spreadsheet understands.
    fn date(&self, time: Option<SystemTime>) -> String {
        let time = time.and_then(|time| Timestamp::try_from(time).ok());
        let time = time.map(|time| time.to_zoned_datetime(self.zone.clone()));
        time.map(|time| time.strftime("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_default()
    }

    /// Returns where it is. The window that asks for a name already warns before replacing a file.
    pub fn save(&self, path: PathBuf) -> io::Result<PathBuf> {
        let (path, is_other) = match path.extension() {
            Some(_) => (path, false),
            None => (path.with_extension("csv"), true),
        };
        let mut options = OpenOptions::new();
        options.write(true);
        match is_other {
            // The user did not see this name, so there was no warning.
            true => options.create_new(true),
            false => options.create(true).truncate(true),
        };
        options.open(&path)?.write_all(self.text.as_bytes())?;
        Ok(path)
    }
}

/// The same words as on screen, without the sign before them.
fn answer(results: &Results, item: Item) -> String {
    let (_, answer) = results.answer(item);
    answer.trim_start_matches(['✓', '!', '?', ' ']).into()
}

fn path(session: &Session, real: &Path) -> String {
    session.shown(real).display().to_string()
}

/// What is between two columns. Where a comma is for the decimals, such as in French, Excel only opens a
/// file well with a semicolon.
#[cfg(windows)]
pub fn separator() -> char {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SLIST};
    use windows::core::PCWSTR;

    let mut text = [0_u16; 8];
    #[allow(unsafe_code)]
    // No name is for the settings of the user, and Windows gets the size of the text.
    let length = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SLIST, Some(&mut text)) };
    let first = char::from_u32(text[0].into()).filter(|_| length > 0);
    first
        .filter(|c| [',', ';', '\t', '|'].contains(c))
        .unwrap_or(',')
}

/// What is between two columns. Linux only gives the language, and spreadsheets there also recognize the
/// other one.
#[cfg(not(windows))]
pub fn separator() -> char {
    let names = ["LC_ALL", "LC_NUMERIC", "LANG"].into_iter();
    let mut values = names.filter_map(|name| std::env::var(name).ok());
    separator_of(&values.find(|value| !value.is_empty()).unwrap_or_default())
}

#[cfg(not(windows))]
fn separator_of(locale: &str) -> char {
    let language = locale.split(['_', '.', '@']).next().unwrap_or_default();
    match language {
        "" | "C" | "POSIX" | "en" | "he" | "hi" | "ja" | "ko" | "th" | "zh" => ',',
        _ => ';',
    }
}

#[cfg(test)]
mod tests;
