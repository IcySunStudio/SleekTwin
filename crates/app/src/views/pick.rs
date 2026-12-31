//! The menu that selects many copies at once.

use gpui_kit::component::Disableable;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sleektwin_core::text::{files, number};

use super::button;
use crate::colors::Colors;
use crate::results::{Pick, ToPick};
use crate::session::{Session, Side};
use crate::window::MainWindow;

/// What the menu says.
#[derive(Debug, PartialEq, Eq)]
pub struct Choices {
    /// When a filter is on.
    pub scope: Option<String>,
    pub lines: Vec<Line>,
    pub note: &'static str,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    pub label: String,
    /// Where it is, when another line has the same name.
    pub place: Option<String>,
    /// How many copies it would add.
    pub count: usize,
    pub pick: Pick,
}

impl Line {
    fn effect(&self) -> String {
        match self.count {
            0 => "nothing to add".into(),
            1 => "+1 copy".into(),
            n => format!("+{} copies", number(n as u64)),
        }
    }
}

impl Choices {
    pub fn new(there: ToPick, is_filtered: bool, session: &Session) -> Choices {
        let note = match (there.has_reference, there.has_only_cleanup) {
            (true, true) => "One copy always stays. When Reference has one, it is that one.",
            (true, false) => "The copy in Reference always stays.",
            (false, true) => "One copy always stays.",
            (false, false) if there.is_waiting => "These files are not read in full yet.",
            (false, false) => "Nothing can go here.",
        };
        let chosen = session.folders(Side::Cleanup);
        let line = |(pick, count)| {
            let mut place = None;
            let label = match &pick {
                Pick::InReference => "Of what Reference already has".into(),
                Pick::AllButOldest => "All but the oldest".into(),
                Pick::AllButShortestPath => "All but the shortest path".into(),
                Pick::In(real) => {
                    let folder = chosen.iter().find(|folder| folder.real == *real);
                    let name = folder.map(|folder| folder.name()).unwrap_or_default();
                    // Two phones can have a folder of the same name.
                    let same = chosen.iter().filter(|other| other.name() == name).count();
                    let shown = folder.filter(|_| same > 1);
                    place = shown.map(|folder| folder.shown.display().to_string());
                    format!("In {name}")
                }
            };
            Line {
                label,
                place,
                count,
                pick,
            }
        };
        Choices {
            scope: is_filtered.then(|| match there.files {
                1 => "Only for the file of the filter.".into(),
                n => format!("Only for the {} of the filter.", files(n)),
            }),
            lines: there.lines.into_iter().map(line).collect(),
            note,
        }
    }
}

impl MainWindow {
    pub fn choices(&self) -> Option<Choices> {
        let results = self.results.as_ref()?;
        let there = results.to_pick(&self.duplicates, &self.view.name);
        let is_filtered = self.duplicates.kind.is_some() || !self.view.name.trim().is_empty();
        Some(Choices::new(there, is_filtered, &self.session))
    }

    pub fn pick_copies(&mut self, pick: &Pick, cx: &mut Context<Self>) {
        if !self.can_delete() || self.is_busy() {
            return;
        }
        if let Some(results) = &mut self.results {
            results.pick(pick, &self.duplicates, &self.view.name);
            self.count_ticks();
            cx.notify();
        }
    }

    pub fn pick_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const WIDTH: Pixels = px(310.);
        let window = cx.entity();
        button("pick", "Select automatically…")
            .outline()
            .h(px(32.))
            .px(px(14.))
            .disabled(!self.can_delete() || self.rows.is_empty())
            .when(!self.can_delete(), |this| this.tooltip("After the scan"))
            .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, cx| {
                let Some(choices) = window.read(cx).choices() else {
                    return menu;
                };
                let (scope, note) = (choices.scope, choices.note);
                let title = PopupMenuItem::element(move |_, cx| {
                    let colors = Colors::of(cx);
                    let title = div()
                        .text_size(px(15.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.ink)
                        .child("Select the copies");
                    let scope = scope.clone();
                    let scope = scope.map(|scope| div().text_color(colors.orange_ink).child(scope));
                    div().py(px(5.)).w(WIDTH).child(title).children(scope)
                });
                let mut menu = menu.item(
                    title
                        .disabled(true)
                        .accessibility_label("Select the copies"),
                );
                for line in choices.lines {
                    let (window, pick) = (window.clone(), line.pick.clone());
                    let (is_useless, effect) = (line.count == 0, line.effect());
                    let name = format!("{}, {effect}", line.label);
                    let entry = PopupMenuItem::element(move |_, cx| {
                        let colors = Colors::of(cx);
                        let place = line.place.clone().map(|place| {
                            let place = div().truncate().child(place);
                            place.text_size(px(12.)).text_color(colors.muted)
                        });
                        div()
                            .w(WIDTH)
                            .pl(px(12.))
                            .py(px(4.))
                            .line_height(px(18.))
                            .flex()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().truncate().child(line.label.clone()))
                                    .children(place),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_color(colors.muted)
                                    .child(effect.clone()),
                            )
                    });
                    let entry = entry.disabled(is_useless).accessibility_label(name);
                    menu = menu.item(entry.on_click(move |_, _, cx| {
                        window.update(cx, |this, cx| this.pick_copies(&pick, cx));
                    }));
                }
                let end = PopupMenuItem::element(move |_, cx| {
                    let ink = Colors::of(cx).muted;
                    let text = div().py(px(5.)).w(WIDTH).line_height(px(18.));
                    text.text_color(ink).child(note)
                });
                menu.separator()
                    .item(end.disabled(true).accessibility_label(note))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{Choices, Pick, ToPick};
    use crate::session::{How, Place, Session, Side};

    #[test]
    fn each_line_says_what_it_would_add() {
        let disk = crate::test_folder();
        let paths = ["Old/Phone", "New/Phone", "Tablet"].map(|name| disk.path().join(name));
        let mut session = Session::default();
        for path in &paths {
            std::fs::create_dir_all(path).unwrap();
            session.add(Side::Cleanup, Place::find(path).unwrap(), How::Button);
        }
        let real = |i: usize| Pick::In(session.folders(Side::Cleanup)[i].real.clone());
        let there = ToPick {
            files: 1240,
            has_reference: true,
            has_only_cleanup: true,
            is_waiting: false,
            lines: vec![
                (Pick::InReference, 1204),
                (real(0), 1),
                (real(1), 0),
                (real(2), 12),
                (Pick::AllButOldest, 1300),
                (Pick::AllButShortestPath, 1300),
            ],
        };
        let all = Choices::new(there.clone(), true, &session);
        let say: Vec<String> = all
            .lines
            .iter()
            .map(|line| format!("{}: {}", line.label, line.effect()))
            .collect();
        assert_eq!(
            say,
            [
                "Of what Reference already has: +1,204 copies",
                "In Phone: +1 copy",
                "In Phone: nothing to add",
                "In Tablet: +12 copies",
                "All but the oldest: +1,300 copies",
                "All but the shortest path: +1,300 copies",
            ]
        );
        // The two phones have the same name.
        let places: Vec<bool> = all.lines.iter().map(|line| line.place.is_some()).collect();
        assert_eq!(places, [false, true, true, false, false, false]);
        assert_eq!(
            all.scope.unwrap(),
            "Only for the 1,240 files of the filter."
        );

        let note = |has_reference, has_only_cleanup, is_waiting| {
            let there = ToPick {
                has_reference,
                has_only_cleanup,
                is_waiting,
                ..there.clone()
            };
            let choices = Choices::new(there, false, &session);
            assert_eq!(choices.scope, None);
            choices.note
        };
        assert_eq!(
            note(true, true, false),
            "One copy always stays. When Reference has one, it is that one."
        );
        assert_eq!(
            note(true, false, true),
            "The copy in Reference always stays."
        );
        assert_eq!(note(false, true, false), "One copy always stays.");
        assert_eq!(note(false, false, false), "Nothing can go here.");
        assert_eq!(
            note(false, false, true),
            "These files are not read in full yet."
        );
    }
}
