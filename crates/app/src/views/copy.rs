//! The window that copies the missing files: before, during and after.

use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::progress::Progress as Bar;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Disableable, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sleektwin_core::NotCounted;
use sleektwin_core::text::{files, number, several, size};

use super::button;
use super::folders::{icon, small};
use super::rules::capitalized;
use crate::colors::{Colors, FOLDER};
use crate::copy::{Copying, Done, Run, Step};
use crate::results::before;
use crate::session::name;
use crate::time_left;
use crate::window::MainWindow;

/// More would not help, and would take time to draw.
const FAILURES: usize = 200;

impl MainWindow {
    pub fn copy_window(&self, colors: &Colors, cx: &mut Context<Self>) -> Option<AnyElement> {
        let copying = self.copying.as_ref()?;
        let content = match &copying.step {
            Step::Ask => self.before_copy(copying, colors, cx),
            Step::Run(run) => self.during_copy(copying, run, colors, cx),
            Step::Done(done) => self.after_copy(copying, done, colors, cx),
        };
        let panel = div()
            .id("copy")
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
                .id("around-copy")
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

    fn before_copy(
        &self,
        copying: &Copying,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let count = copying.count();
        let what = match copying.only() {
            Some(name) => name,
            None => several(count, "missing file"),
        };
        let originals = match count {
            1 => "The original stays",
            _ => "The originals stay",
        };
        let folder = &copying.folder;
        let free = folder.free.map(|free| format!("{} free", size(free)));
        let new = folder.is_new.then(|| "New folder".to_string());
        let notes: Vec<String> = new.into_iter().chain(free).collect();
        let shown = &folder.place.shown;
        let example = copying.inside(0).map(|example| {
            let keep = match count {
                1 => "It keeps its folder: ",
                _ => "They keep their folders, for example ",
            };
            let text = format!("{keep}{example}");
            let ink = HighlightStyle {
                color: Some(colors.ink),
                ..HighlightStyle::default()
            };
            let marked = keep.len()..text.len();
            small(colors).child(StyledText::new(text).with_highlights([(marked, ink)]))
        });
        let place = div()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .rounded(px(8.))
            .bg(colors.soft)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(icon(FOLDER, colors.blue).size(px(22.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(folder_name(shown, colors))
                            .child(small(colors).child(notes.join(". "))),
                    )
                    .child(
                        button("change-copy-folder", "Change…")
                            .outline()
                            .h(px(32.))
                            .on_click(cx.listener(|this, _, _, cx| this.choose_copy_folder(cx))),
                    ),
            )
            .children(example)
            .children(self.where_it_counts(copying, colors, cx))
            .when(!copying.has_room(), |this| {
                let (needed, free) = (size(copying.bytes), size(folder.free.unwrap_or(0)));
                let problem = format!("Not enough space: {needed} needed, {free} free.");
                this.child(
                    div()
                        .id("copy-problem")
                        .test_support()
                        .text_color(colors.red_ink)
                        .child(problem),
                )
            });
        let mut notes = vec![
            "Nothing is replaced: if a name is already taken, the copy gets a number.".to_string(),
            "Each copy is read again, to be sure that it is identical.".into(),
        ];
        let they = |n: usize| if n == 1 { "it is" } else { "they are" };
        if copying.unreadable > 0 {
            let n = copying.unreadable;
            notes.push(format!(
                "{} could not be read, so {} not copied.",
                files(n),
                they(n)
            ));
        }
        if copying.not_counted > 0 {
            let n = copying.not_counted;
            let (verb, are, it) = match n {
                1 => ("comes", "is", "it"),
                _ => ("come", "are", "they"),
            };
            notes.push(format!(
                "{} {verb} from a recycle bin or {are} ignored, so {it} will still show as Missing.",
                files(n)
            ));
        }
        let notes = notes.into_iter().map(|note| {
            div()
                .flex()
                .gap(px(8.))
                .child(div().flex_shrink_0().child("•"))
                .child(div().flex_1().min_w_0().child(note))
        });
        vec![
            head(
                format!("Copy {what}?"),
                format!("{}. {originals} in Cleanup.", size(copying.bytes)),
                colors,
            ),
            place.into_any_element(),
            div()
                .flex()
                .flex_col()
                .gap(px(7.))
                .children(notes)
                .into_any_element(),
            buttons()
                .child(
                    button("cancel-copy", "Cancel")
                        .outline()
                        .h(px(36.))
                        .px(px(16.))
                        .on_click(cx.listener(|this, _, window, cx| this.close_copy(window, cx))),
                )
                .child(
                    button("start-copy", format!("Copy {}", files(count)))
                        .primary()
                        .h(px(36.))
                        .px(px(16.))
                        .disabled(!copying.can_start())
                        .on_click(cx.listener(|this, _, window, cx| this.start_copy(window, cx))),
                )
                .into_any_element(),
        ]
    }

    /// Where a scan does not look, a copy does not make the original safe to delete.
    fn where_it_counts(
        &self,
        copying: &Copying,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let why = copying.folder.why_not?;
        let one = copying.count() == 1;
        let Some(add) = copying.folder.add else {
            let them = if one { "file" } else { "files" };
            let note = format!(
                "This folder is {}, so the {them} will still show as Missing.",
                because(why)
            );
            let note = div().id("copy-warning").test_support().child(note);
            return Some(note.text_color(colors.orange_ink).into_any_element());
        };
        let leaves = match why {
            NotCounted::InCleanup => "It will leave Cleanup. ",
            _ => "",
        };
        let otherwise = match one {
            true => "Otherwise the file is copied, but still shows as Missing.",
            false => "Otherwise the files are copied, but still show as Missing.",
        };
        let toggle = cx.listener(|this, add: &bool, _, cx| this.add_copy_folder(*add, cx));
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    Checkbox::new("add-copy-folder")
                        .checked(add)
                        .label("Add this folder to Reference")
                        .on_click(toggle),
                )
                .child(
                    small(colors)
                        .pl(px(22.))
                        .child(format!("{leaves}{otherwise}")),
                )
                .into_any_element(),
        )
    }

    fn during_copy(
        &self,
        copying: &Copying,
        run: &Run,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let done = run.bytes_done();
        let share = match copying.bytes {
            0 => 0.,
            bytes => done as f32 / bytes as f32,
        };
        let count = format!(
            "{} of {}, {} of {}",
            number(run.files_done() as u64),
            files(copying.count()),
            size(done),
            size(copying.bytes)
        );
        let left = run.time_left(copying.bytes).map(time_left::text);
        let now = copying.inside(run.files_done()).unwrap_or_default();
        let what = match copying.only() {
            Some(name) => name,
            None => files(copying.count()),
        };
        let folder = &copying.folder.place.shown;
        let stop = match run.is_stopping() {
            true => "Stopping…",
            false => "Stop",
        };
        vec![
            head(
                format!("Copying {what}"),
                format!("To {}", folder.display()),
                colors,
            ),
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_weight(FontWeight::MEDIUM)
                                .child(count),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(colors.muted)
                                .children(left),
                        ),
                )
                .child(
                    Bar::new("copy-bar")
                        .with_size(px(8.))
                        .rounded(px(4.))
                        .color(colors.ring)
                        .value(share * 100.)
                        .accessibility_label("Copy"),
                )
                .child(small(colors).truncate().child(now))
                .into_any_element(),
            buttons()
                .child(
                    button("stop-copy", stop)
                        .outline()
                        .h(px(36.))
                        .px(px(16.))
                        .disabled(run.is_stopping())
                        .tooltip("The files already copied stay")
                        .on_click(cx.listener(|this, _, _, cx| this.stop_copy(cx))),
                )
                .into_any_element(),
        ]
    }

    fn after_copy(
        &self,
        copying: &Copying,
        done: &Done,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (title, note) = summary(copying.count(), done);
        let mut parts = vec![head(title, note, colors)];
        if let Some(first) = &done.first {
            // One file is shown by itself, several by their folder.
            let path = match done.copied {
                1 => first.clone(),
                _ => copying.folder.place.real.clone(),
            };
            let shown = &copying.folder.place.shown;
            let place = div()
                .p(px(12.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(8.))
                .bg(colors.soft)
                .child(icon(FOLDER, colors.blue).size(px(22.)))
                .child(div().flex_1().min_w_0().child(folder_name(shown, colors)))
                .child(
                    button("show-copies", "Show in folder")
                        .outline()
                        .h(px(32.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.show_in_folder(&path, cx);
                        })),
                );
            parts.push(place.into_any_element());
            let notes = what_next(done).into_iter();
            let notes = notes.map(|note| div().child(note));
            let notes = div().flex().flex_col().gap(px(7.)).children(notes);
            parts.push(notes.into_any_element());
        }
        if !done.failed.is_empty() {
            parts.push(failures("could not be copied", &done.failed, colors));
        }
        parts.push(
            buttons()
                .child(
                    button("close-copy", "Done")
                        .primary()
                        .h(px(36.))
                        .px(px(20.))
                        .on_click(cx.listener(|this, _, window, cx| this.close_copy(window, cx))),
                )
                .into_any_element(),
        );
        parts
    }
}

/// What happened, in a few words.
pub fn summary(count: usize, done: &Done) -> (String, String) {
    let copied = number(done.copied as u64);
    let still = match count - done.copied {
        1 => "The other one is still missing.",
        _ => "The others are still missing.",
    };
    match done {
        Done { copied: 0, .. } => (
            "Nothing was copied".into(),
            match count {
                1 => "This file is still missing.".into(),
                _ => "These files are still missing.".into(),
            },
        ),
        Done {
            is_stopped: true, ..
        } => (
            format!("Stopped after {copied} of {}", files(count)),
            still.into(),
        ),
        _ if done.copied < count => (format!("{copied} of {} copied", files(count)), still.into()),
        _ => (
            format!("✓ {} copied", files(count)),
            match count {
                1 => "The copy is identical to its original.".into(),
                _ => "Each copy is identical to its original.".into(),
            },
        ),
    }
}

/// Whether the next scan will find the copies, and what it means.
pub fn what_next(done: &Done) -> Vec<String> {
    let mut notes = Vec::new();
    if done.is_added {
        notes.push("This folder is now in Reference.".into());
    }
    let counted = done.copied - done.not_counted;
    if let Some(why) = done.why_not.filter(|_| done.not_counted > 0) {
        let who = match (done.not_counted, counted) {
            (1, 0) => "It still shows".into(),
            (_, 0) => "They still show".into(),
            (1, _) => "1 of them still shows".into(),
            (n, _) => format!("{} of them still show", number(n as u64)),
        };
        let what = match done.not_counted {
            _ if done.is_whole_folder => "this folder is",
            1 => "it is",
            _ => "they are",
        };
        notes.push(format!(
            "{who} as Missing, because {what} {}.",
            because(why)
        ));
    }
    if counted > 0 {
        let them = if done.copied == 1 { "it" } else { "them" };
        notes.push(format!(
            "You can move {them} anywhere in Reference: the next scan finds {them} by content."
        ));
    }
    notes
}

fn because(why: NotCounted) -> &'static str {
    match why {
        NotCounted::Outside => "not in Reference",
        NotCounted::InCleanup => "in Cleanup",
        NotCounted::InRecycleBin => "in a recycle bin",
        NotCounted::Ignored => "ignored",
    }
}

pub fn head(title: String, note: String, colors: &Colors) -> AnyElement {
    div()
        .flex_shrink_0()
        .child(
            div()
                .id("window-title")
                .test_support()
                .text_size(px(18.))
                .line_height(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .when(!note.is_empty(), |this| {
            this.child(div().text_color(colors.muted).child(note))
        })
        .into_any_element()
}

pub fn buttons() -> Div {
    div().flex_shrink_0().flex().justify_end().gap(px(10.))
}

/// The end of the path stays when there is not enough room.
pub fn folder_name(path: &std::path::Path, colors: &Colors) -> impl IntoElement {
    let around = path.parent().map(|_| {
        let full = path.display().to_string();
        full.strip_suffix(&name(path)).map(String::from)
    });
    let around = around.flatten().unwrap_or_else(|| before(path));
    div()
        .flex()
        .child(
            div()
                .min_w_0()
                .text_color(colors.muted)
                .truncate()
                .child(around),
        )
        .child(
            div()
                .flex_shrink_0()
                .max_w_full()
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(name(path)),
        )
}

/// The files that stay, and why.
pub fn failures(title: &str, failed: &[(String, String)], colors: &Colors) -> AnyElement {
    let shown = failed.iter().take(FAILURES);
    let lines = shown.map(|(file, why)| {
        div()
            .py(px(6.))
            .border_t_1()
            .border_color(colors.line)
            .child(div().child(file.clone()))
            .child(small(colors).child(capitalized(why)))
    });
    let more = failed.len().saturating_sub(FAILURES);
    div()
        .id("failures")
        .test_support()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{} {title}", files(failed.len()))),
        )
        .child(
            div()
                .id("failures-list")
                .max_h(px(180.))
                .flex()
                .flex_col()
                .children(lines)
                .when(more > 0, |this| {
                    this.child(small(colors).child(format!("And {}", files(more))))
                })
                .overflow_y_scrollbar(),
        )
        .into_any_element()
}
