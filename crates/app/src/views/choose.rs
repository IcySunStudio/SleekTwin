//! The menu that chooses which copies go, for many files at once.

use std::path::PathBuf;

use gpui_kit::component::Disableable;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sleektwin_core::text::files;

use super::button;
use crate::colors::Colors;
use crate::results::{Keep, ToChoose};
use crate::session::{Session, Side, name};
use crate::window::MainWindow;

/// What the menu says.
#[derive(Debug, PartialEq, Eq)]
pub struct Choices {
    /// When a filter is on.
    pub scope: Option<String>,
    pub ask: &'static str,
    pub lines: Vec<Line>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    pub label: String,
    pub note: Option<String>,
    pub keep: Keep,
}

impl Line {
    fn new(label: impl Into<String>, keep: Keep) -> Line {
        Line {
            label: label.into(),
            note: None,
            keep,
        }
    }
}

impl Choices {
    pub fn new(there: &ToChoose, is_filtered: bool, session: &Session) -> Choices {
        let mut lines = Vec::new();
        let ask = match (there.has_reference, there.has_only_cleanup) {
            (true, true) => "The copy in Reference always stays. When there is none, keep:",
            (false, true) => "For each file, keep:",
            (true, false) => "The copy in Reference always stays.",
            (false, false) if there.is_waiting => "These files are not read in full yet.",
            (false, false) => "Nothing can go here.",
        };
        if there.has_reference && !there.has_only_cleanup {
            lines.push(Line::new("Select the copies in Cleanup", Keep::All));
        }
        if there.has_only_cleanup {
            if there.has_reference {
                lines.push(Line {
                    note: Some("Nothing is selected for these files".into()),
                    ..Line::new("All the copies", Keep::All)
                });
            }
            // With only one folder, all the copies are there.
            if there.folders.len() > 1 {
                lines.extend(folders(&there.folders, session));
            }
            lines.push(Line::new("The oldest copy", Keep::Oldest));
            lines.push(Line::new(
                "The copy with the shortest path",
                Keep::ShortestPath,
            ));
        }
        Choices {
            scope: is_filtered.then(|| match there.files {
                1 => "Only for the file of the filter.".into(),
                n => format!("Only for the {} of the filter.", files(n)),
            }),
            ask,
            lines,
        }
    }
}

fn folders(folders: &[PathBuf], session: &Session) -> Vec<Line> {
    let known = session.folders(Side::Cleanup).iter();
    let known: Vec<_> = known.filter(|f| folders.contains(&f.real)).collect();
    let line = |i: usize| {
        let folder = known[i];
        let others = known.iter().enumerate().filter(|(j, _)| *j != i);
        let is_alone = others
            .into_iter()
            .all(|(_, other)| other.name() != folder.name());
        Line {
            // Two phones can have a folder of the same name.
            note: (!is_alone).then(|| folder.shown.display().to_string()),
            ..Line::new(
                format!("The copy in {}", name(&folder.shown)),
                Keep::In(folder.real.clone()),
            )
        }
    };
    (0..known.len()).map(line).collect()
}

impl MainWindow {
    pub fn choices(&self) -> Option<Choices> {
        let results = self.results.as_ref()?;
        let there = results.to_choose(&self.duplicates, &self.view.name);
        let is_filtered = self.duplicates.kind.is_some() || !self.view.name.trim().is_empty();
        Some(Choices::new(&there, is_filtered, &self.session))
    }

    pub fn choose(&mut self, keep: &Keep, cx: &mut Context<Self>) {
        if !self.can_delete() || self.is_busy() {
            return;
        }
        if let Some(results) = &mut self.results {
            results.choose(keep, &self.duplicates, &self.view.name);
            self.count_ticks();
            cx.notify();
        }
    }

    pub fn choose_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let window = cx.entity();
        button("choose", "Select automatically…")
            .outline()
            .h(px(32.))
            .px(px(14.))
            .disabled(!self.can_delete() || self.rows.is_empty())
            .when(!self.can_delete(), |this| this.tooltip("After the scan"))
            .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, cx| {
                let Some(choices) = window.read(cx).choices() else {
                    return menu;
                };
                let (scope, ask) = (choices.scope, choices.ask);
                let title = PopupMenuItem::element(move |_, cx| {
                    let colors = Colors::of(cx);
                    div()
                        .py(px(6.))
                        .w(px(300.))
                        .line_height(px(18.))
                        .text_color(colors.muted)
                        .child(
                            div()
                                .mb(px(3.))
                                .text_size(px(15.))
                                .line_height(px(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.ink)
                                .child("Keep one copy, select the others"),
                        )
                        .children(
                            scope
                                .clone()
                                .map(|scope| div().text_color(colors.orange_ink).child(scope)),
                        )
                        .child(ask)
                });
                let mut menu = menu.item(title.disabled(true).accessibility_label(ask));
                for Line { label, note, keep } in choices.lines {
                    let window = window.clone();
                    let text = label.clone();
                    let entry = PopupMenuItem::element(move |_, cx| {
                        let colors = Colors::of(cx);
                        div()
                            .pl(px(12.))
                            .py(px(4.))
                            .line_height(px(18.))
                            .child(label.clone())
                            .children(note.clone().map(|note| {
                                div()
                                    .text_size(px(12.))
                                    .text_color(colors.muted)
                                    .child(note)
                            }))
                    });
                    menu = menu.item(entry.accessibility_label(text).on_click(move |_, _, cx| {
                        window.update(cx, |this, cx| this.choose(&keep, cx));
                    }));
                }
                menu
            })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Choices, Keep, ToChoose};
    use crate::session::{How, Place, Session, Side};

    fn session(folders: &[&Path]) -> Session {
        let mut session = Session::default();
        for folder in folders {
            session.add(Side::Cleanup, Place::find(folder).unwrap(), How::Button);
        }
        session
    }

    #[test]
    fn the_menu_only_asks_what_is_useful() {
        let disk = crate::test_folder();
        let paths = ["Old/Phone", "New/Phone", "Tablet"].map(|name| disk.path().join(name));
        for path in &paths {
            std::fs::create_dir_all(path).unwrap();
        }
        let session = session(&paths.each_ref().map(|path| path.as_path()));
        let real = session
            .folders(Side::Cleanup)
            .iter()
            .map(|f| f.real.clone());
        let mut there = ToChoose {
            files: 1240,
            has_reference: true,
            has_only_cleanup: true,
            is_waiting: false,
            folders: real.collect(),
        };
        let labels = |there: &ToChoose| -> Vec<String> {
            let lines = Choices::new(there, false, &session).lines.into_iter();
            lines.map(|line| line.label).collect()
        };
        let all = Choices::new(&there, true, &session);
        assert_eq!(
            all.scope.unwrap(),
            "Only for the 1,240 files of the filter."
        );
        assert_eq!(
            all.ask,
            "The copy in Reference always stays. When there is none, keep:"
        );
        assert_eq!(
            labels(&there),
            [
                "All the copies",
                "The copy in Phone",
                "The copy in Phone",
                "The copy in Tablet",
                "The oldest copy",
                "The copy with the shortest path",
            ]
        );
        // The two phones have the same name.
        let notes: Vec<bool> = all.lines.iter().map(|line| line.note.is_some()).collect();
        assert_eq!(notes, [true, true, true, false, false, false]);

        there.has_reference = false;
        there.folders.truncate(1);
        let alone = Choices::new(&there, false, &session);
        assert_eq!((alone.scope, alone.ask), (None, "For each file, keep:"));
        let last = ["The oldest copy", "The copy with the shortest path"];
        assert_eq!(labels(&there), last);

        (there.has_reference, there.has_only_cleanup) = (true, false);
        assert_eq!(labels(&there), ["Select the copies in Cleanup"]);
        there.has_reference = false;
        assert!(labels(&there).is_empty());
        let ask = |there: &ToChoose| Choices::new(there, false, &session).ask;
        assert_eq!(ask(&there), "Nothing can go here.");
        there.is_waiting = true;
        assert_eq!(ask(&there), "These files are not read in full yet.");
        assert_eq!(all.lines[0].keep, Keep::All);
    }
}
