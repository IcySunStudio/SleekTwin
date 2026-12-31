//! Rules for the files that should not be checked.
//!
//! An ignored file counts nowhere: it is not missing in Cleanup, and it is not a copy in Reference.

use std::path::{MAIN_SEPARATOR, MAIN_SEPARATOR_STR, Path, PathBuf};
use std::str::Chars;

use crate::display_path;
use crate::own_trash::OWN_TRASH;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    text: String,
    /// The names of the path, from the outside in. `*` and `?` are accepted.
    names: Vec<String>,
    /// Only this very path. Otherwise, any path that ends with these names.
    exact: bool,
    /// `*` and `?` are ordinary characters, as Linux allows in a name.
    literal: bool,
    origin: Origin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    /// Typed or chosen.
    User,
    /// Made by this system, so it has no content to lose.
    Leftover(&'static str),
    /// A folder of the system or of the programs.
    System,
}

impl Rule {
    /// Reads a rule typed by the user, or says why it is refused.
    pub fn new(text: &str) -> Result<Rule, String> {
        let text = text.trim();
        let is_separator = |c| matches!(c, '/' | '\\');
        let names: Vec<String> = text
            .split(is_separator)
            .filter(|name| !name.is_empty())
            .map(String::from)
            .collect();
        if names.iter().any(|name| name == "." || name == "..") {
            return Err("write the full path, without . or ..".into());
        }

        // How many names only say which drive it is.
        let drive = if !cfg!(windows) {
            0
        } else if text.starts_with(r"\\") || text.starts_with("//") {
            2
        } else {
            usize::from(names.first().is_some_and(|name| name.ends_with(':')))
        };
        let from_the_top = text.starts_with(is_separator);
        if cfg!(windows) && from_the_top && drive == 0 {
            return Err(r"start with the drive, such as E:\Old".into());
        }
        if names.iter().skip(drive).all(|name| is_any_name(name)) {
            return Err("this would ignore everything".into());
        }
        Ok(Rule {
            text: text.to_string(),
            names,
            exact: from_the_top || drive > 0,
            literal: false,
            origin: Origin::User,
        })
    }

    /// Only this file, or this folder and what is inside. The path must be the real one.
    pub fn path(path: &Path) -> Rule {
        Rule {
            text: display_path(path),
            names: names(path),
            exact: true,
            literal: true,
            origin: Origin::User,
        }
    }

    /// The files that systems leave in folders by themselves.
    pub fn leftovers() -> Vec<Rule> {
        let rule = |name: &str, system| Rule {
            text: name.to_string(),
            names: vec![name.to_string()],
            exact: false,
            literal: false,
            origin: Origin::Leftover(system),
        };
        vec![
            rule("Thumbs.db", "Windows"),
            rule("desktop.ini", "Windows"),
            rule(".DS_Store", "macOS"),
        ]
    }

    /// The folders of the system and of the programs, as they are on this computer. They are not even
    /// listed. A copy there does not count: an update, or removing the program, would delete it.
    pub fn system() -> Vec<Rule> {
        let system = |rule: Rule| Rule {
            origin: Origin::System,
            ..rule
        };
        let mut rules: Vec<Rule> = Vec::new();
        for path in system_folders() {
            let rule = system(Rule::path(&path));
            // A whole drive is never one of them, whatever the system says.
            if path.parent().is_some() && !rules.contains(&rule) {
                rules.push(rule);
            }
        }
        // On every drive.
        rules.extend(
            DRIVE_FOLDERS
                .iter()
                .flat_map(|name| Rule::new(name))
                .map(system),
        );
        rules
    }

    /// As the user typed it.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The system that made these files, when the rule was not added by the user.
    pub fn made_by(&self) -> Option<&'static str> {
        match self.origin {
            Origin::Leftover(system) => Some(system),
            _ => None,
        }
    }

    /// Whether it is about one place only.
    pub fn is_exact(&self) -> bool {
        self.exact
    }

    pub fn is_system(&self) -> bool {
        self.origin == Origin::System
    }

    /// Whether it leaves out this file, when this folder around it is listed. The paths must be the real
    /// ones, and the rule [`Rule::resolved`].
    pub fn covers(&self, file: &Path, listed: &Path) -> bool {
        let mut between = file.ancestors().take_while(|path| *path != listed);
        between.next().is_some_and(|file| self.matches(file, true))
            || between.any(|folder| self.matches(folder, false))
    }

    /// The same rule with the real path, for example when a network drive has a letter.
    pub fn resolved(&self) -> Rule {
        let mut rule = self.clone();
        if self.exact && !self.literal {
            // A pattern is not a real path, only what comes before it is.
            let is_pattern = |name: &String| name.contains(['*', '?']);
            let fixed = self.names.iter().take_while(|n| !is_pattern(n)).count();
            let start = match self.text.starts_with(['/', '\\']) {
                true if cfg!(windows) => r"\\",
                true => "/",
                false => "",
            };
            let mut path = start.to_string() + &self.names[..fixed].join(MAIN_SEPARATOR_STR);
            if path.ends_with(':') {
                path.push(MAIN_SEPARATOR); // `E:` alone is the current folder of that drive.
            }
            if let Ok(real) = Path::new(&path).canonicalize() {
                rule.names.splice(..fixed, names(&real));
            }
        }
        rule
    }

    /// Only this very path. What is inside a folder is left out with it.
    pub fn matches(&self, path: &Path, is_file: bool) -> bool {
        let is_leftover = self.made_by().is_some();
        if (is_leftover && !is_file) || (self.is_system() && is_file) {
            return false;
        }
        if let [pattern] = &self.names[..]
            && !self.exact
        {
            let name = path.file_name().unwrap_or_default();
            return fits(pattern, &name.to_string_lossy(), self.any_case());
        }
        // Almost always enough to say no, without cutting the whole path into names.
        let name = path.file_name();
        if name.is_some_and(|name| !self.may_match(&name.to_string_lossy())) {
            return false;
        }
        let names = names(path);
        let Some(before) = names.len().checked_sub(self.names.len()) else {
            return false;
        };
        let mut pairs = self.names.iter().zip(&names[before..]);
        if self.literal {
            return before == 0 && pairs.all(|(a, b)| a == b);
        }
        let any_case = self.any_case();
        (before == 0 || !self.exact) && pairs.all(|(pattern, name)| fits(pattern, name, any_case))
    }

    /// Whether it could leave out a file or a folder with this name, depending on what is around it.
    pub fn may_match(&self, name: &str) -> bool {
        self.names.last().is_some_and(|last| match self.literal {
            true => last == name,
            false => fits(last, name, self.any_case()),
        })
    }

    /// Leftovers come from Windows and macOS, where the case does not matter.
    fn any_case(&self) -> bool {
        cfg!(windows) || self.made_by().is_some()
    }
}

/// The one that only the system can read, the recycle bin, and what takes its place on a drive that has none.
const DRIVE_FOLDERS: [&str; 3] = match cfg!(windows) {
    true => ["System Volume Information", "$RECYCLE.BIN", OWN_TRASH],
    false => ["lost+found", ".Trash-*", OWN_TRASH],
};

/// They are not always in `C:`.
#[cfg(windows)]
fn system_folders() -> Vec<PathBuf> {
    let folder = |name: &str| Some(PathBuf::from(std::env::var_os(name)?));
    let mut folders: Vec<PathBuf> = [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ]
    .iter()
    .filter_map(|name| folder(name))
    .collect();
    // `C:\Users\You\AppData`, from `C:\Users\You\AppData\Local`.
    let around = folder("LOCALAPPDATA").and_then(|local| Some(local.parent()?.to_path_buf()));
    let is_data = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default();
        name.eq_ignore_ascii_case("AppData")
    };
    folders.extend(around.filter(is_data));
    folders.retain(|path| path.is_absolute());
    let real = |path: PathBuf| path.canonicalize().unwrap_or(path);
    folders.into_iter().map(real).collect()
}

/// Some of them are links to others, and stay so: a link is found by its own path.
#[cfg(unix)]
fn system_folders() -> Vec<PathBuf> {
    let names = [
        "usr", "etc", "var", "opt", "snap", "boot", "dev", "proc", "run", "sys", "bin", "sbin",
        "lib", "lib32", "lib64", "libx32",
    ];
    let folders = names.iter().map(|name| Path::new("/").join(name));
    folders
        .filter(|path| path.symlink_metadata().is_ok())
        .collect()
}

fn names(path: &Path) -> Vec<String> {
    let path = display_path(path);
    let names = path.split(MAIN_SEPARATOR).filter(|name| !name.is_empty());
    names.map(String::from).collect()
}

/// `*` and `*.*`, but not `.*`, which only means the hidden files.
fn is_any_name(pattern: &str) -> bool {
    !pattern.starts_with('.') && pattern.chars().all(|c| matches!(c, '*' | '?' | '.'))
}

/// `*` stands for any number of characters, and `?` for exactly one.
fn fits(pattern: &str, name: &str, any_case: bool) -> bool {
    let same = |a: char, b: char| a == b || (any_case && a.to_lowercase().eq(b.to_lowercase()));
    let (mut pattern, mut name) = (pattern.chars(), name.chars());
    // What follows the last `*`, and where it was tried last.
    let mut star: Option<(Chars, Chars)> = None;
    loop {
        match (pattern.clone().next(), name.clone().next()) {
            (None, None) => return true,
            (Some('*'), _) => {
                pattern.next();
                star = Some((pattern.clone(), name.clone()));
            }
            (Some(a), Some(b)) if a == '?' || same(a, b) => {
                pattern.next();
                name.next();
            }
            _ => {
                // Let the last `*` take one more character.
                let Some((after, from)) = &mut star else {
                    return false;
                };
                if from.next().is_none() {
                    return false;
                }
                (pattern, name) = (after.clone(), from.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ignores(rule: &str, path: &str) -> bool {
        let path = path.replace('/', MAIN_SEPARATOR_STR);
        Rule::new(rule).unwrap().matches(Path::new(&path), true)
    }

    #[test]
    fn patterns() {
        for (pattern, name) in [
            ("*.tmp", "a.tmp"),
            ("*.tmp", ".tmp"),
            ("*.tmp", "a.tmp.tmp"),
            ("IMG_????.jpg", "IMG_0001.jpg"),
            ("*a*b*", "xaxxbx"),
            ("été*", "été 2024"),
            (".*", ".git"),
        ] {
            assert!(fits(pattern, name, false), "{pattern} {name}");
        }
        for (pattern, name) in [
            ("*.tmp", "a.tmp.jpg"),
            ("*.tmp", "tmp"),
            ("IMG_????.jpg", "IMG_001.jpg"),
            ("*a*b*", "xbxa"),
            ("cache", "cache2"),
            ("cache", "my cache"),
        ] {
            assert!(!fits(pattern, name, false), "{pattern} {name}");
        }
        assert!(fits("THUMBS.db", "Thumbs.DB", true));
        assert!(!fits("THUMBS.db", "Thumbs.DB", false));
    }

    #[test]
    fn a_name_or_the_end_of_a_path_matches_anywhere() {
        assert!(ignores("node_modules", "/home/me/app/node_modules"));
        assert!(ignores("node_modules/", "/home/me/app/node_modules"));
        assert!(!ignores("node_modules", "/home/me/node_modules/app"));
        for rule in ["photos/export", r"photos\export", "photos/ex*"] {
            assert!(ignores(rule, "/home/me/photos/export"), "{rule}");
            assert!(!ignores(rule, "/home/me/photos/2024/export"), "{rule}");
            assert!(!ignores(rule, "/home/me/my photos/export"), "{rule}");
        }
        assert_eq!(ignores("CACHE", "/home/me/cache"), cfg!(windows));
    }

    #[test]
    fn a_full_path_matches_only_there() {
        let (rule, there, elsewhere) = match cfg!(windows) {
            true => (r"E:\Old", r"\\?\E:\Old", r"\\?\D:\E\Old"),
            false => ("/mnt/old", "/mnt/old", "/home/mnt/old"),
        };
        assert!(ignores(rule, there));
        assert!(!ignores(rule, elsewhere));
        if cfg!(windows) {
            assert!(ignores("//nas/photos/old", r"\\?\UNC\nas\photos\old"));
            assert!(!ignores(r"\\nas\photos\old", r"\\?\E:\nas\photos\old"));
        }
    }

    #[test]
    fn a_path_from_the_window_is_not_a_pattern() {
        let (there, other) = match cfg!(windows) {
            true => (r"\\?\E:\Old\[a] 1", r"\\?\E:\Old\[a] 12"),
            false => ("/mnt/what?/*", "/mnt/what1/any"),
        };
        let rule = Rule::path(Path::new(there));
        assert!(
            rule.matches(Path::new(there), true) && rule.resolved().matches(Path::new(there), true)
        );
        assert!(!rule.matches(Path::new(other), true));
    }

    #[test]
    fn leftovers_are_files_with_any_case() {
        let rules = Rule::leftovers();
        let ignored =
            |name: &str, is_file| rules.iter().any(|r| r.matches(Path::new(name), is_file));
        assert!(ignored("Thumbs.db", true) && ignored("photos/Desktop.ini", true));
        assert!(!ignored("my Thumbs.db", true) && !ignored("Thumbs.db.jpg", true));
        assert!(!ignored("Thumbs.db", false), "a folder can hold anything");
    }

    #[test]
    fn system_folders_come_from_this_computer() {
        let rules = Rule::system();
        let ignored = |path: &Path, is_file| rules.iter().any(|r| r.matches(path, is_file));
        let (system, same_name) = match cfg!(windows) {
            true => (
                PathBuf::from(std::env::var_os("SystemRoot").unwrap()),
                r"X:\Old computer\Windows",
            ),
            false => ("/usr".into(), "/media/old computer/usr"),
        };
        assert!(ignored(&system, false) && !ignored(&system, true));
        // The folder is left out, not what the user chooses inside it.
        assert!(!ignored(&system.join("fonts"), false));
        assert!(!ignored(Path::new(same_name), false), "it is only a backup");
        let drive = if cfg!(windows) { r"E:\" } else { "/media/usb" };
        for name in DRIVE_FOLDERS {
            assert!(ignored(
                &Path::new(drive).join(name.replace('*', "1000")),
                false
            ));
        }
        for rule in &rules {
            assert!(rule.is_system() && rule.made_by().is_none());
            assert!(!rule.names.is_empty() && rule.names != ["C:"], "{rule:?}");
        }
    }

    #[test]
    fn a_rule_covers_what_is_inside_a_folder() {
        let covers = |rule: &str, file: &str| {
            let path = |text: &str| PathBuf::from(text.replace('/', MAIN_SEPARATOR_STR));
            let rule = Rule::new(rule).unwrap();
            rule.covers(&path(file), &path("/home/me/cache"))
        };
        assert!(covers("old", "/home/me/cache/old/2024/a.jpg"));
        assert!(covers("*.tmp", "/home/me/cache/a.tmp"));
        assert!(!covers("old", "/home/me/cache/older/a.jpg"));
        // The chosen folder is always listed.
        assert!(!covers("cache", "/home/me/cache/a.jpg"));
        assert!(!covers("me", "/home/me/cache/a.jpg"));
    }

    #[test]
    fn rules_that_are_refused() {
        for rule in [
            "",
            "  ",
            "*",
            "*.*",
            "/",
            r"\",
            "*/*",
            "/*",
            "./photos",
            "../photos",
        ] {
            assert!(Rule::new(rule).is_err(), "{rule}");
        }
        for rule in ["*.tmp", ".*", "photos/*", "*/cache", ".hidden"] {
            assert!(Rule::new(rule).is_ok(), "{rule}");
        }
        for rule in ["E:", r"E:\", r"E:\*", r"\\nas\photos", "/old"] {
            assert_eq!(Rule::new(rule).is_err(), cfg!(windows), "{rule}");
        }
    }
}
