//! The window that moves files to the Recycle Bin: before, during and after.

use std::sync::atomic::Ordering::Relaxed;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::progress::Progress as Bar;
use gpui_kit::component::{Disableable, Icon, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sleektwin_core::BIN;
use sleektwin_core::text::{files, number, several, size};

use super::button;
use super::copy::{buttons, failures, head};
use super::folders::{icon, small};
use super::rows::file_icon;
use crate::colors::{Colors, FOLDER};
use crate::delete::{Deleting, Done, Lost, Run, Stays, Step, What, lost};
use crate::results::{Item, place};
use crate::session::{Side, name};
use crate::window::{MainWindow, Mode};

impl MainWindow {
    pub fn delete_window(&self, colors: &Colors, cx: &mut Context<Self>) -> Option<AnyElement> {
        let deleting = self
            .deleting
            .as_ref()
            .filter(|deleting| deleting.has_window())?;
        let content = match &deleting.step {
            Step::Ask => self.before_delete(deleting, colors, cx),
            Step::Run(run) => self.during_delete(deleting, run, colors, cx),
            Step::Done(done) => self.after_delete(deleting, done, colors, cx),
        };
        let panel = div()
            .id("delete")
            .test_support()
            .w(px(520.))
            .max_h_full()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .rounded(px(12.))
            .bg(colors.card)
            .shadow_lg()
            .occlude()
            .children(content);
        Some(
            div()
                .id("around-delete")
                .absolute()
                .inset_0()
                .p(px(24.))
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(black().opacity(0.5))
                .child(panel)
                .into_any_element(),
        )
    }

    fn before_delete(
        &self,
        deleting: &Deleting,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let count = deleting.count();
        let what = deleting.only.clone().unwrap_or_else(|| files(count));
        let mut parts = Vec::new();
        if let Some((_, folder)) = deleting.without_bin.as_ref().filter(|_| count == 0) {
            let title = "These files cannot be moved".to_string();
            parts.push(head(title, no_bin(folder), colors));
        } else {
            match (&deleting.lost, deleting.what) {
                (Some(lost), What::Anyway(item)) => {
                    let title = match item {
                        Item::Folder(_) => "Delete this folder anyway?",
                        _ => "Delete this file anyway?",
                    };
                    parts.push(head(title.into(), String::new(), colors));
                    parts.extend(self.what_goes(item, deleting, colors));
                    parts.push(lost_files(lost, count, colors));
                }
                _ => {
                    let note = format!("{}. {}", size(deleting.bytes), copies_note(deleting));
                    parts.push(head(format!("Move {what} to the {BIN}?"), note, colors));
                    parts.push(places(deleting, colors));
                }
            }
            let notes = notes(deleting).into_iter().map(|note| {
                div()
                    .flex()
                    .gap(px(8.))
                    .child(div().flex_shrink_0().child("•"))
                    .child(div().flex_1().min_w_0().child(note))
            });
            let notes = div().flex().flex_col().gap(px(7.)).children(notes);
            parts.push(notes.into_any_element());
            if let Some((left, folder)) = &deleting.without_bin {
                let stay = if *left == 1 { "stays" } else { "stay" };
                let text = format!("{} {stay} where they are. {}", files(*left), no_bin(folder));
                let note = div().id("without-bin").test_support().child(text);
                parts.push(note.text_color(colors.orange_ink).into_any_element());
            }
            parts.extend(self.emptied(deleting, colors, cx));
        }
        let go = match deleting.lost {
            Some(_) => format!("Move to {BIN}"),
            None => format!("Move {}", files(count)),
        };
        parts.push(
            buttons()
                .child(
                    button("cancel-delete", "Cancel")
                        .outline()
                        .h(px(36.))
                        .px(px(16.))
                        .on_click(cx.listener(|this, _, window, cx| this.close_delete(window, cx))),
                )
                .when(count > 0, |this| {
                    this.child(
                        button("start-delete", go)
                            .danger()
                            .h(px(36.))
                            .px(px(16.))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start_delete(window, cx);
                            })),
                    )
                })
                .into_any_element(),
        );
        parts
    }

    /// The path of a row, with its name in bold: many folders have the same name.
    fn what_goes(&self, item: Item, deleting: &Deleting, colors: &Colors) -> Option<AnyElement> {
        let path = self.results.as_ref()?.path(item);
        let shown = place(&self.session, Side::Cleanup, path);
        let name = name(path);
        let before = shown.strip_suffix(&name).unwrap_or_default().to_string();
        let (icon, count) = match item {
            Item::Folder(_) => (
                icon(FOLDER, colors.orange).size(px(22.)).into_any_element(),
                format!("{}, ", files(deleting.count())),
            ),
            _ => (
                file_icon(path, colors).size(px(22.)).into_any_element(),
                String::new(),
            ),
        };
        let bold = HighlightStyle {
            color: Some(colors.ink),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        let range = before.len()..before.len() + name.len();
        let path = StyledText::new(format!("{before}{name}")).with_highlights([(range, bold)]);
        Some(
            div()
                .id("what-goes")
                .test_support()
                .px(px(12.))
                .py(px(10.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(8.))
                .bg(colors.soft)
                .child(div().flex_shrink_0().child(icon))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_color(colors.muted).child(path))
                        .child(small(colors).child(format!("{count}{}", size(deleting.bytes)))),
                )
                .into_any_element(),
        )
    }

    /// Why a row is only deleted after a question of its own.
    pub fn lost_by(&self, what: What) -> Option<String> {
        let (What::Anyway(item), Some(results)) = (what, &self.results) else {
            return None;
        };
        let files = results.all_files(item);
        Some(why_lost(&lost(results, &files), files.len()))
    }

    /// The chosen folders that will be empty can stay, for those that still receive files.
    fn emptied(
        &self,
        deleting: &Deleting,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let names: Vec<&str> = deleting
            .emptied
            .iter()
            .map(|(_, name)| name.as_str())
            .collect();
        let (what, names, note) = match &names[..] {
            [] => return None,
            [name] => (
                "Also remove the folder ",
                name.to_string(),
                "It will be empty. Keep it if you still use it.",
            ),
            [names @ .., last] => (
                "Also remove the folders ",
                format!("{} and {last}", names.join(", ")),
                "They will be empty. Keep them if you still use them.",
            ),
        };
        let toggle = cx.listener(|this, remove: &bool, _, cx| this.remove_emptied(*remove, cx));
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    Checkbox::new("remove-emptied")
                        .checked(deleting.with_folders)
                        .accessibility_label(format!("{what}{names}"))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .child(what)
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(names)),
                        )
                        .on_click(toggle),
                )
                .child(small(colors).pl(px(22.)).child(note))
                .into_any_element(),
        )
    }

    fn during_delete(
        &self,
        deleting: &Deleting,
        run: &Run,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let done = run.progress.files_done.load(Relaxed);
        let bytes = run.progress.bytes_done.load(Relaxed);
        let count = deleting.count();
        let what = deleting.only.clone().unwrap_or_else(|| files(count));
        let text = format!(
            "{} of {}, {} of {}",
            number(done),
            files(count),
            size(bytes),
            size(deleting.bytes)
        );
        let now = place(&self.session, Side::Cleanup, &run.progress.current());
        let stop = match run.is_stopping() {
            true => "Stopping…",
            false => "Stop",
        };
        vec![
            head(format!("Moving {what}"), format!("To the {BIN}"), colors),
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().font_weight(FontWeight::MEDIUM).child(text))
                .child(
                    Bar::new("delete-bar")
                        .with_size(px(8.))
                        .rounded(px(4.))
                        .color(colors.ring)
                        .value(done as f32 / count.max(1) as f32 * 100.)
                        .accessibility_label("Files moved"),
                )
                .child(small(colors).truncate().child(now))
                .into_any_element(),
            buttons()
                .child(
                    button("stop-delete", stop)
                        .outline()
                        .h(px(36.))
                        .px(px(16.))
                        .disabled(run.is_stopping())
                        .tooltip("The files already moved stay there")
                        .on_click(cx.listener(|this, _, _, cx| this.stop_delete(cx))),
                )
                .into_any_element(),
        ]
    }

    fn after_delete(
        &self,
        deleting: &Deleting,
        done: &Done,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (title, note) = summary(deleting, done);
        let mut parts = vec![head(title, note, colors)];
        if done.moved > 0 {
            let free = format!("Empty it to free {}", size(done.bytes));
            let bin = div()
                .p(px(12.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(8.))
                .bg(colors.soft)
                .child(
                    Icon::empty()
                        .path(IconName::Trash.path())
                        .size(px(22.))
                        .text_color(colors.muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(BIN))
                        .when(done.bytes > 0, |this| this.child(small(colors).child(free))),
                )
                .child(
                    button("open-bin", format!("Open {BIN}"))
                        .outline()
                        .h(px(32.))
                        .on_click(cx.listener(|this, _, _, cx| this.open_recycle_bin(cx))),
                );
            parts.push(bin.into_any_element());
            let them = if done.moved == 1 { "it" } else { "them" };
            let back = format!("To put {them} back, select {them} in the {BIN}, then Restore.");
            parts.push(div().child(back).into_any_element());
        }
        if !done.failed.is_empty() {
            parts.push(failures("could not be moved", &done.failed, colors));
        }
        parts.push(
            buttons()
                .child(
                    button("close-delete", "Done")
                        .primary()
                        .h(px(36.))
                        .px(px(20.))
                        .on_click(cx.listener(|this, _, window, cx| this.close_delete(window, cx))),
                )
                .into_any_element(),
        );
        parts
    }
}

fn no_bin(folder: &str) -> String {
    format!(
        "The drive of {folder} has no {BIN}, so SleekTwin cannot delete anything there yet. Nothing is ever \
         deleted for good."
    )
}

fn copies_note(deleting: &Deleting) -> &'static str {
    match (deleting.mode, deleting.count()) {
        _ if deleting.lost.is_some() => "",
        (Mode::Missing, 1) => "Its copy stays in Reference.",
        (Mode::Missing, _) => "A copy of each one stays in Reference.",
        (Mode::Duplicates, 1) => "Another copy stays.",
        (Mode::Duplicates, _) => "At least one copy of each one stays.",
    }
}

/// The files that go without a copy.
fn lost_files(lost: &Lost, count: usize, colors: &Colors) -> AnyElement {
    let more = lost.count() - lost.names.len();
    div()
        .id("lost")
        .test_support()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(5.))
        .rounded(px(8.))
        .bg(colors.red_soft)
        .text_color(colors.red_ink)
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(lost_words(lost, count)),
        )
        .children(
            lost.names
                .iter()
                .map(|name| div().truncate().child(name.clone())),
        )
        .when(more > 0 && !lost.names.is_empty(), |this| {
            this.child(format!("And {} more", number(more as u64)))
        })
        .into_any_element()
}

fn why_lost(lost: &Lost, count: usize) -> String {
    match (lost.missing, lost.unknown) {
        (0, _) if count == 1 => "It could not be checked".to_string(),
        (_, _) if count == 1 => "It is not in Reference".into(),
        (0, n) => format!("{} could not be checked", files(n)),
        (n, unknown) => {
            let are = if n == 1 { "is" } else { "are" };
            let and = match unknown {
                0 => String::new(),
                n => format!(", and {} could not be checked", number(n as u64)),
            };
            format!("{} {are} not in Reference{and}", files(n))
        }
    }
}

fn lost_words(lost: &Lost, count: usize) -> String {
    let what = why_lost(lost, count);
    let them = if lost.count() == 1 { "it" } else { "them" };
    format!("{what}. To get {them} back, restore {them} from the {BIN}.")
}

/// Where the files are, and how many.
fn places(deleting: &Deleting, colors: &Colors) -> AnyElement {
    const LINES: usize = 4;
    let lines = deleting.places.iter().take(LINES).map(|line| {
        div()
            .flex()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(line.folder.clone()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(colors.muted)
                    .child(format!("{}, {}", files(line.files), size(line.bytes))),
            )
    });
    let more = deleting.places.len().saturating_sub(LINES);
    div()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(5.))
        .rounded(px(8.))
        .bg(colors.soft)
        .children(lines)
        .when(more > 0, |this| {
            this.child(small(colors).child(format!("And {}", several(more, "more folder"))))
        })
        .into_any_element()
}

/// Only what is useful to know about these files.
fn notes(deleting: &Deleting) -> Vec<String> {
    let mut notes = Vec::new();
    // First what goes, then what stays: a line about hidden files could be about both.
    let count = deleting.count();
    match deleting.hidden {
        0 => {}
        1 if count == 1 => notes.push("This file is hidden.".into()),
        n if n == count => notes.push("All these files are hidden.".into()),
        n => {
            let are = if n == 1 { "is" } else { "are" };
            notes.push(format!(
                "{} of these {} {are} hidden.",
                number(n as u64),
                files(count)
            ));
        }
    }
    match deleting.leftovers {
        0 => {}
        1 => notes.push("1 system file, such as Thumbs.db, goes with its folder.".into()),
        n => notes.push(format!(
            "{} system files, such as Thumbs.db, go with their folder.",
            number(n as u64)
        )),
    }
    if deleting.lost.is_none() {
        notes.push(match count {
            1 => "Just before, the file and its copy are checked again.".to_string(),
            _ => "Just before, each file and its copy are checked again.".into(),
        });
    }
    let Stays {
        missing,
        ignored,
        unknown,
        same,
    } = deleting.stays;
    let mut stays = Vec::new();
    if missing > 0 {
        stays.push(several(missing, "missing file"));
    }
    if ignored > 0 {
        stays.push(several(ignored, "ignored file"));
    }
    if same > 0 {
        stays.push(format!("{} of Reference", files(same)));
    }
    if unknown > 0 {
        stays.push(format!(
            "{} that could not be checked",
            number(unknown as u64)
        ));
    }
    if let Some((last, others)) = stays.split_last() {
        let what = match others {
            [] => last.clone(),
            others => format!("{} and {last}", others.join(", ")),
        };
        notes.push(match missing + ignored + unknown + same {
            1 => format!("{what} stays where it is."),
            _ => format!("{what} stay where they are."),
        });
    }
    notes
}

/// What happened, in a few words.
fn summary(deleting: &Deleting, done: &Done) -> (String, String) {
    let count = deleting.count();
    let moved = number(done.moved as u64);
    let still = match count - done.moved {
        1 => "The other one is still there.",
        _ => "The others are still there.",
    };
    match done {
        Done { moved: 0, .. } => (
            "Nothing was moved".into(),
            match count {
                1 => "This file is still there.".into(),
                _ => "These files are still there.".into(),
            },
        ),
        Done {
            is_stopped: true, ..
        } => (
            format!("Stopped after {moved} of {}", files(count)),
            still.into(),
        ),
        _ if done.moved < count => (format!("{moved} of {} moved", files(count)), still.into()),
        _ => {
            let what = deleting.only.clone().unwrap_or_else(|| files(count));
            (
                format!("✓ {what} moved to the {BIN}"),
                copies_note(deleting).into(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Deleting, Done, Lost, Mode, Stays, Step, lost_words, notes, summary};

    fn deleting(files: usize) -> Deleting {
        let mut deleting = Deleting::for_words(files);
        deleting.mode = Mode::Missing;
        deleting.step = Step::Ask;
        deleting
    }

    #[test]
    fn the_notes_are_only_there_when_useful() {
        let again = "Just before, each file and its copy are checked again.";
        assert_eq!(notes(&deleting(3)), [again]);
        let mut all = deleting(3);
        all.stays = Stays {
            missing: 12,
            ignored: 1409,
            unknown: 1,
            same: 0,
        };
        (all.hidden, all.leftovers) = (1, 3);
        assert_eq!(
            notes(&all),
            [
                "1 of these 3 files is hidden.",
                "3 system files, such as Thumbs.db, go with their folder.",
                again,
                "12 missing files, 1,409 ignored files and 1 that could not be checked stay where they are.",
            ]
        );
        all.stays = Stays {
            ignored: 1,
            ..Stays::default()
        };
        all.leftovers = 0;
        assert_eq!(notes(&all)[2], "1 ignored file stays where it is.");
        let hidden = |count, hidden| {
            let mut some = deleting(count);
            some.hidden = hidden;
            notes(&some).remove(0)
        };
        assert_eq!(hidden(352, 30), "30 of these 352 files are hidden.");
        assert_eq!(hidden(31, 31), "All these files are hidden.");
        assert_eq!(hidden(1, 1), "This file is hidden.");
    }

    #[test]
    fn a_file_of_reference_is_not_a_missing_file() {
        let mut some = deleting(3);
        some.stays = Stays {
            missing: 1,
            same: 2,
            ..Stays::default()
        };
        assert_eq!(
            notes(&some)[1],
            "1 missing file and 2 files of Reference stay where they are."
        );
    }

    #[test]
    fn what_has_no_copy_is_said_in_plain_words() {
        let say = |missing, unknown, count| {
            let names = Vec::new();
            let lost = Lost {
                missing,
                unknown,
                names,
            };
            let words = lost_words(&lost, count);
            let (what, back) = words.split_once(" To get ").unwrap();
            let bin = format!(" from the {}.", super::BIN);
            (what.to_string(), back.replace(&bin, ""))
        };
        let it = "it back, restore it".to_string();
        let them = "them back, restore them".to_string();
        for (missing, unknown, count, words, back) in [
            (1, 0, 1, "It is not in Reference.", &it),
            (0, 1, 1, "It could not be checked.", &it),
            (1, 0, 9, "1 file is not in Reference.", &it),
            (0, 1, 9, "1 file could not be checked.", &it),
            (1200, 0, 1300, "1,200 files are not in Reference.", &them),
            (0, 2, 9, "2 files could not be checked.", &them),
            (
                12,
                1,
                99,
                "12 files are not in Reference, and 1 could not be checked.",
                &them,
            ),
        ] {
            assert_eq!(
                say(missing, unknown, count),
                (words.to_string(), back.clone())
            );
        }
        // The check just before is about the copy: there is none here.
        let mut anyway = deleting(1);
        anyway.lost = Some(Lost::default());
        assert!(notes(&anyway).is_empty());
    }

    #[test]
    fn the_end_says_what_happened() {
        let say = |count, moved, is_stopped| {
            let done = Done {
                moved,
                is_stopped,
                ..Done::default()
            };
            let (title, note) = summary(&deleting(count), &done);
            format!("{title}. {note}")
        };
        let all = format!(
            "✓ 3 files moved to the {}. A copy of each one",
            sleektwin_core::BIN
        );
        assert!(say(3, 3, false).starts_with(&all));
        assert_eq!(
            say(3, 2, false),
            "2 of 3 files moved. The other one is still there."
        );
        assert_eq!(
            say(5, 2, true),
            "Stopped after 2 of 5 files. The others are still there."
        );
        assert_eq!(
            say(1, 0, false),
            "Nothing was moved. This file is still there."
        );
    }
}
