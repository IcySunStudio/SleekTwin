//! The window with the report of the last problem.

use gpui_kit::component::ActiveTheme;
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::*;

use super::button;
use super::folders::small;
use crate::colors::Colors;
use crate::window::MainWindow;

impl MainWindow {
    pub fn report_window(&self, colors: &Colors, cx: &mut Context<Self>) -> Option<AnyElement> {
        let report = self.reported.last.as_ref();
        let report = report.filter(|_| self.reported.is_open)?;
        let title = div()
            .text_size(px(18.))
            .line_height(px(24.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(report.title.clone());
        let when = div().text_color(colors.muted).child(report.when());
        // Each line on its own: an empty one has no height otherwise.
        let lines = report.text.lines().map(|line| {
            let line = if line.is_empty() { " " } else { line };
            div().child(line.to_string())
        });
        let text = div()
            .id("report-text")
            .test_support()
            .max_h(px(260.))
            .overflow_y_scroll()
            .px(px(14.))
            .py(px(12.))
            .rounded(px(8.))
            .bg(colors.soft)
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(px(12.))
            .line_height(px(19.))
            .children(lines);
        let sent = "Nothing has been sent:";
        let note = format!(
            "{sent} this report stays on this computer. To help fix the problem, paste it on GitHub and say \
             what you were doing. Read it first: it can contain the name of a file."
        );
        let bold = HighlightStyle {
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        let note = StyledText::new(note).with_highlights([(0..sent.len(), bold)]);
        let copied = match self.reported.is_copied {
            true => "The report is copied. Paste it on the page of GitHub.",
            false => "",
        };
        let close = button("close-report", "Close")
            .outline()
            .h(px(36.))
            .px(px(16.))
            .on_click(cx.listener(|this, _, _, cx| this.close_report(cx)));
        let copy = button("copy-report", "Copy and open GitHub")
            .primary()
            .h(px(36.))
            .px(px(16.))
            .on_click(cx.listener(|this, _, _, cx| this.copy_report(cx)));
        let buttons = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(small(colors).flex_1().min_w_0().child(copied))
            .child(close)
            .child(copy);
        let panel = div()
            .id("report")
            .test_support()
            .w(px(520.))
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .rounded(px(12.))
            .bg(colors.card)
            .shadow_lg()
            .occlude()
            // A click inside is not a click around.
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(div().child(title).child(when))
            .child(text)
            .child(note)
            .child(buttons);
        Some(
            div()
                .id("around-report")
                .absolute()
                .inset_0()
                .p(px(24.))
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(black().opacity(0.5))
                .on_click(cx.listener(|this, _, _, cx| this.close_report(cx)))
                .child(panel)
                .into_any_element(),
        )
    }
}
