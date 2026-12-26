//! What the main window looks like.

mod details;
mod folders;
mod picture;
mod rows;
pub mod scan;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Icon, IconName, Sizable, TitleBar};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::colors::{Colors, START_OVER};
use crate::panels::Panel;
use crate::results::Results;
use crate::session::Side;
use crate::window::{MainWindow, Toast};

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(cx);
        let layout = self.layout(window);
        self.prepare(layout, cx);
        div()
            .id("main")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.chrome)
            .text_color(colors.ink)
            .text_size(px(13.))
            .line_height(px(18.))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.press(&event.keystroke, window, cx);
            }))
            // Here, because the mouse can go faster than the side it moves.
            .on_mouse_move(cx.listener(|this, event, window, cx| this.resize(event, window, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.stop_resizing(cx)),
            )
            .child(self.title_bar(layout.left, &colors, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .flex()
                    .child(self.folders(layout.left, &colors, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .relative()
                            .flex()
                            .flex_col()
                            .bg(colors.card)
                            .rounded_tl(px(10.))
                            .child(self.headline(&colors))
                            .child(match (&self.scan, &self.results) {
                                (_, Some(_)) => self.results(layout, window, &colors, cx),
                                (Some(scan), None) => scan::scanning(scan, &colors),
                                (None, None) => self.start(&colors),
                            })
                            .children(self.toast.as_ref().map(|t| toast(t, &colors, cx))),
                    )
                    .child(
                        self.edge(Panel::Left, &colors, cx)
                            .left(px(layout.left - 4.)),
                    )
                    .children(self.large(&colors, cx)),
            )
    }
}

impl MainWindow {
    /// Where the mouse can take a side to change its width.
    fn edge(&self, panel: Panel, colors: &Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = match panel {
            Panel::Left => "resize-left",
            Panel::Right => "resize-right",
        };
        let is_moving = self.resizing.is_some_and(|moving| moving.panel == panel);
        let line = div().w(px(2.)).h_full().mx_auto();
        div()
            .id(id)
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(8.))
            .occlude()
            .cursor_col_resize()
            .group(id)
            .child(match is_moving {
                true => line.bg(colors.ring),
                false => line.group_hover(id, |line| line.bg(colors.control_line)),
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, window, cx| {
                    this.start_resizing(panel, event, window, cx);
                }),
            )
    }

    fn title_bar(&self, left: f32, colors: &Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let (icon, hint) = match cx.theme().is_dark() {
            true => (IconName::Sun, "Light colors"),
            false => (IconName::Moon, "Dark colors"),
        };
        TitleBar::new()
            .h(px(44.))
            .pl(px(16.))
            .bg(colors.chrome)
            .border_color(colors.chrome)
            .child(
                div()
                    .w(px(left - 24.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("SleekTwin"))
                    .when(!self.session.is_empty(), |this| {
                        let start_over = button("start-over", "Start over")
                            .ghost()
                            .icon(Icon::empty().path(START_OVER))
                            .tooltip("Empty both lists. Your files are not touched.")
                            .on_click(cx.listener(|this, _, _, cx| this.start_over(cx)));
                        this.child(clickable().child(start_over))
                    }),
            )
            .child(
                div().flex_1().flex().justify_end().px(px(12.)).child(
                    clickable().child(
                        Button::new("colors")
                            .ghost()
                            .icon(icon)
                            .small()
                            .tooltip(hint)
                            .accessibility_label(hint)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.flip_colors(window, cx)),
                            ),
                    ),
                ),
            )
    }

    fn headline(&self, colors: &Colors) -> impl IntoElement + use<> {
        let (title, note) = match (&self.scan, &self.results, &self.problem) {
            (Some(scan), Some(results), _) => (results.headline_so_far(), scan::note(scan)),
            (Some(_), None, _) => (
                "Scanning…".into(),
                "You can stop at any time. What has been read is kept.".into(),
            ),
            (None, Some(results), _) => results.headline(),
            (None, None, Some(problem)) => ("The scan could not be done".into(), problem.clone()),
            (None, None, None) if self.session.is_empty() => (
                "Choose your folders".into(),
                "Then scan to see what is safe to delete.".into(),
            ),
            (None, None, None) if !self.can_scan() => {
                let side = match self.session.folders(Side::Cleanup).is_empty() {
                    true => Side::Cleanup,
                    false => Side::Reference,
                };
                let title = format!("Add a {} folder", side.name());
                (title, "Then scan to see what is safe to delete.".into())
            }
            (None, None, None) if self.last_scan.is_some() => (
                "The folders have changed".into(),
                "Scan to see what is safe to delete. Files already read are not read again.".into(),
            ),
            (None, None, None) => (
                "Ready to scan".into(),
                "Nothing is changed or deleted by a scan.".into(),
            ),
        };
        let paused_at = self.results.as_ref().and_then(Results::paused_at);
        let band = match &self.scan {
            Some(scan) if scan.has_results => Some((scan.share_done(), colors.ring)),
            Some(_) => paused_at.map(|done| (done, colors.ring)),
            None => paused_at.map(|done| (done, colors.control_line)),
        };
        div()
            .flex_shrink_0()
            .child(
                div()
                    .h(px(74.))
                    .px(px(20.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .id("headline")
                                    .test_support()
                                    .text_size(px(18.))
                                    .line_height(px(24.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(title),
                            )
                            .child(div().text_color(colors.muted).truncate().child(note)),
                    ),
            )
            .child(
                div()
                    .relative()
                    .h(px(1.))
                    .bg(colors.line)
                    // Over the space above, so that nothing moves when it goes away.
                    .children(band.map(|(done, color)| scan::band(done, color))),
            )
    }

    fn start(&self, colors: &Colors) -> AnyElement {
        steps(
            [
                Step {
                    color: Some(colors.orange_ink),
                    title: "Cleanup".into(),
                    note: "Add the folders you would like to empty.".into(),
                    is_done: !self.session.folders(Side::Cleanup).is_empty(),
                },
                Step {
                    color: Some(colors.blue_ink),
                    title: "Reference".into(),
                    note: "Add the folders where these files should already be.".into(),
                    is_done: !self.session.folders(Side::Reference).is_empty(),
                },
                Step {
                    color: None,
                    title: "Scan".into(),
                    note: "Files are compared by content, whatever their names and folders.".into(),
                    is_done: false,
                },
            ],
            colors,
        )
    }
}

/// Around a button of the title bar. On Windows, everything else there moves the window, and takes the
/// clicks for that.
fn clickable() -> Div {
    div().occlude()
}

struct Step {
    color: Option<Hsla>,
    title: SharedString,
    note: SharedString,
    is_done: bool,
}

/// The three steps, in the middle of the window.
fn steps(steps: [Step; 3], colors: &Colors) -> AnyElement {
    let step = |(i, step): (usize, Step)| {
        let color = step.color.unwrap_or(colors.gray_ink);
        div()
            .flex()
            .gap(px(14.))
            .child(
                div()
                    .size(px(26.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(color)
                    .text_color(colors.card)
                    .font_weight(FontWeight::SEMIBOLD)
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|this| match step.is_done {
                        true => this.child(Icon::new(IconName::Check).size(px(14.))),
                        false => this.child(format!("{}", i + 1)),
                    }),
            )
            .child(
                div()
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(step.color.unwrap_or(colors.ink))
                            .child(step.title),
                    )
                    .child(div().text_color(colors.muted).child(step.note)),
            )
    };
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(450.))
                .flex()
                .flex_col()
                .gap(px(22.))
                .child(
                    div()
                        .text_size(px(22.))
                        .line_height(px(28.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Can I delete this folder?"),
                )
                .children(steps.into_iter().enumerate().map(step))
                .child(
                    div()
                        .text_color(colors.muted)
                        .child("Nothing is changed or deleted until you confirm."),
                ),
        )
        .into_any_element()
}

fn toast(toast: &Toast, colors: &Colors, cx: &mut Context<MainWindow>) -> impl IntoElement {
    div()
        .id("toast")
        .test_support()
        .absolute()
        .left(px(16.))
        .bottom(px(44.))
        .max_w(px(640.))
        .px(px(14.))
        .py(px(9.))
        .flex()
        .gap(px(14.))
        .rounded(px(8.))
        .bg(colors.strong)
        .text_color(colors.strong_ink)
        .shadow_lg()
        .occlude()
        .child(div().min_w_0().child(toast.text.clone()))
        .when(toast.can_undo, |this| {
            this.child(
                div()
                    .id("undo")
                    .test_support()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .font_weight(FontWeight::SEMIBOLD)
                    .underline()
                    .child("Undo")
                    .on_click(cx.listener(|this, _, _, cx| this.undo(cx))),
            )
        })
}

fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id)
        .small()
        .h(px(28.))
        .text_size(px(13.))
        .label(label)
}
