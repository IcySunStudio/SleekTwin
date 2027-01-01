//! What the main window looks like.

mod about;
mod bar;
pub mod copy;
pub mod delete;
mod details;
pub mod duplicates;
mod folders;
mod pick;
mod picture;
mod report;
mod rows;
mod rules;
pub mod scan;

use gpui_kit::assets::IconName as IconPath;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, IconName, Sizable, TitleBar};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use sleektwin_core::BIN;

use crate::colors::{Colors, START_OVER};
use crate::panels::Panel;
use crate::results::{Results, Tick, Ticked};
use crate::session::Side;
use crate::window::{Change, MainWindow, Mode, Offer, Toast};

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
                            .child(self.headline(layout.right.is_some(), &colors, cx))
                            .child(match (&self.scan, self.answers()) {
                                (_, Some(_)) => self.results(layout, window, &colors, cx),
                                (Some(scan), None) if self.results.is_none() => {
                                    scan::scanning(scan, &colors)
                                }
                                _ => self.start(&colors),
                            })
                            .children(self.toast.as_ref().map(|t| toast(t, &colors, cx))),
                    )
                    .child(
                        self.edge(Panel::Left, &colors, cx)
                            .left(px(layout.left - 4.)),
                    )
                    .children(self.large(&colors, cx))
                    .children(self.rules_window(&colors, cx))
                    .children(self.copy_window(&colors, cx))
                    .children(self.delete_window(&colors, cx))
                    .children(self.about_window(&colors, cx))
                    .children(self.report_window(&colors, cx)),
            )
    }
}

impl MainWindow {
    /// A checkbox of the list. The room around it counts too: it is small.
    fn tick_box(
        &self,
        id: impl Into<ElementId>,
        ticked: Ticked,
        label: String,
        run: impl Fn(&mut Self, &mut Context<Self>) + Clone + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let can_change = ticked.can_change();
        let around = run.clone();
        div()
            .id("around-tick")
            .flex_shrink_0()
            .p(px(8.))
            .m(px(-8.))
            .when(can_change, |this| {
                this.on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    around(this, cx);
                }))
            })
            .child(
                Checkbox::new(id)
                    .checked(ticked.tick() == Tick::All)
                    .indeterminate(ticked.tick() == Tick::Some)
                    .disabled(!can_change)
                    .accessibility_label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        run(this, cx);
                    })),
            )
            .into_any_element()
    }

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
            true => (IconName::Sun, "Light colors".into()),
            false => (IconName::Moon, "Dark colors".into()),
        };
        let button_with = |id, icon, hint: SharedString| {
            let button = Button::new(id).ghost().icon(icon).small();
            button.tooltip(hint.clone()).accessibility_label(hint)
        };
        let newer = self.updates.newer();
        let about: SharedString = match &newer {
            Some(version) => format!("SleekTwin {version} is available").into(),
            None => "About SleekTwin".into(),
        };
        let about = button_with("open-about", IconName::Info, about)
            .on_click(cx.listener(|this, _, window, cx| this.open_about(window, cx)));
        // Only a dot: the user may be in the middle of something.
        let dot = div()
            .id("new-version")
            .test_support()
            .absolute()
            .top(px(2.))
            .right(px(2.))
            .size(px(7.))
            .rounded_full()
            .bg(colors.orange);
        let about = div().relative().child(about).children(newer.map(|_| dot));
        let flip = button_with("colors", icon, hint)
            .on_click(cx.listener(|this, _, window, cx| this.flip_colors(window, cx)));
        TitleBar::new()
            .h(px(44.))
            .pl(px(16.))
            .bg(colors.chrome)
            .border_color(colors.chrome)
            .on_close_window(cx.listener(|this, _, window, cx| {
                if this.may_close(cx) {
                    window.remove_window();
                }
            }))
            .child(
                div()
                    .w(px(left - 24.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.app_name(colors, cx))
                    .when(!self.session.is_empty(), |this| {
                        let start_over = button("start-over", "Start over")
                            .ghost()
                            .icon(Icon::empty().path(START_OVER))
                            .tooltip("Empty both lists. Your files are not touched.")
                            .disabled(self.is_busy())
                            .on_click(cx.listener(|this, _, _, cx| this.start_over(cx)));
                        this.child(clickable().child(start_over))
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .children(self.last_change_line(colors, cx)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(12.))
                    .flex()
                    .gap(px(6.))
                    .child(clickable().child(about))
                    .child(clickable().child(flip)),
            )
    }

    /// The message about it goes away after a few seconds. This stays until something else is done.
    fn last_change_line(&self, colors: &Colors, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (said, change) = self.last_change()?;
        let action = |id, label: String, icon: IconPath| {
            button(id, label)
                .ghost()
                .icon(Icon::empty().path(icon.path()).size(px(15.)))
        };
        let action = match change {
            Change::CanUndo => action("undo-last", "Undo".into(), IconPath::Undo2)
                .tooltip("Ctrl+Z")
                .disabled(self.is_busy())
                .on_click(cx.listener(|this, _, _, cx| this.undo(cx))),
            Change::InBin => action(
                "open-bin-last",
                format!("Open {BIN}"),
                IconPath::ExternalLink,
            )
            .tooltip("Restore the files from there")
            .on_click(cx.listener(|this, _, _, cx| this.open_recycle_bin(cx))),
            Change::InTrash(trash) => action(
                "show-trash-last",
                "Show in folder".into(),
                IconPath::ExternalLink,
            )
            .tooltip("Move the files out of this folder to put them back")
            .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&trash))),
        };
        Some(
            div()
                // In line with the results, away from `Start over`.
                .ml(px(14.))
                .flex()
                .items_center()
                .gap(px(6.))
                .child(clickable().flex_shrink_0().child(action))
                .child(
                    div()
                        .id("last-change")
                        .test_support()
                        .min_w_0()
                        .truncate()
                        .text_color(colors.muted)
                        .child(said.to_string()),
                )
                .into_any_element(),
        )
    }

    /// What the top of the window says, in a few words, then what there is to add.
    pub fn headline_text(&self) -> (String, String) {
        let is_missing = self.mode == Mode::Missing;
        let to_see = match is_missing {
            true => "can to see what is safe to delete.",
            false => "can to see what exists more than once.",
        };
        let is_known = |results: &Results| results.totals().unread == 0;
        match (&self.scan, self.answers(), &self.problem) {
            (Some(scan), Some(results), _) if !is_missing => {
                (results.duplicates_headline().0, scan::note(scan))
            }
            (Some(scan), Some(results), _) if scan.progress.is_answered() && is_known(results) => {
                let (title, note) = results.headline();
                (title, format!("{note} Still looking for duplicates."))
            }
            (Some(scan), Some(results), _) => (results.headline_so_far(), scan::note(scan)),
            (Some(_), None, _) if self.results.is_none() => (
                "Scanning…".into(),
                "You can stop at any time. What has been read is kept.".into(),
            ),
            (None, Some(results), _) if is_missing => results.headline(),
            (None, Some(results), _) => results.duplicates_headline(),
            (None, None, Some(problem)) => ("The scan could not be done".into(), problem.clone()),
            _ if self.session.is_empty() => {
                ("Choose your folders".into(), format!("Then s{to_see}"))
            }
            _ if !self.can_scan() => {
                let side = match self.session.folders(Side::Cleanup).is_empty() {
                    true => Side::Cleanup,
                    false => Side::Reference,
                };
                let title = format!("Add a {} folder", side.name());
                (title, format!("Then s{to_see}"))
            }
            _ if self.last_scan.is_some() => (
                match self.rules_changed {
                    true => "What is ignored has changed".into(),
                    false => "The folders have changed".into(),
                },
                format!("S{to_see} Files already read are not read again."),
            ),
            _ => (
                "Ready to scan".into(),
                "Nothing is changed or deleted by a scan.".into(),
            ),
        }
    }

    /// The two questions that the window answers.
    fn modes(&self, is_wide: bool, colors: &Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let modes = [
            (
                Mode::Missing,
                "mode-missing",
                "Missing files",
                "Is everything in Reference?",
            ),
            (
                Mode::Duplicates,
                "mode-duplicates",
                "Duplicates",
                "What exists more than once?",
            ),
        ];
        let modes = modes.map(|(mode, id, label, question)| {
            let on = self.mode == mode;
            div()
                .id(id)
                .test_support()
                .px(px(12.))
                .py(px(5.))
                .rounded(px(7.))
                .cursor_pointer()
                .map(|this| match on {
                    true => this.bg(colors.card),
                    false => this.hover(|this| this.bg(colors.line)),
                })
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .whitespace_nowrap()
                        .child(label),
                )
                .when(is_wide, |this| {
                    let question = div()
                        .text_size(px(12.))
                        .text_color(colors.muted)
                        .whitespace_nowrap()
                        .child(question);
                    this.child(question)
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.focus.focus(window, cx);
                    this.set_mode(mode, cx);
                }))
        });
        div()
            .flex_shrink_0()
            .p(px(3.))
            .flex()
            .gap(px(2.))
            .rounded(px(9.))
            .bg(colors.chrome)
            .children(modes)
    }

    fn headline(
        &self,
        is_wide: bool,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (title, note) = self.headline_text();
        let answers = self.answers();
        let paused_at = answers.and_then(Results::paused_at);
        // What is left to do is for the other question.
        let is_done = self.mode == Mode::Missing
            && answers.is_some_and(|results| results.totals().unread == 0);
        let band = match &self.scan {
            _ if is_done || answers.is_none() => None,
            Some(scan) if scan.has_results => Some((scan.share_done(), colors.ring)),
            Some(_) => paused_at.map(|done| (done, colors.ring)),
            None => paused_at.map(|done| (done, colors.control_line)),
        };
        div()
            .flex_shrink_0()
            .child(
                div()
                    .h(px(74.))
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(18.))
                    .child(self.modes(is_wide, colors, cx))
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
        let is_missing = self.mode == Mode::Missing;
        let (question, cleanup, reference) = match is_missing {
            true => (
                "Can I delete this folder?",
                "Add the folders you would like to empty.",
                "Add the folders where these files should already be.",
            ),
            false => (
                "What exists more than once?",
                "Add the folders to look into.",
                "Optional. Add the folders whose files are always kept.",
            ),
        };
        steps(
            question,
            [
                Step {
                    color: Some(colors.orange_ink),
                    title: "Cleanup".into(),
                    note: cleanup.into(),
                    is_done: !self.session.folders(Side::Cleanup).is_empty(),
                },
                Step {
                    color: Some(colors.blue_ink),
                    title: "Reference".into(),
                    note: reference.into(),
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
fn steps(question: &'static str, steps: [Step; 3], colors: &Colors) -> AnyElement {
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
                        .child(question),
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
    let link = |id: &'static str, label: &'static str| {
        div()
            .id(id)
            .test_support()
            .flex_shrink_0()
            .cursor_pointer()
            .font_weight(FontWeight::SEMIBOLD)
            .underline()
            .child(label)
    };
    let offer = match &toast.offer {
        Offer::Nothing => None,
        Offer::Undo => {
            let undo = link("undo", "Undo");
            Some(undo.on_click(cx.listener(|this, _, _, cx| this.undo(cx))))
        }
        Offer::Show(path) => {
            let (path, show) = (path.clone(), link("show-saved", "Show in folder"));
            Some(show.on_click(cx.listener(move |this, _, _, cx| {
                this.show_in_folder(&path, cx);
            })))
        }
        Offer::Report => {
            let open = link("open-report", "See the report");
            Some(open.on_click(cx.listener(|this, _, window, cx| this.open_report(window, cx))))
        }
    };
    div()
        .id("toast")
        .test_support()
        .absolute()
        .left(px(16.))
        .bottom(px(62.))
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
        .children(offer)
        // The others leave by themselves, or can be undone.
        .when(matches!(toast.offer, Offer::Report), |this| {
            let close = div()
                .id("close-toast")
                .test_support()
                .flex_shrink_0()
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(Icon::new(IconName::Close).size(px(14.)))
                .on_click(cx.listener(|this, _, _, cx| this.close_toast(cx)));
            this.child(close)
        })
}

fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id)
        .small()
        .h(px(28.))
        .text_size(px(13.))
        .label(label)
}
