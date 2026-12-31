//! The logo, and the window about the app.

use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::copy::buttons;
use super::folders::small;
use super::{button, clickable};
use crate::about::{Page, VERSION};
use crate::colors::{Colors, LOGO, SMALL_LOGO};
use crate::window::MainWindow;

/// The two folders are drawn one by one, with the colors of the two sides: they are not the same in the dark.
fn logo(files: [&'static str; 2], side: f32, colors: &Colors) -> impl IntoElement + use<> {
    let [back, front] = files;
    let folder = |file, color| svg().path(file).size(px(side)).text_color(color).absolute();
    div()
        .relative()
        .flex_shrink_0()
        .size(px(side))
        .child(folder(back, colors.orange))
        .child(folder(front, colors.blue))
}

impl MainWindow {
    /// At the top left of the window.
    pub fn app_name(&self, colors: &Colors, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        clickable().child(
            div()
                .id("app-name")
                .test_support()
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .child(logo(SMALL_LOGO, 16., colors))
                .child(div().font_weight(FontWeight::SEMIBOLD).child("SleekTwin"))
                .tooltip(|window, cx| Tooltip::new("About SleekTwin").build(window, cx))
                .on_click(cx.listener(|this, _, window, cx| this.open_about(window, cx))),
        )
    }

    pub fn about_window(&self, colors: &Colors, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.is_about {
            return None;
        }
        let title = div()
            .text_size(px(18.))
            .line_height(px(24.))
            .font_weight(FontWeight::SEMIBOLD)
            .child("SleekTwin");
        let head = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .child(logo(LOGO, 52., colors))
            .child(
                div()
                    .text_color(colors.muted)
                    .child(title.text_color(colors.ink))
                    .child(format!("Version {VERSION}"))
                    .child("Copyright © 2026 IcySun Studio"),
            );
        let last = self.reported.last.as_ref();
        let last = last.map(|report| {
            let title = "Last problem".to_string();
            (None, title, report.when(), "See the report")
        });
        let newer = self.updates.newer();
        let versions = match (&newer, self.updates.is_off) {
            (Some(newer), _) => (
                format!("SleekTwin {newer} is available"),
                "The page says what is new. Your folders and settings stay when you install it.",
            ),
            (None, false) => (
                "New versions".to_string(),
                "SleekTwin asks GitHub once a day at most. It says nothing about you or your files.",
            ),
            (None, true) => (
                "New versions".to_string(),
                "SleekTwin never connects to the internet, so it cannot tell you about them.",
            ),
        };
        let tell = Checkbox::new("tell-updates")
            .checked(!self.updates.is_off)
            .label("Tell me about new versions")
            .on_click(cx.listener(|this, _, _, cx| this.flip_updates(cx)));
        // It goes under the first line.
        let mut tell = Some(div().pt(px(6.)).child(tell));
        let pages = [
            (Page::Versions, &versions.0[..], versions.1, "Open the page"),
            (
                Page::Problem,
                "Report a problem",
                "GitHub opens in your browser. Nothing is sent without you.",
                "Open the page",
            ),
            (
                Page::Licenses,
                "Licenses",
                "SleekTwin is free software (GPL 3.0), made with the work of many others.",
                "Open the file",
            ),
        ];
        let pages = pages.map(|(page, title, note, action)| {
            (Some(page), title.to_string(), note.to_string(), action)
        });
        let mut lines = Vec::from(pages);
        // After how to report a problem.
        lines.splice(2..2, last);
        let lines = lines.into_iter().enumerate();
        let lines = lines.map(|(i, (page, title, note, action))| {
            let id: ElementId = match page {
                Some(page) => ("open-page", page as usize).into(),
                None => "open-last-report".into(),
            };
            let open = button(id, action)
                .map(|this| match newer.is_some() && i == 0 {
                    true => this.primary(),
                    false => this.outline(),
                })
                .h(px(32.))
                // So that they all have the same width.
                .w(px(118.))
                .on_click(cx.listener(move |this, _, window, cx| match page {
                    Some(page) => this.open_page(page, cx),
                    None => this.open_report(window, cx),
                }));
            div()
                .py(px(11.))
                .flex()
                .items_center()
                .gap(px(12.))
                .when(i > 0, |this| this.border_t_1().border_color(colors.line))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::MEDIUM).child(title))
                        .child(small(colors).child(note))
                        .children(tell.take()),
                )
                .child(div().flex_shrink_0().child(open))
        });
        let close = button("close-about", "Close")
            .primary()
            .h(px(36.))
            .px(px(20.))
            .on_click(cx.listener(|this, _, _, cx| this.close_about(cx)));
        let panel = div()
            .id("about")
            .test_support()
            .w(px(460.))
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
            .child(head)
            .child(div().flex().flex_col().children(lines))
            .child(buttons().child(close));
        Some(
            div()
                .id("around-about")
                .absolute()
                .inset_0()
                .p(px(24.))
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(black().opacity(0.5))
                .on_click(cx.listener(|this, _, _, cx| this.close_about(cx)))
                .child(panel)
                .into_any_element(),
        )
    }
}
