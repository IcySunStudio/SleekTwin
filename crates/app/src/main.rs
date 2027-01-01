// No console window behind the app on Windows. Debug builds keep it, for error messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about;
mod colors;
mod copy;
mod crash;
mod delete;
mod duplicates;
mod export;
mod kind;
mod panels;
mod preview;
#[cfg(target_os = "linux")]
mod processor;
mod report;
mod results;
mod rules;
mod session;
mod store;
mod synced;
mod thumbnail;
mod time_left;
mod trash;
mod updates;
mod views;
mod window;

#[cfg(test)]
mod tests;

/// A new folder for a test. On Windows, the usual place is in a folder of the system, where nothing can be
/// deleted.
#[cfg(test)]
fn test_folder() -> tempfile::TempDir {
    if !cfg!(windows) {
        return tempfile::tempdir().unwrap();
    }
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    std::fs::create_dir_all(&target).unwrap();
    tempfile::tempdir_in(target).unwrap()
}

fn main() {
    crash::watch(sleektwin_core::cache_folder());
    gpui_kit::application()
        .with_assets(colors::Icons)
        .run(|cx| {
            gpui_kit::init(cx);
            window::open(cx);
        });
    crash::end();
}
