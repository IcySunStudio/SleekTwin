//! The right side: the selected folder or file, and where its copies are.

use std::path::{Path, PathBuf};
use std::slice::from_ref;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Disableable, Icon, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sleektwin_core::text::{files, number, several, size};
use sleektwin_core::{Doubt, ONLY_ONLINE, Status, Suspect};

use super::button;
use super::folders::{icon, small};
use super::rows::{date, file_icon};
use super::rules::capitalized;
use crate::colors::{Colors, FOLDER};
use crate::delete::What;
use crate::preview::{Picture, Preview};
use crate::results::{Item, place};
use crate::session::{Side, name};
use crate::window::MainWindow;

/// How many other copies are listed at first, then after a click. Some tiny files exist thousands of times.
const FEW_COPIES: usize = 3;
const MANY_COPIES: usize = 100;

impl MainWindow {
    pub fn details(
        &self,
        width: f32,
        window: &Window,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // Without the line and the margins.
        let room = width - 33.;
        let picture = self
            .selected
            .and_then(|item| self.picture(item, room, window, colors, cx));
        let content = self
            .selected
            .and_then(|item| self.item_details(item, colors, cx));
        div()
            .w(px(width))
            .flex_shrink_0()
            .border_l_1()
            .border_color(colors.line)
            .child(
                div()
                    .id("details")
                    .size_full()
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .children(picture)
                    .children(content.into_iter().flatten())
                    .overflow_y_scrollbar(),
            )
    }

    fn item_details(
        &self,
        item: Item,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        if !matches!(item, Item::Folder(_) | Item::File(_)) {
            return self.duplicates_details(item, colors, cx);
        }
        let results = self.results.as_ref()?;
        let path = results.path(item);
        let twin = results.twin(item, &self.session);
        let mut note = String::new();
        let mut note_color = colors.muted;
        let mut suspect = None;
        let title = match item {
            Item::Folder(folder) => {
                let totals = results.folder(folder).totals;
                let kept: Vec<String> = results.reference_inside(folder).map(name).collect();
                if !kept.is_empty() && !results.is_kept(item) {
                    let kept = kept.join(", ");
                    note = format!("Do not delete it whole: {kept} is in Reference.");
                    note_color = colors.red_ink;
                } else if totals.ignored > 0 && totals.files > 0 {
                    note = format!("{} ignored", files(totals.ignored));
                    note_color = colors.orange_ink;
                }
                let picture = icon(FOLDER, colors.muted).size(px(24.)).into_any_element();
                // Only the size of what was checked is known.
                let kind = match totals.files {
                    0 => "Folder".into(),
                    _ => format!("Folder, {}", size(totals.bytes)),
                };
                title(picture, name(path), kind, colors)
            }
            Item::File(id) => {
                let file = results.file(id);
                let missing = results.missing_note(id);
                let modified = file.modified.map(|time| format!("Modified {}", date(time)));
                let modified = modified.unwrap_or_default();
                let more = match &file.status {
                    Status::Missing => &missing,
                    Status::SameFile(_) => {
                        "Reference shows this very file: deleting it deletes both."
                    }
                    Status::CantTell(Doubt::NotRead(reason)) => without_code(reason),
                    Status::CantTell(Doubt::CouldBe(file)) => {
                        suspect = Some(file.clone());
                        "Could not be compared."
                    }
                    Status::Unread => {
                        "Looks identical to a file in Reference. Not read in full yet."
                    }
                    Status::Ignored(_) => "Not checked, may be your only copy.",
                    Status::Leftover(_) => "Made by the system, goes with its folder.",
                    Status::System(_) if results.is_own_trash(item) => {
                        "Not checked. Delete this folder yourself to free the space."
                    }
                    Status::System(_) => "Not checked, and never deleted.",
                    Status::Empty => "Empty, nothing to lose.",
                    Status::Safe(_) => "",
                };
                note = match more.is_empty() || modified.is_empty() {
                    true => format!("{modified}{more}"),
                    false => format!("{modified}. {}", capitalized(more)),
                };
                if let Status::Missing | Status::SameFile(_) | Status::CantTell(_) = &file.status {
                    note_color = colors.red_ink;
                }
                if let Status::System(_) = &file.status {
                    let picture = icon(FOLDER, colors.muted).size(px(24.)).into_any_element();
                    let kind = match results.is_own_trash(item) {
                        true => "Files that you have deleted",
                        false => "System folder",
                    };
                    let title = title(picture, name(path), kind.into(), colors);
                    return Some(self.system_details(path, title, note, colors, cx));
                }
                let kind = path.extension().map(|e| e.to_string_lossy().to_uppercase());
                let mut kind = kind.map_or("File".into(), |kind| format!("{kind} file"));
                kind += &format!(", {}", size(file.size));
                if let Preview::Ready(Picture {
                    size: Some((width, height)),
                    ..
                }) = self.previews.get(path)
                {
                    kind += &format!(", {width} × {height}");
                }
                self.file_title(path, kind, colors)
            }
            _ => return None,
        };
        let mut parts = vec![title];
        parts.extend(self.share_found(item, colors));
        let shown = self.session.shown(path);
        let here = Location {
            index: 0,
            side: Side::Cleanup,
            title: "Cleanup",
            text: shown.display().to_string(),
            note,
            note_color,
            path: Some(path.to_path_buf()),
            bin: self.bin_action(item),
        };
        parts.push(here.draw(self, colors, cx));
        if let Some(suspect) = suspect {
            let there = Location {
                index: 0,
                side: Side::Reference,
                title: "Reference, same size",
                text: self.session.shown(&suspect.path).display().to_string(),
                note: why_not_read(&suspect),
                note_color: colors.orange_ink,
                path: Some(suspect.path.clone()),
                bin: None,
            };
            parts.push(there.draw(self, colors, cx));
        }
        if !twin.name.is_empty() {
            let text = match &twin.path {
                Some(path) => self.session.shown(path).display().to_string(),
                None => twin.name,
            };
            let (words, color) = match (&item, twin.differs.is_empty()) {
                (Item::Folder(_), true) => (capitalized(&twin.note), colors.muted),
                (Item::Folder(_), false) => {
                    let words = format!("{}, {}", twin.note, twin.differs);
                    (capitalized(&words), colors.orange_ink)
                }
                (_, true) => ("Same content, same name".into(), colors.muted),
                (_, false) => ("Same content, name differs".into(), colors.orange_ink),
            };
            let there = Location {
                index: 0,
                side: Side::Reference,
                title: "Reference, always kept",
                text,
                note: words,
                note_color: color,
                path: twin.path,
                bin: None,
            };
            parts.push(there.draw(self, colors, cx));
        }
        parts.extend(self.other_copies(item, twin.others, colors, cx));
        let missing = results.count_missing(item);
        if missing > 0 && self.can_copy() {
            let label = match item {
                Item::File(_) => "Copy to Reference…".into(),
                _ => format!("Copy {}…", several(missing, "missing file")),
            };
            parts.push(
                button("copy-selected", label)
                    .outline()
                    .h(px(34.))
                    .w_full()
                    .border_color(colors.blue_ink)
                    .text_color(colors.blue_ink)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_copy(Some(item), window, cx);
                    }))
                    .into_any_element(),
            );
        }
        if let Some((folder, inside)) = self.ignored_by(item) {
            parts.push(
                button("stop-ignoring", format!("Stop ignoring {}", name(&inside)))
                    .outline()
                    .h(px(34.))
                    .w_full()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.stop_ignoring(Side::Cleanup, folder, from_ref(&inside), cx);
                    }))
                    .into_any_element(),
            );
        } else if let Some(rule) = self.rule_of(item) {
            parts.push(
                button("show-rules", format!("Always ignored: {rule}"))
                    .outline()
                    .h(px(34.))
                    .w_full()
                    .tooltip("Edit what is always ignored")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_rules(String::new(), window, cx);
                    }))
                    .into_any_element(),
            );
        } else {
            parts.extend(self.ignore_button(item, cx));
        }
        Some(parts)
    }

    /// With dots when a window opens first. It says how many files go when this is not all of them.
    pub fn bin_label(&self, what: What) -> String {
        let Some(results) = &self.results else {
            return String::new();
        };
        let goal = match what {
            What::Ticked => self.ticks.goal,
            // `Anyway` is only for a folder or a file.
            What::Safe(item) | What::Anyway(item) => results.goal_of(item, false),
        };
        let (words, dots) = match what {
            What::Ticked | What::Anyway(Item::File(_)) => ("Move".into(), "…"),
            What::Safe(item) => {
                let count = results.safe_count(item);
                match item {
                    Item::Folder(folder) if results.is_whole(folder, count) => {
                        ("Move the folder".into(), "…")
                    }
                    Item::Folder(_) => (format!("Move {}", several(count, "safe file")), "…"),
                    _ if count > 1 => (format!("Move {}", files(count)), "…"),
                    _ => ("Move".into(), ""),
                }
            }
            What::Anyway(Item::Folder(folder)) => {
                let count = results.all_files(Item::Folder(folder)).len();
                match results.is_whole(folder, count) {
                    true => ("Move the whole folder".into(), "…"),
                    false => (format!("Move all {}", files(count)), "…"),
                }
            }
            What::Anyway(_) => ("Move".into(), "…"),
        };
        goal.on_button(words) + dots
    }

    /// The icon of a file is larger when it has no picture above.
    pub fn file_title(&self, path: &Path, kind: String, colors: &Colors) -> AnyElement {
        let icon = file_icon(path, colors);
        if self.has_picture {
            return title(
                icon.size(px(24.)).into_any_element(),
                name(path),
                kind,
                colors,
            );
        }
        let icon = div()
            .id("large-icon")
            .test_support()
            .size(px(52.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .bg(colors.soft)
            .child(icon.size(px(30.)));
        div()
            .flex()
            .gap(px(12.))
            .child(icon)
            .child(
                title_words(name(path), kind, colors)
                    .min_h(px(52.))
                    .flex()
                    .flex_col()
                    .justify_center(),
            )
            .into_any_element()
    }

    /// A folder of the system: nothing is known of what is inside.
    fn system_details(
        &self,
        path: &Path,
        title: AnyElement,
        note: String,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let here = Location {
            index: 0,
            side: Side::Cleanup,
            title: "Cleanup",
            text: self.session.shown(path).display().to_string(),
            note,
            note_color: colors.muted,
            path: Some(path.to_path_buf()),
            bin: None,
        };
        vec![title, here.draw(self, colors, cx)]
    }

    pub fn ignore_button(&self, item: Item, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.can_ignore(item) {
            return None;
        }
        let key = Keystroke::parse("i").ok().map(Kbd::new);
        Some(
            button("ignore-selected", "Ignore for now")
                .outline()
                .h(px(34.))
                .w_full()
                .children(key)
                .tooltip("Until its folder is removed from Cleanup")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.focus.focus(window, cx);
                    this.ignore(item, cx);
                }))
                .into_any_element(),
        )
    }

    /// The copies in Reference besides the one above. They have the same content, so there is no `Open`.
    fn other_copies(
        &self,
        item: Item,
        count: usize,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let results = self.results.as_ref().filter(|_| count > 0)?;
        let title = match count {
            1 => "1 more copy in Reference".into(),
            n => format!("{} more copies in Reference", number(n as u64)),
        };
        let lines = results.other_copies(item).map(|copy| {
            let folder = place(
                &self.session,
                Side::Reference,
                copy.parent().unwrap_or(copy),
            );
            (name(copy), folder, copy.to_path_buf())
        });
        Some(self.few("other-copies", item, title, lines.collect(), colors, cx))
    }

    /// Some files or folders of Reference, with a note under each. Only a few of them until a click.
    pub fn few(
        &self,
        id: &'static str,
        item: Item,
        title: String,
        lines: Vec<(String, String, PathBuf)>,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = lines.len();
        let shown = match self.all_copies_of == Some(item) {
            true => MANY_COPIES,
            false if count == FEW_COPIES + 1 => count, // One line either way.
            false => FEW_COPIES,
        };
        let row = |(i, (name, note, path)): (usize, (String, String, PathBuf))| {
            let show = button(("show-copy", i), "Show")
                .outline()
                .h(px(26.))
                .tooltip("Show in folder")
                .on_click(cx.listener(move |this, _, _, cx| this.show_in_folder(&path, cx)));
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(name))
                        .child(small(colors).truncate().child(note)),
                )
                .child(show)
        };
        let rows: Vec<_> = lines.into_iter().take(shown).enumerate().map(row).collect();
        let hidden = count - rows.len();
        let more = match (hidden, shown) {
            (0, _) => None,
            (_, MANY_COPIES) => {
                let text = format!("and {} more", number(hidden as u64));
                Some(small(colors).child(text).into_any_element())
            }
            _ => Some(
                div()
                    .flex()
                    .child(
                        div()
                            .id("show-all-copies")
                            .test_support()
                            .cursor_pointer()
                            .text_color(colors.blue_ink)
                            .underline()
                            .child(format!("Show {} more", number(hidden as u64)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.all_copies_of = Some(item);
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            ),
        };
        div()
            .id(id)
            .test_support()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(8.))
            .bg(colors.soft)
            .child(small(colors).text_color(colors.blue_ink).child(title))
            .children(rows)
            .children(more)
            .into_any_element()
    }

    /// How much of a folder is in Reference.
    fn share_found(&self, item: Item, colors: &Colors) -> Option<AnyElement> {
        let Item::Folder(folder) = item else {
            return None;
        };
        let totals = self.results.as_ref()?.folder(folder).totals;
        if totals.files == 0 {
            return None;
        }
        let found = totals.found();
        let is_lost = totals.missing + totals.cant_tell > 0 && totals.unread == 0;
        let unread = match totals.unread {
            0 => String::new(),
            n => format!(", {} not read yet", number(n as u64)),
        };
        let share = found as f32 / totals.files as f32;
        // Rounded down: 100% means every file.
        let percents = (found as u128 * 1000 / totals.files as u128) as f32 / 10.;
        Some(
            div()
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .rounded(px(8.))
                .bg(colors.soft)
                .child(
                    div()
                        .text_size(px(20.))
                        .line_height(px(26.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{percents}% found")),
                )
                .child(
                    div()
                        .h(px(7.))
                        .rounded_full()
                        .bg(if is_lost {
                            colors.red_soft
                        } else {
                            colors.line
                        })
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(colors.green)
                                .w(relative(share)),
                        ),
                )
                .child(div().text_color(colors.muted).child(format!(
                    "{} of {}{unread}",
                    number(found as u64),
                    files(totals.files)
                )))
                .into_any_element(),
        )
    }
}

/// The name of what is selected, and what it is.
pub fn title(picture: AnyElement, name: String, kind: String, colors: &Colors) -> AnyElement {
    div()
        .flex()
        .gap(px(10.))
        .child(picture)
        .child(title_words(name, kind, colors))
        .into_any_element()
}

fn title_words(name: String, kind: String, colors: &Colors) -> Div {
    let name = div()
        .id("selected")
        .test_support()
        .text_size(px(15.))
        .line_height(px(20.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(name);
    div()
        .flex_1()
        .min_w_0()
        .child(name)
        .child(div().text_color(colors.muted).child(kind))
}

/// `Permission denied (os error 13)`: the number helps nobody here. The exported table keeps it.
fn without_code(reason: &str) -> &str {
    let end = reason.find(" (os error").unwrap_or(reason.len());
    reason[..end].trim_end_matches('.')
}

/// Why a file that could be a copy was not compared, and what to do about it.
fn why_not_read(suspect: &Suspect) -> String {
    let others = suspect.others;
    match (without_code(&suspect.reason), others) {
        (ONLY_ONLINE, 0) => "Only online. Download it, then scan again to compare them.".into(),
        (ONLY_ONLINE, _) => format!(
            "Only online. {} of the same size cannot be read either. Download them, then scan again to \
             compare them.",
            several(others, "other file")
        ),
        (reason, 0) => format!("Cannot be read: {reason}."),
        (reason, _) => format!(
            "Cannot be read: {reason}. {} of the same size cannot be read either.",
            several(others, "other file")
        ),
    }
}

/// Where a folder or a file is, on one side.
pub struct Location {
    /// When there are several on the same side.
    pub index: usize,
    pub side: Side,
    pub title: &'static str,
    pub text: String,
    pub note: String,
    pub note_color: Hsla,
    /// To open it, when there is only one place.
    pub path: Option<PathBuf>,
    /// What the trash icon does, if there is one.
    pub bin: Option<What>,
}

impl Location {
    pub fn draw(
        self,
        window: &MainWindow,
        colors: &Colors,
        cx: &mut Context<MainWindow>,
    ) -> AnyElement {
        let (line, ink, _) = colors.side(self.side);
        let id = |what: &str| {
            SharedString::from(match self.index {
                0 => format!("{what}-{}", self.side.name()),
                i => format!("{what}-{}-{i}", self.side.name()),
            })
        };
        let bin = self.bin.map(|what| {
            let can_delete = window.can_delete();
            let label = window.bin_label(what);
            Button::new(id("bin"))
                .outline()
                .small()
                .h(px(28.))
                .w(px(34.))
                .flex_shrink_0()
                .icon(Icon::empty().path(IconName::Trash.path()).size(px(16.)))
                .disabled(!can_delete)
                .accessibility_label(label.clone())
                .tooltip(match can_delete {
                    true => label,
                    false => "After the scan".into(),
                })
                .on_click(cx.listener(move |this, _, window, cx| this.delete(what, window, cx)))
        });
        let action = |what, label, run: fn(&MainWindow, &Path, &mut Context<MainWindow>)| {
            let path = self.path.clone().unwrap_or_default();
            let id = id(what);
            div().flex_1().child(
                button(id, label)
                    .outline()
                    .w_full()
                    .on_click(cx.listener(move |this, _, _, cx| run(this, &path, cx))),
            )
        };
        let buttons = div()
            .flex()
            .gap(px(6.))
            .child(action("open", "Open", MainWindow::open))
            .child(action("show", "Show in folder", MainWindow::show_in_folder))
            .children(bin);
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .pl(px(9.))
                    .border_l(px(3.))
                    .border_color(line)
                    .child(div().text_size(px(12.)).text_color(ink).child(self.title))
                    .child(div().child(self.text))
                    .when(!self.note.is_empty(), |this| {
                        this.child(small(colors).text_color(self.note_color).child(self.note))
                    }),
            )
            .when(self.path.is_some(), |this| this.child(buttons))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{ONLY_ONLINE, PathBuf, Suspect, why_not_read};

    #[test]
    fn a_file_that_is_only_online_can_be_downloaded() {
        let words = |reason: &str, others| {
            why_not_read(&Suspect {
                path: PathBuf::new(),
                reason: reason.into(),
                others,
            })
        };
        assert_eq!(
            words(ONLY_ONLINE, 0),
            "Only online. Download it, then scan again to compare them."
        );
        assert_eq!(
            words(ONLY_ONLINE, 2),
            "Only online. 2 other files of the same size cannot be read either. Download them, then scan \
             again to compare them."
        );
        assert_eq!(words("denied", 0), "Cannot be read: denied.");
        assert_eq!(
            words("Access is denied. (os error 5)", 1),
            "Cannot be read: Access is denied. 1 other file of the same size cannot be read either."
        );
    }
}
