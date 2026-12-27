//! The window for what is always ignored, over everything else.

use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Disableable, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sleektwin_core::Rule;
use sleektwin_core::text::{files, several};

use super::button;
use super::folders::small;
use crate::colors::Colors;
use crate::rules::{Draft, Rules, meaning};
use crate::session::Always;
use crate::window::{MainWindow, ScanAction};

/// One of the rules that are there from the start.
struct Default {
    id: &'static str,
    title: &'static str,
    note: String,
    /// How much it leaves out in the results.
    count: Option<String>,
    hint: Option<String>,
    of: fn(&mut Always) -> &mut bool,
}

impl MainWindow {
    pub fn rules_window(&self, colors: &Colors, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rules = self.rules.as_ref()?;
        let subtitle = "These rules apply to every folder. What you ignore for now is on the left, under its \
             folder.";
        let is_late =
            self.rules_changed && self.can_scan() && self.scan_action() == ScanAction::Scan;
        let panel = div()
            .id("rules")
            .test_support()
            .w(px(640.))
            .max_h_full()
            .flex()
            .flex_col()
            .rounded(px(12.))
            .bg(colors.card)
            .shadow_lg()
            .occlude()
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(24.))
                    .pt(px(20.))
                    .pb(px(14.))
                    .child(
                        div()
                            .text_size(px(18.))
                            .line_height(px(24.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Always ignored"),
                    )
                    .child(div().text_color(colors.muted).child(subtitle)),
            )
            .child(
                div()
                    .id("rules-content")
                    // It is as high as its content, and scrolls when the window is too small for it.
                    .flex_1()
                    .min_h_0()
                    .px(px(24.))
                    .pb(px(18.))
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .child(self.new_rule(rules, colors, cx))
                    .child(self.added_rules(rules, colors, cx))
                    .child(self.default_rules(rules, colors, cx))
                    .overflow_y_scrollbar(),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(24.))
                    .py(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .border_t_1()
                    .border_color(colors.line)
                    .child(
                        div()
                            .flex_1()
                            .text_color(colors.muted)
                            .when(is_late, |this| this.child("A new scan is needed.")),
                    )
                    .child(
                        button("close-rules", "Done")
                            .map(|this| match is_late {
                                true => this.outline(),
                                false => this.primary(),
                            })
                            .h(px(36.))
                            .px(px(18.))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_rules(window, cx);
                            })),
                    )
                    .when(is_late, |this| {
                        this.child(
                            button("scan-from-rules", "Scan again")
                                .primary()
                                .h(px(36.))
                                .px(px(18.))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_rules(window, cx);
                                    this.start_scan(cx);
                                })),
                        )
                    }),
            );
        Some(
            div()
                .id("around-rules")
                .absolute()
                .inset_0()
                .p(px(24.))
                .pt(px(48.))
                .occlude()
                .flex()
                // From the top, so that the text field stays in place when the list below gets longer.
                .items_start()
                .justify_center()
                .bg(black().opacity(0.5))
                .on_click(cx.listener(|this, _, window, cx| this.close_rules(window, cx)))
                // A click inside is not a click around.
                .child(panel.on_click(|_, _, cx| cx.stop_propagation()))
                .into_any_element(),
        )
    }

    fn new_rule(&self, rules: &Rules, colors: &Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let path = if cfg!(windows) {
            r"E:\Old"
        } else {
            "/home/you/old"
        };
        let (help, color) = match &rules.draft {
            Draft::Empty => (
                format!(
                    "For example Screenshots, *.tmp or {path}. Or right-click a file in the results."
                ),
                colors.muted,
            ),
            Draft::Refused(why) => (format!("Not possible: {why}."), colors.red_ink),
            Draft::Ready(what) => (what.clone(), colors.ink),
        };
        let is_ready = matches!(rules.draft, Draft::Ready(_));
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&rules.text).text_size(px(13.))),
                    )
                    .child(
                        button("add-rule", "Add")
                            .outline()
                            .h(px(32.))
                            .px(px(18.))
                            .disabled(!is_ready)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_rule(window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .id("rule-help")
                    .test_support()
                    .text_size(px(12.))
                    .text_color(color)
                    .child(help),
            )
    }

    fn added_rules(
        &self,
        rules: &Rules,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let added = self.session.always.added.iter().enumerate();
        let rows = added.map(|(i, text)| {
            let note = Rule::new(text).map_or_else(|why| capitalized(&why), |rule| meaning(&rule));
            let count = rules.counts.as_ref().and_then(|counts| counts.get(i));
            let count = count.map(|count| match count {
                0 => "None in Cleanup".into(),
                count => files(*count),
            });
            let text = text.clone();
            line(colors)
                .child(words(text.clone(), note, colors))
                .child(number(count, colors))
                .child(
                    button(("remove-rule", i), "")
                        .ghost()
                        .icon(IconName::Close)
                        .xsmall()
                        .tooltip("Stop ignoring")
                        .accessibility_label(format!("Stop ignoring {text}"))
                        .on_click(cx.listener(move |this, _, _, cx| this.remove_rule(&text, cx))),
                )
                .into_any_element()
        });
        let mut rows: Vec<AnyElement> = rows.collect();
        if rows.is_empty() {
            let nothing = line(colors).text_color(colors.muted).child("Nothing yet");
            rows.push(nothing.into_any_element());
        }
        section(
            "Added by you.",
            "Not checked, and never deleted.",
            rows,
            colors,
        )
    }

    fn default_rules(
        &self,
        rules: &Rules,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let results = self.results.as_ref();
        let count = |count: usize, what: String| match count {
            0 => "None here".to_string(),
            _ => what,
        };
        let folders = results.map(|r| r.report().system_folders);
        let hidden = results.map(|r| r.report().hidden_files);
        let leftovers = results.map(|r| r.totals().leftovers);
        let shown = rules.system.len().min(3);
        let mut system = rules.system[..shown].join(", ");
        if let others @ 1.. = rules.system.len() - shown {
            system += &format!(" and {}", several(others, "other"));
        }
        let defaults = [
            Default {
                id: "ignore-system",
                title: "System and program folders",
                note: format!("{system}. Never deleted. A copy there does not count."),
                count: folders.map(|n| count(n, several(n, "folder"))),
                hint: Some(rules.system.join("\n")),
                of: |always| &mut always.system,
            },
            Default {
                id: "ignore-hidden",
                title: "Hidden folders, such as .git",
                note: "Only in Duplicates. Mostly files of programs and projects.".into(),
                count: hidden.map(|n| count(n, files(n))),
                hint: None,
                of: |always| &mut always.hidden,
            },
            Default {
                id: "ignore-leftovers",
                title: "Thumbs.db, desktop.ini, .DS_Store",
                note: "Made by Windows and macOS. They go with their folder.".into(),
                count: leftovers.map(|n| count(n, files(n))),
                hint: None,
                of: |always| &mut always.leftovers,
            },
        ];
        let rows = defaults.map(|default| {
            let of = default.of;
            let is_on = *of(&mut self.session.always.clone());
            let count = match is_on {
                true => default.count,
                false => Some("Off".into()),
            };
            line(colors)
                .child(
                    Checkbox::new(default.id)
                        .checked(is_on)
                        .accessibility_label(format!("Ignore {}", default.title))
                        .when_some(default.hint, |this, hint| this.tooltip(hint))
                        .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                            let checked = *checked;
                            this.change_rules(cx, |always| *of(always) = checked);
                        })),
                )
                .child(words(default.title.into(), default.note, colors))
                .child(number(count, colors))
                .into_any_element()
        });
        section(
            "By default.",
            "Untick a line to check these files too. A folder you add yourself is always checked.",
            rows.into(),
            colors,
        )
    }
}

fn section(
    title: &'static str,
    note: &'static str,
    rows: Vec<AnyElement>,
    colors: &Colors,
) -> impl IntoElement + use<> {
    div()
        .child(
            div()
                .pb(px(6.))
                .flex()
                .gap(px(5.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().flex_1().text_color(colors.muted).child(note)),
        )
        .children(rows)
}

fn line(colors: &Colors) -> Div {
    div()
        .py(px(8.))
        .flex()
        .items_center()
        .gap(px(12.))
        .border_t_1()
        .border_color(colors.line)
}

fn words(title: String, note: String, colors: &Colors) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .child(div().font_weight(FontWeight::MEDIUM).child(title))
        .child(small(colors).child(note))
}

fn number(count: Option<String>, colors: &Colors) -> impl IntoElement {
    let has_some = count
        .as_ref()
        .is_some_and(|text| text.starts_with(|c: char| c.is_ascii_digit()));
    div()
        .flex_shrink_0()
        .when(!has_some, |this| this.text_color(colors.muted))
        .children(count)
}

pub fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}
