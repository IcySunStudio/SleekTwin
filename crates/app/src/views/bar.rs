//! The bottom of the window: what to know about the list, and what to do with it.

use gpui_kit::component::Disableable;
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sleektwin_core::text::{files, number, several, size};

use super::button;
use super::folders::small;
use crate::colors::Colors;
use crate::delete::What;
use crate::trash::Goal;
use crate::window::{MainWindow, Mode};

impl MainWindow {
    pub fn bar(
        &self,
        is_wide: bool,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let report = self.results.as_ref().map(|results| results.report());
        let unread = report.map_or(0, |report| report.reference_problems.len());
        let cache = report.and_then(|report| report.cache_problem.clone());
        let mut warnings = Vec::new();
        if unread > 0 {
            warnings.push(format!(
                "{} could not be read in Reference: some files may look missing.",
                several(unread, "item")
            ));
        }
        if let Some(problem) = cache {
            warnings.push(format!(
                "The next scan will read every file again ({problem})."
            ));
        }
        let ticks = self.ticks;
        // Cleanup can be a folder of Reference: this would not be true there.
        let is_apart = self
            .results
            .as_ref()
            .is_some_and(|results| results.is_apart());
        let note = match self.mode {
            _ if ticks.hidden > 0 => {
                format!("Including {} that the filter hides.", files(ticks.hidden))
            }
            _ if ticks.files > 0 && is_apart => "Nothing is deleted in Reference.".into(),
            _ if ticks.files > 0 => String::new(),
            Mode::Missing => "Files that exist only in Reference are not listed.".into(),
            Mode::Duplicates => {
                "What frees the most space comes first. Copies only in Reference come last: nothing is \
                 deleted there."
                    .into()
            }
        };
        let chosen = (ticks.files > 0).then(|| {
            let text = format!("{} selected, {}", files(ticks.files), size(ticks.bytes));
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(10.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(text))
                .child(
                    div()
                        .id("untick-all")
                        .test_support()
                        .cursor_pointer()
                        .text_color(colors.blue_ink)
                        .underline()
                        .child("Clear")
                        .on_click(cx.listener(|this, _, _, cx| this.untick_all(cx))),
                )
        });
        let warnings = warnings.into_iter();
        let missing = self
            .results
            .as_ref()
            .map(|results| results.totals().missing);
        let missing = missing.filter(|n| *n > 0 && self.mode == Mode::Missing);
        let copy = missing.map(|missing| {
            let label = format!("Copy {}…", several(missing, "missing file"));
            let copy = button("copy-missing", label)
                .outline()
                .h(px(32.))
                .px(px(14.));
            match self.can_copy() {
                true => copy
                    .border_color(colors.blue_ink)
                    .text_color(colors.blue_ink)
                    .on_click(cx.listener(|this, _, window, cx| this.open_copy(None, window, cx))),
                false => copy.disabled(true).tooltip("After the scan"),
            }
        });
        let count = |n: usize| number(n as u64);
        let safe = ticks.shown.most;
        let choose = (ticks.files == 0 && safe > 0 && self.mode == Mode::Missing).then(|| {
            let label = match safe {
                1 => "Select the safe file".into(),
                n => format!("Select the {} safe files", count(n)),
            };
            button("choose-safe", label)
                .outline()
                .h(px(32.))
                .px(px(14.))
                .disabled(!self.can_delete())
                .when(!self.can_delete(), |this| this.tooltip("After the scan"))
                .on_click(cx.listener(|this, _, _, cx| this.tick_shown(cx)))
        });
        let automatic = (self.mode == Mode::Duplicates).then(|| self.pick_button(cx));
        let export = (is_wide || ticks.files == 0).then(|| {
            button("export", "Export CSV")
                .outline()
                .h(px(32.))
                .px(px(14.))
                .disabled(self.rows.is_empty())
                .tooltip("The rows of the list, with its filters")
                .on_click(cx.listener(|this, _, _, cx| this.export(cx)))
        });
        let delete = (ticks.files > 0).then(|| {
            // The number is on the left too.
            let label = match is_wide {
                true if ticks.goal == Goal::Both => format!("Move {}", files(ticks.files)),
                true => ticks.goal.on_button(format!("Move {}", count(ticks.files))),
                false => ticks.goal.on_button("Move"),
            };
            button("delete-ticked", format!("{label}…"))
                .primary()
                .h(px(32.))
                .px(px(14.))
                .disabled(!self.can_delete())
                .when(!self.can_delete(), |this| this.tooltip("After the scan"))
                .on_click(cx.listener(|this, _, window, cx| this.delete(What::Ticked, window, cx)))
        });
        div()
            .flex_shrink_0()
            .px(px(16.))
            .py(px(9.))
            .flex()
            .items_center()
            .gap(px(10.))
            .border_t_1()
            .border_color(colors.line)
            .bg(colors.soft)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .children(chosen)
                    .when(!note.is_empty(), |this| {
                        this.child(small(colors).child(note))
                    })
                    .children(
                        warnings
                            .map(|text| small(colors).text_color(colors.orange_ink).child(text)),
                    ),
            )
            .children(automatic)
            .children(export)
            .children(copy)
            .children(choose)
            .children(delete)
    }
}
