//! The window about the app: its version, its pages, and the licenses of what it is made with.

use std::{fs, io};

use gpui_kit::*;
use sleektwin_core::create_private;

use crate::crash::PAGE;
use crate::window::{MainWindow, Offer};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Made by `build.rs`, from the components of this very build.
const LICENSES: &str = include_str!(concat!(env!("OUT_DIR"), "/licenses.txt"));
const PROJECT: &str = env!("CARGO_PKG_REPOSITORY");

/// What the window can open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Versions,
    Problem,
    Licenses,
}

impl MainWindow {
    pub fn open_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_about = true;
        self.reported.is_open = false;
        // The shortcuts of the window wait, even when the user was typing.
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub fn close_about(&mut self, cx: &mut Context<Self>) {
        self.is_about = false;
        cx.notify();
    }

    pub fn open_page(&mut self, page: Page, cx: &mut Context<Self>) {
        match page {
            Page::Versions => cx.open_url(&format!("{PROJECT}/releases")),
            Page::Problem => cx.open_url(PAGE),
            Page::Licenses => {
                if let Err(error) = self.open_licenses(cx) {
                    let text = format!("The licenses could not be opened: {error}");
                    self.is_about = false;
                    self.show_toast(text, Offer::Nothing, true, cx);
                }
            }
        }
    }

    /// They are part of the app, but another program shows such a long text better.
    fn open_licenses(&self, cx: &mut Context<Self>) -> io::Result<()> {
        let folder = self.store.cache.clone();
        let folder = folder.ok_or_else(|| io::Error::other("the home folder is not known"))?;
        create_private(&folder)?;
        let file = folder.join("SleekTwin licenses.txt");
        // Each time, because it could be the one of another version.
        fs::write(&file, LICENSES)?;
        cx.open_with_system(&file);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::LICENSES;

    #[test]
    fn the_licenses_are_all_there() {
        let (start, list) = LICENSES.split_once("of many others").unwrap();
        assert!(start.contains("IcySun Studio"));
        let (list, texts) = list.split_once("\n====").unwrap();
        for name in [
            "gpui ",
            "blake3 ",
            "clap ",
            "rusqlite ",
            "Rust standard library",
        ] {
            assert!(list.contains(&format!("\n{name}")), "{name}");
        }
        // The icons come inside another component.
        assert!(texts.contains("Lucide") && texts.contains("GNU GENERAL PUBLIC LICENSE"));
        // Every number of the list leads to a text.
        let lines = list.lines().filter(|line| line.ends_with(']'));
        let mut count = 0;
        for line in lines {
            let (_, places) = line.split_once(" [").unwrap();
            for place in places.trim_end_matches(']').split("] [") {
                assert!(texts.contains(&format!("\n[{place}] ")), "{line}");
            }
            count += 1;
        }
        assert!(count > 100, "{count}");
        assert!(!LICENSES.contains("<authors>"));
    }
}
