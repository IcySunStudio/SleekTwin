//! The folders of the app. It writes nowhere else.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

/// Where the cache is kept, unless the user chooses otherwise.
pub fn cache_folder() -> Option<PathBuf> {
    folder("LOCALAPPDATA", "XDG_CACHE_HOME", ".cache")
}

/// The settings, and the last folders used.
pub fn settings_folder() -> Option<PathBuf> {
    folder("APPDATA", "XDG_CONFIG_HOME", ".config")
}

fn folder(windows: &str, linux: &str, usual: &str) -> Option<PathBuf> {
    if cfg!(windows) {
        return Some(PathBuf::from(env::var_os(windows)?).join("SleekTwin"));
    }
    let chosen = env::var_os(linux).map(PathBuf::from);
    let folder = match chosen.filter(|folder| folder.is_absolute()) {
        Some(folder) => folder,
        None => env::home_dir()?.join(usual),
    };
    Some(folder.join("sleektwin"))
}

/// Both list the names of personal files, so other users of the computer cannot open them.
pub fn create_private(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(folder)
}
