//! The left side: the chosen folders, what is ignored in them, and the button that scans.

use std::path::{Path, PathBuf};

use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Disableable, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sleektwin_core::text::{files, size};

use super::button;
use crate::colors::{Colors, FOLDER};
use crate::session::{Chosen, Effect, Side, name};
use crate::window::{MainWindow, Mode, ScanAction};

/// The height of what an empty side shows under its name.
const EMPTY: Pixels = px(56.);

impl MainWindow {
    pub fn folders(&self, width: f32, colors: &Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dropping = cx.has_active_drag();
        div()
            .w(px(width))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .child(
                div().flex_1().min_h_0().child(
                    div()
                        .id("folders")
                        .size_full()
                        .flex()
                        .flex_col()
                        .px(px(8.))
                        .gap(px(8.))
                        .children(Side::BOTH.map(|side| self.side(side, is_dropping, colors, cx)))
                        .child(self.left_out(colors, cx))
                        .overflow_y_scrollbar(),
                ),
            )
            // Not with the folders: in a small window, it would be out of sight.
            .children(self.trash_card(colors, cx))
            .child(self.scan_button(colors, cx))
    }

    /// What is left to delete by hand. The drive has no more room until this is done.
    fn trash_card(&self, colors: &Colors, cx: &mut Context<Self>) -> Option<AnyElement> {
        let left = &self.trashes.left;
        if left.is_empty() {
            return None;
        }
        let bytes = left.iter().map(|(_, left)| left.bytes).sum();
        let these = if left.len() == 1 {
            "this folder"
        } else {
            "these folders"
        };
        let folders = left.iter().enumerate().map(|(i, (trash, left))| {
            let around = trash.shown.parent().unwrap_or(&trash.shown);
            let shown = trash.shown.clone();
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_color(colors.ink)
                .child(icon(FOLDER, colors.orange))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name(&trash.shown)),
                        )
                        .child(small(colors).truncate().child(around.display().to_string()))
                        .child(small(colors).truncate().child(files(left.files as usize))),
                )
                .child(
                    button(("show-left", i), "Show")
                        .outline()
                        .tooltip("Show in folder")
                        .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&shown))),
                )
        });
        let card = div()
            .id("trash-left")
            .test_support()
            .mx(px(16.))
            .mt(px(8.))
            .px(px(12.))
            .py(px(10.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(6.))
            .rounded(px(8.))
            .bg(colors.orange_soft)
            .text_color(colors.orange_ink)
            .child(
                div()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{} not freed yet", size(bytes))),
                    )
                    .child(
                        small(colors)
                            .text_color(colors.orange_ink)
                            .child(format!("Delete {these} yourself:")),
                    ),
            )
            .children(folders);
        Some(card.into_any_element())
    }

    fn side(
        &self,
        side: Side,
        is_dropping: bool,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (line, ink, soft) = colors.side(side);
        let folders = self.session.folders(side);
        let (id, add, hint) = match side {
            Side::Cleanup => (
                "cleanup",
                "add-cleanup",
                "Folders to empty, e.g. phone backups",
            ),
            Side::Reference => (
                "reference",
                "add-reference",
                match self.mode {
                    Mode::Missing => "Nothing is ever deleted here.",
                    Mode::Duplicates => "Optional. Nothing is ever deleted here.",
                },
            ),
        };
        let effects = match &self.drop {
            Some(drop) if is_dropping && drop.side == side => &drop.effects[..],
            _ => &[],
        };
        // Said on the card of that folder, not under the whole side.
        let ignored_in = match effects {
            [Effect::Ignore { folder }, ..] => Some(*folder),
            _ => None,
        };
        let cards = folders.iter().enumerate().map(|(i, folder)| {
            let note = (ignored_in == Some(i))
                .then(|| drop_note(side, effects, ink, soft).into_any_element());
            self.card(side, i, folder, note, colors, cx)
        });
        let cards: Vec<_> = cards.collect();
        let note = match effects {
            [] | [Effect::Ignore { .. }, ..] => None,
            effects => Some(
                // As high as the hint it replaces. A lower one would move the section away from the
                // mouse, which brings the hint back, and so on.
                div()
                    .when(folders.is_empty(), |this| this.min_h(EMPTY))
                    .flex()
                    .flex_col()
                    .child(drop_note(side, effects, ink, soft)),
            ),
        };
        div()
            .id(id)
            .test_support()
            .flex_shrink_0()
            .p(px(6.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(10.))
            .border_2()
            .border_dashed()
            .border_color(if is_dropping { line } else { colors.chrome })
            .on_drag_move(cx.listener(
                move |this, event: &DragMoveEvent<ExternalPaths>, window, cx| {
                    // GPUI ignores a drop when the last input is a key, and a drag from another app does
                    // not change that. Moving the mouse does.
                    if window.last_input_was_keyboard() {
                        let mouse = PlatformInput::MouseMove(event.event.clone());
                        window.defer(cx, |window, cx| {
                            window.dispatch_event(mouse, cx);
                        });
                    }
                    match event.bounds.contains(&event.event.position) {
                        true => this.hover_drop(side, &event.drag(cx).clone(), cx),
                        false => this.leave_drop(side, cx),
                    }
                },
            ))
            .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                this.drop = None;
                this.add_folders(side, paths.paths(), crate::session::How::Drop, cx);
            }))
            .child(
                div()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ink)
                                    .child(side.name()),
                            )
                            .child(
                                button(add, "Add")
                                    .outline()
                                    .icon(IconName::Plus)
                                    .accessibility_label(format!("Add a folder to {}", side.name()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.choose_folders(side, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(colors.muted)
                            .truncate()
                            .child(hint),
                    ),
            )
            .children(cards)
            .when(folders.is_empty() && note.is_none(), |this| {
                this.child(
                    div()
                        .h(EMPTY)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.))
                        .text_color(colors.muted)
                        .when(!is_dropping, |this| {
                            this.border_1()
                                .border_dashed()
                                .border_color(colors.control_line)
                        })
                        .child("Drop folders here"),
                )
            })
            .children(note)
    }

    fn card(
        &self,
        side: Side,
        i: usize,
        folder: &Chosen,
        note: Option<AnyElement>,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (color, ink, _) = colors.side(side);
        let id = |what: &str| SharedString::from(format!("{what}-{}-{i}", side.name()));
        let parent = folder.shown.parent().map(|p| p.display().to_string());
        let choose =
            cx.listener(move |this, _: &ClickEvent, _, cx| this.choose_ignored(side, i, cx));
        let choose_too = cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.choose_ignored(side, i, cx);
        });
        div()
            .id(id("card"))
            .test_support()
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(8.))
            .bg(colors.card)
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(icon(FOLDER, color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(folder.name()),
                            )
                            .child(small(colors).truncate().child(parent.unwrap_or_default()))
                            .children(
                                self.folder_numbers(side, &folder.real)
                                    .map(|numbers| small(colors).child(numbers)),
                            ),
                    )
                    .child(
                        button(id("remove"), "")
                            .ghost()
                            .icon(IconName::Close)
                            .xsmall()
                            .tooltip(format!("Remove from {}", side.name()))
                            .accessibility_label(format!(
                                "Remove {} from {}",
                                folder.name(),
                                side.name()
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_folder(side, i, cx);
                            })),
                    ),
            )
            .child(div().h(px(1.)).bg(colors.line))
            .map(|this| match folder.ignored.is_empty() {
                true => this.child(
                    div()
                        .id(id("ignore"))
                        .test_support()
                        .cursor_pointer()
                        .text_color(colors.muted)
                        .hover(|this| this.text_color(colors.ink))
                        .child("+ Ignore a subfolder…")
                        .on_click(choose),
                ),
                false => this
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ink)
                                    .child("Ignored"),
                            )
                            .child(
                                button(id("ignore"), "Add")
                                    .outline()
                                    .icon(IconName::Plus)
                                    .h(px(24.))
                                    .tooltip("Ignore a subfolder, for now")
                                    .on_click(choose_too),
                            ),
                    )
                    .children(
                        self.ignored_entries(side, folder)
                            .into_iter()
                            .enumerate()
                            .map(|(k, entry)| {
                                let paths = entry.paths;
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(div().truncate().child(entry.name))
                                            .child(small(colors).truncate().child(entry.note)),
                                    )
                                    .child(
                                        button(id(&format!("stop-ignoring-{k}")), "")
                                            .ghost()
                                            .icon(IconName::Close)
                                            .xsmall()
                                            .tooltip("Stop ignoring")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.stop_ignoring(side, i, &paths, cx);
                                            })),
                                    )
                            }),
                    ),
            })
            .children(note)
            .into_any_element()
    }

    /// The number and the size of its files, once they are known.
    fn folder_numbers(&self, side: Side, real: &Path) -> Option<String> {
        let results = self.results.as_ref()?;
        let report = results.report();
        let (count, bytes) = match side {
            Side::Cleanup => {
                let totals = results.root_totals(real)?;
                if totals.files + totals.ignored + totals.system == 0 {
                    return Some("Empty".into());
                }
                (totals.files, totals.bytes)
            }
            Side::Reference => {
                if results.is_not_scanned(real) {
                    return Some("Not scanned yet".into());
                }
                let i = report.reference.iter().position(|r| r == real)?;
                report.reference_totals[i]
            }
        };
        Some(format!("{}, {}", files(count), size(bytes)))
    }

    /// Each ignored folder, then all the ignored files together.
    fn ignored_entries(&self, side: Side, folder: &Chosen) -> Vec<Entry> {
        let count = |path: &Path| {
            let results = self.results.as_ref().filter(|_| side == Side::Cleanup)?;
            Some(files(results.ignored_at(&folder.real.join(path))))
        };
        let (single, folders): (Vec<_>, Vec<_>) = folder.ignored.iter().partition(|i| i.is_file);
        let place = |path: &Path| {
            let parent = path.parent().filter(|p| *p != Path::new(""));
            parent.map(|parent| parent.display().to_string())
        };
        let mut entries: Vec<Entry> = folders
            .into_iter()
            .map(|ignored| {
                let notes = [place(&ignored.path), count(&ignored.path)];
                let notes: Vec<String> = notes.into_iter().flatten().collect();
                Entry {
                    name: name(&ignored.path),
                    note: match notes.is_empty() {
                        true => "Subfolder".into(),
                        false => notes.join(" · "),
                    },
                    paths: vec![ignored.path.clone()],
                }
            })
            .collect();
        if !single.is_empty() {
            let mut places: Vec<String> = single.iter().filter_map(|i| place(&i.path)).collect();
            places.sort_unstable();
            places.dedup();
            entries.push(Entry {
                name: match &single[..] {
                    [only] => name(&only.path),
                    several => files(several.len()),
                },
                note: match places.is_empty() {
                    true => "In this folder".into(),
                    false => places.join(", "),
                },
                paths: single.iter().map(|i| i.path.clone()).collect(),
            });
        }
        entries
    }

    /// What has no answer. It must stay visible, and so must the rules: one of them can be months old.
    fn left_out(&self, colors: &Colors, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let added = &self.session.always.added;
        let rules = match added.is_empty() {
            true => "Nothing added by you".into(),
            false => format!("Always: {}", added.join(", ")),
        };
        let with_hidden = self.mode == Mode::Duplicates;
        let count = self.answers();
        let count = count.and_then(|results| self.ignored_note(results, with_hidden));
        div()
            .flex_shrink_0()
            .px(px(8.))
            .pt(px(6.))
            .pb(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Ignored"),
                    )
                    .child(
                        button("edit-rules", "Edit")
                            .outline()
                            .accessibility_label("Edit what is always ignored")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_rules(String::new(), window, cx);
                            })),
                    ),
            )
            .child(small(colors).truncate().child(rules))
            .children(count.map(|count| small(colors).child(count)))
    }

    /// Always at the same place, whatever it does.
    fn scan_button(&self, colors: &Colors, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let action = self.scan_action();
        let (id, label, icon) = match action {
            ScanAction::Scan => ("scan", "Scan", None),
            ScanAction::Stop => ("stop", "Stop", None),
            ScanAction::Pause => ("pause", "Pause", Some(IconName::Pause)),
            ScanAction::Resume => ("resume", "Resume", Some(IconName::Play)),
            ScanAction::ScanAgain => ("scan", "Scan again", None),
        };
        let stops = matches!(action, ScanAction::Stop | ScanAction::Pause);
        let ready = stops || self.can_scan();
        let note = match (&self.last_scan, action) {
            (Some(time), ScanAction::ScanAgain) => {
                let is_today = time.date() == jiff::ZonedDateTime::now().date();
                let day = if is_today { "today" } else { "%b %-d" };
                time.strftime(&format!("Last scan {day} at %H:%M"))
                    .to_string()
            }
            _ => String::new(),
        };
        div()
            .flex_shrink_0()
            .p(px(16.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(
                button(id, label)
                    .map(|this| match ready && action == ScanAction::Scan {
                        true => this.primary(),
                        false => this.outline(),
                    })
                    .when_some(icon, |this, icon| this.icon(icon))
                    .w_full()
                    .h(px(38.))
                    .disabled(!ready)
                    .when(!stops, |this| this.tooltip("F5"))
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        // The second click of a double click is not for the button that takes its place.
                        match event.click_count() {
                            2.. => {}
                            _ if stops => this.stop_scan(cx),
                            _ => this.start_scan(cx),
                        }
                    })),
            )
            .child(small(colors).h(px(18.)).child(note))
    }
}

struct Entry {
    name: String,
    note: String,
    paths: Vec<PathBuf>,
}

/// What would happen, before the user lets go.
fn drop_note(side: Side, effects: &[Effect], ink: Hsla, soft: Hsla) -> impl IntoElement + use<> {
    let all = |is: fn(&Effect) -> bool| effects.iter().all(is);
    let it = if effects.len() == 1 { "it" } else { "them" };
    let (before, strong, after) = if let [Effect::Nothing(why), ..] = effects
        && all(|e| matches!(e, Effect::Nothing(_)))
    {
        (why.clone(), String::new(), "")
    } else if all(|e| matches!(e, Effect::Ignore { .. })) {
        (
            "Already in this folder. ".into(),
            format!("Drop to ignore {it}."),
            "",
        )
    } else if all(|e| matches!(e, Effect::Add)) {
        (
            String::new(),
            format!("Drop to add {it} to {}.", side.name()),
            "",
        )
    } else if all(|e| matches!(e, Effect::AddAndIgnore { .. })) {
        let strong = format!("Drop to add {it} to Reference.");
        (String::new(), strong, " It will be ignored in Cleanup.")
    } else {
        let strong = format!("Drop to add them to {}.", side.name());
        let after = match effects.iter().any(|e| matches!(e, Effect::Ignore { .. })) {
            true => " Those already inside a chosen folder will be ignored.",
            false => " Some of them are already there, or cannot be added.",
        };
        (String::new(), strong, after)
    };
    let bold = before.len()..before.len() + strong.len();
    let text = format!("{before}{strong}{after}");
    let style = HighlightStyle {
        font_weight: Some(FontWeight::SEMIBOLD),
        ..HighlightStyle::default()
    };
    div()
        .id("drop-note")
        .test_support()
        .flex_1()
        .flex()
        .flex_col()
        .justify_center()
        .p(px(10.))
        .rounded(px(6.))
        .bg(soft)
        .text_color(ink)
        .child(StyledText::new(text).with_highlights([(bold, style)]))
}

pub fn small(colors: &Colors) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(colors.muted)
}

pub fn icon(path: &'static str, color: Hsla) -> Svg {
    svg()
        .path(path)
        .size(px(18.))
        .flex_shrink_0()
        .text_color(color)
}
