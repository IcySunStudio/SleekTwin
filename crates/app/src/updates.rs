//! Whether there is a newer version. SleekTwin only asks GitHub for its number: the user downloads it from the page.

use std::path::Path;
use std::{fs, io};

use gpui_kit::*;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sleektwin_core::create_private;

use crate::about::VERSION;
use crate::crash;
use crate::window::MainWindow;

const FILE: &str = "last-version.json";
/// Between two questions, in seconds.
const DAY: i64 = 24 * 60 * 60;

type Version = [u64; 3];

/// What GitHub has answered.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Answer {
    /// In seconds.
    at: i64,
    /// None when nothing has been published.
    latest: Option<String>,
}

impl Answer {
    fn read(folder: &Path) -> Option<Answer> {
        serde_json::from_slice(&fs::read(folder.join(FILE)).ok()?).ok()
    }

    fn write(&self, folder: &Path) -> io::Result<()> {
        create_private(folder)?;
        fs::write(folder.join(FILE), serde_json::to_vec_pretty(self)?)
    }

    /// The clock of the computer can also go back.
    fn is_of_today(&self) -> bool {
        (0..DAY).contains(&(Timestamp::now().as_second() - self.at))
    }

    fn newer(&self) -> Option<Version> {
        let latest = version(self.latest.as_deref()?)?;
        (latest > version(VERSION)?).then_some(latest)
    }
}

/// Only full versions, such as `v1.2.3`.
fn version(text: &str) -> Option<Version> {
    let parts = text.strip_prefix('v').unwrap_or(text).split('.');
    let parts: Result<Vec<u64>, _> = parts.map(str::parse).collect();
    parts.ok()?.try_into().ok()
}

#[cfg(not(test))]
use github::ask;
#[cfg(test)]
use pretend::ask;

#[derive(Default)]
pub struct Updates {
    /// The user does not want to know. SleekTwin never connects to the internet then.
    pub is_off: bool,
    newer: Option<Version>,
    _asking: Option<Task<()>>,
}

impl Updates {
    pub fn new(is_off: bool) -> Updates {
        Updates {
            is_off,
            ..Updates::default()
        }
    }

    /// The number of the newer version, if there is one.
    pub fn newer(&self) -> Option<String> {
        self.newer
            .map(|parts| parts.map(|n| n.to_string()).join("."))
    }
}

impl MainWindow {
    /// When the app opens. It does not ask again before the next day.
    pub fn look_for_update(&mut self, cx: &mut Context<Self>) {
        if self.updates.is_off {
            return;
        }
        let folder = self.store.cache.clone();
        let known = folder.as_deref().and_then(Answer::read);
        self.updates.newer = known.as_ref().and_then(Answer::newer);
        if known.as_ref().is_some_and(Answer::is_of_today) {
            return;
        }
        let known = known.and_then(|answer| answer.latest);
        let work =
            cx.background_spawn(
                async move { crash::during("a look for a new version", || ask(known)) },
            );
        self.updates._asking = Some(cx.spawn(async move |this, cx| {
            // There is nothing to say without an answer. The next start asks again.
            let Ok(Some(latest)) = work.await else {
                return;
            };
            let at = Timestamp::now().as_second();
            let answer = Answer { at, latest };
            if let Some(folder) = folder {
                // If it cannot be written, the next start asks again too.
                let _ = answer.write(&folder);
            }
            this.update(cx, |this, cx| {
                this.updates.newer = answer.newer();
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn flip_updates(&mut self, cx: &mut Context<Self>) {
        self.updates = Updates::new(!self.updates.is_off);
        self.save(cx);
        self.look_for_update(cx);
        cx.notify();
    }
}

/// The only place that connects to the internet.
#[cfg(not(test))]
mod github {
    use std::sync::Arc;
    use std::time::Duration;

    use rustls::crypto::ring;
    use ureq::Agent;
    use ureq::tls::{RootCerts, TlsConfig};

    /// Leaves out the drafts and the trial versions.
    const LATEST: &str = "https://api.github.com/repos/IcySunStudio/SleekTwin/releases/latest";

    /// The latest version, if there is one. None without an answer, for example when the computer is offline.
    pub fn ask(known: Option<String>) -> Option<Option<String>> {
        // The certificates of the system: the ones that an app contains are too old after some years.
        #[allow(deprecated)]
        // Not made for secrets that have to last, but this is the number of a public version.
        let provider = ring::default_provider();
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(Arc::new(provider))
            .build();
        let agent: Agent = Agent::config_builder()
            .https_only(true)
            .timeout_global(Some(Duration::from_secs(15)))
            // GitHub wants a name. It does not get the version, nor the system.
            .user_agent("SleekTwin")
            .tls_config(tls)
            .build()
            .into();
        match agent.get(LATEST).call() {
            Ok(mut answer) => {
                let text = answer.body_mut().read_to_string().ok()?;
                let answer: serde_json::Value = serde_json::from_str(&text).ok()?;
                Some(Some(answer["tag_name"].as_str()?.to_string()))
            }
            // Nothing has been published.
            Err(ureq::Error::StatusCode(404)) => Some(None),
            // GitHub does not want to say it now: too many questions from the same network, for example.
            Err(ureq::Error::StatusCode(_)) => Some(known),
            Err(_) => None,
        }
    }
}

/// The tests never connect to the internet.
#[cfg(test)]
pub mod pretend {
    use std::cell::{Cell, RefCell};

    use super::*;

    thread_local! {
        static ANSWER: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
        static ASKED: Cell<usize> = const { Cell::new(0) };
    }

    /// The version that GitHub gives, or none when nothing has been published. Offline before that.
    pub fn publishes(version: Option<&str>) {
        ANSWER.set(Some(version.map(str::to_string)));
    }

    /// How many times GitHub was asked.
    pub fn asked() -> usize {
        ASKED.get()
    }

    pub fn ask(_: Option<String>) -> Option<Option<String>> {
        ASKED.set(ASKED.get() + 1);
        ANSWER.with_borrow(Option::clone)
    }

    /// Time goes by.
    pub fn a_day_later(folder: &Path) {
        let mut answer = Answer::read(folder).unwrap();
        answer.at -= DAY;
        answer.write(folder).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::{Answer, DAY, Timestamp, VERSION, version};

    #[test]
    fn only_a_newer_full_version_counts() {
        let newer = |latest: &str| {
            let latest = Some(latest.to_string());
            Answer { at: 0, latest }.newer()
        };
        let [major, minor, patch] = version(VERSION).unwrap();
        assert_eq!(
            newer(&format!("v{major}.{minor}.{}", patch + 1)),
            Some([major, minor, patch + 1])
        );
        // Numbers, not letters.
        assert_eq!(
            newer(&format!("{major}.{}.0", minor + 10)),
            Some([major, minor + 10, 0])
        );
        assert_eq!(newer(VERSION), None);
        for other in [
            "v0.0.9",
            "v99.0.0-beta",
            "v99.0",
            "v99.0.0.0",
            "nightly",
            "",
        ] {
            assert_eq!(newer(other), None, "{other}");
        }
        assert_eq!(
            Answer {
                at: 0,
                latest: None
            }
            .newer(),
            None
        );
    }

    #[test]
    fn an_answer_is_good_for_a_day() {
        let is_of_today = |ago: i64| {
            let at = Timestamp::now().as_second() - ago;
            Answer { at, latest: None }.is_of_today()
        };
        assert!(is_of_today(5) && is_of_today(DAY - 60));
        assert!(!is_of_today(DAY));
        // The clock was wrong when it was written.
        assert!(!is_of_today(-DAY));
    }
}
