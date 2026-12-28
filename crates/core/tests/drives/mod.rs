//! Other drives than the one of the system, for the tests on Windows.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `C:\folder` seen through the network, as `\\localhost\C$\folder`.
pub fn through_the_network(path: &Path) -> PathBuf {
    let path = path.display().to_string();
    PathBuf::from(format!(r"\\localhost\{}${}", &path[..1], &path[2..]))
}

/// A small virtual disk, formatted like a memory card or a USB stick.
pub struct Card(PathBuf);

impl Card {
    pub fn new(file: PathBuf, format: &str, letter: char) -> Card {
        let card = Card(file);
        let (done, text) = card.diskpart(&format!(
            "create vdisk file=\"{}\" maximum=64\nselect vdisk file=\"{0}\"\nattach vdisk\n\
             create partition primary\nformat fs={format} quick\nassign letter={letter}\n",
            card.0.display()
        ));
        assert!(done, "{text}");
        card
    }

    /// Whether it worked, and what it said.
    fn diskpart(&self, commands: &str) -> (bool, String) {
        let script = self.0.with_extension("txt");
        fs::write(&script, commands).unwrap();
        let done = Command::new("diskpart").arg("/s").arg(&script).output();
        let done = done.unwrap();
        let text = String::from_utf8_lossy(&done.stdout).into_owned();
        (done.status.success(), text)
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        let file = self.0.display();
        // A panic here would hide why a test failed.
        let _ = self.diskpart(&format!("select vdisk file=\"{file}\"\ndetach vdisk\n"));
    }
}
