//! The bottom of the window: what to know about the list, and what to do with it.

use gpui_kit::component::Disableable;
use gpui_kit::*;
use sleektwin_core::text::several;

use super::button;
use super::folders::small;
use crate::colors::Colors;
use crate::window::{MainWindow, Mode};

impl MainWindow {
    pub fn bar(&self, colors: &Colors, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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
        let note = match self.mode {
            Mode::Missing => "Files that exist only in Reference are not listed.",
            Mode::Duplicates => {
                "What frees the most space comes first. Copies only in Reference come last: nothing is \
                 deleted there."
            }
        };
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
                    .child(small(colors).child(note))
                    .children(
                        warnings
                            .map(|text| small(colors).text_color(colors.orange_ink).child(text)),
                    ),
            )
            .child(
                button("export", "Export CSV")
                    .outline()
                    .h(px(32.))
                    .px(px(14.))
                    .disabled(self.rows.is_empty())
                    .tooltip("The rows of the list, with its filters")
                    .on_click(cx.listener(|this, _, _, cx| this.export(cx))),
            )
            .children(copy)
    }
}
