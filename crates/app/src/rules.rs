//! The window for what is always ignored: what it knows, and what can be done in it.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use sleektwin_core::Rule;
use sleektwin_core::text::files;

use crate::results::{Item, Late, Results};
use crate::session::Always;
use crate::window::MainWindow;

pub struct Rules {
    pub text: Entity<InputState>,
    pub draft: Draft,
    /// The files of Cleanup that each rule of the user leaves out, in the same order. Nothing without
    /// results.
    pub counts: Option<Vec<usize>>,
    /// The folders of the system, as text.
    pub system: Vec<String>,
    _typing: Subscription,
}

/// What the text would do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Draft {
    #[default]
    Empty,
    /// It cannot be a rule, and why.
    Refused(String),
    /// What it means, then what it does here.
    Ready(String),
}

impl MainWindow {
    /// With something to add, but not added yet: the user sees first what it does.
    pub fn open_rules(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let end = text.len();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Name, ending or path")
                .default_value(text)
        });
        input.update(cx, |input, cx| {
            input.set_selected_range(end..end, cx);
            input.focus(window, cx);
        });
        let typing = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Change => this.read_draft(cx),
            InputEvent::PressEnter { .. } => this.add_rule(window, cx),
            _ => {}
        });
        self.rules = Some(Rules {
            text: input,
            draft: Draft::default(),
            counts: None,
            system: Rule::system().iter().map(|r| r.text().into()).collect(),
            _typing: typing,
        });
        self.count_rules();
        if let Some(results) = &self.results {
            results.names_away(); // So that the first letter is not slower than the others.
        }
        self.read_draft(cx);
    }

    pub fn close_rules(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rules = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn read_draft(&mut self, cx: &mut Context<Self>) {
        let Some(rules) = &mut self.rules else {
            return;
        };
        let text = rules.text.read(cx).value();
        rules.draft = match Rule::new(&text) {
            _ if text.trim().is_empty() => Draft::Empty,
            Ok(rule) => {
                let results = self.results.as_ref();
                let mut now = self.session.clone();
                now.always.add(text.trim().to_string());
                let late = results.and_then(|results| results.needs_check(&now));
                let is_late = late.is_some() || (results.is_none() && now != self.session);
                let count = results.map(|results| results.count_covered(&rule));
                let ignores = match count {
                    None => String::new(),
                    // It would be strange to say so, and then what it does.
                    Some(0) if late == Some(Late::Copies) => String::new(),
                    Some(0) => " None in Cleanup.".into(),
                    Some(count) => format!(" Ignores {} in Cleanup.", files(count)),
                };
                // The user should know before losing the results.
                let then = match late {
                    _ if self.scan.is_some() && is_late => " Adding it stops the scan.",
                    Some(Late::Copies) if count == Some(0) => {
                        " It leaves out copies in Reference, so a new scan is needed."
                    }
                    Some(Late::Copies) => {
                        " It also leaves out copies in Reference, so a new scan is needed."
                    }
                    Some(_) => " A new scan is needed.",
                    None => "",
                };
                Draft::Ready(format!("{}.{ignores}{then}", meaning(&rule)))
            }
            Err(why) => Draft::Refused(why),
        };
        cx.notify();
    }

    /// Finds again what the rules do, after a change or a scan.
    pub fn count_rules(&mut self) {
        let Some(rules) = &mut self.rules else {
            return;
        };
        rules.counts = self.results.as_ref().map(|results| {
            let added = self.session.always.added.iter();
            let count = |rule: Rule| results.count_covered(&rule);
            added.map(|text| Rule::new(text).map_or(0, count)).collect()
        });
    }

    pub fn add_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rules) = &self.rules else {
            return;
        };
        let input = rules.text.clone();
        let text = input.read(cx).value().trim().to_string();
        if Rule::new(&text).is_err() {
            return;
        }
        input.update(cx, |input, cx| input.set_value("", window, cx));
        self.change_rules(cx, |always| always.add(text));
        self.read_draft(cx);
    }

    pub fn remove_rule(&mut self, text: &str, cx: &mut Context<Self>) {
        self.change_rules(cx, |always| always.added.retain(|added| added != text));
    }

    pub fn change_rules(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Always)) {
        let said = "“Always ignored” was changed";
        self.change(cx, said, None, |session| edit(&mut session.always));
        self.count_rules();
        self.read_draft(cx);
    }

    /// The rule of the user that always ignores this item.
    pub fn rule_of(&self, item: Item) -> Option<String> {
        let rule = self.results.as_ref()?.rule_of(item)?;
        let is_known = self.session.always.added.contains(&rule);
        is_known.then_some(rule)
    }

    /// How much was left out by the scan, in a few words.
    pub fn ignored_note(&self, results: &Results, with_hidden: bool) -> Option<String> {
        let (totals, report) = (results.totals(), results.report());
        let mut count = totals.ignored + totals.leftovers;
        if with_hidden && report.skips_hidden {
            count += report.hidden_files;
        }
        let folders = match report.system_folders {
            1 => "1 system folder".to_string(),
            n => format!("{n} system folders"),
        };
        match (count, report.system_folders) {
            (0, 0) => None,
            (0, _) => Some(format!("{folders} in this scan")),
            (_, 0) => Some(format!("{} in this scan", files(count))),
            _ => Some(format!("{} and {folders} in this scan", files(count))),
        }
    }
}

/// In words, for those who do not write rules every day.
pub fn meaning(rule: &Rule) -> String {
    let text = rule.text();
    let ending = text.strip_prefix('*').unwrap_or_default();
    if rule.is_exact() {
        "Only this folder or file".into()
    } else if text.contains(['/', '\\']) {
        format!("Every path that ends with {text}")
    } else if !text.contains(['*', '?']) {
        format!("Every file or folder named “{text}”")
    } else if !ending.is_empty() && !ending.contains(['*', '?']) {
        format!("Every name that ends with {ending}")
    } else {
        "Every name like this one, where * stands for any text".into()
    }
}
