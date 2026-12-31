//! The duplicates: the filters, the blocks, and what is known of the selected one.

use std::ops::Range;
use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Icon, v_virtual_list};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sleektwin_core::Destination;
use sleektwin_core::text::{files, number, several, size};

use super::details::{Location, title};
use super::folders::{icon, small};
use super::rows::{always_ignore, chip, date, entry, file_icon, mark, pill, shape, shapes};
use crate::colors::{Colors, FOLDER, TREE};
use crate::duplicates::{Kind, Place};
use crate::preview::{Picture, Preview};
use crate::results::{Item, Results, Row, before, place};
use crate::session::{Side, name};
use crate::trash::Goal;
use crate::window::{MainWindow, Mode};

/// Between two blocks, and after the last one.
pub const GAP: Pixels = px(10.);
/// How many copies of a file have their own buttons. Some tiny files exist thousands of times.
const COPIES: usize = 10;

/// The lines of the blocks do not all have the same height.
pub fn height(row: &Row) -> Pixels {
    match row.item {
        Item::Set(_) if row.depth > 0 => px(30.),
        Item::Block(_) | Item::Set(_) => px(36.) + GAP,
        Item::Count(_) => px(26.),
        _ => px(32.),
    }
}

fn is_header(row: &Row) -> bool {
    row.depth == 0 && matches!(row.item, Item::Block(_) | Item::Set(_))
}

impl MainWindow {
    pub fn duplicates_toolbar(&self, colors: &Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let shape = |id, label, as_list: bool, icon: Icon| {
            let on = self.duplicates.as_list == as_list;
            shape(id, label, icon, on, colors).on_click(cx.listener(move |this, _, _, cx| {
                this.change_duplicates(cx, |view| view.as_list = as_list);
            }))
        };
        let as_list = self.duplicates.as_list;
        let count = |kind| {
            let results = self.answers();
            results.map_or(0, |r| r.duplicates().count(kind, as_list))
        };
        let kinds = [
            (None, "All", "kind-all"),
            (Some(Kind::Both), "In both", "kind-both"),
            (Some(Kind::Cleanup), "Only in Cleanup", "kind-cleanup"),
            (Some(Kind::Reference), "Only in Reference", "kind-reference"),
        ];
        let kinds = kinds.map(|(kind, label, id)| {
            let on = self.duplicates.kind == kind;
            chip(id, label, count(kind), on, colors)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_duplicates(cx, |view| view.kind = kind);
                }))
                .into_any_element()
        });
        let shapes = shapes(colors)
            .child(shape(
                "as-blocks",
                "Folders",
                false,
                Icon::empty().path(TREE),
            ))
            .child(shape("as-files", "List", true, IconName::Menu.into()));
        let mut parts = vec![shapes.into_any_element()];
        parts.extend(kinds);
        parts
    }

    pub fn duplicates_rows(
        &self,
        with_date: bool,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = *colors;
        let draw =
            move |this: &mut Self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>| {
                let rows = range.map(|row| this.duplicates_row(row, with_date, &colors, cx));
                rows.collect::<Vec<_>>()
            };
        div()
            .size_full()
            .child(
                v_virtual_list(cx.entity(), "blocks", self.heights.clone(), draw)
                    .track_scroll(&self.blocks)
                    .size_full(),
            )
            .vertical_scrollbar(&self.blocks)
            .into_any_element()
    }

    fn duplicates_row(
        &self,
        place: usize,
        with_date: bool,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // The heights of the rows can be one drawing late.
        let (Some(&row), Some(results)) = (self.rows.get(place), &self.results) else {
            return div().into_any_element();
        };
        let Row { item, is_open, .. } = row;
        let owner = item.owner();
        let is_selected = self.selected == Some(owner);
        let is_last = self.rows.get(place + 1).is_none_or(is_header);
        let duplicates = results.duplicates();
        let ground = results.ground();
        let path = match item {
            Item::Set(_) => self.path_of(item),
            Item::Copy(set, copy) => {
                let mut copies = duplicates.copies(set, ground);
                copies.nth(copy).map(|(_, path, _)| path.to_path_buf())
            }
            Item::Place(block, place) => {
                let content = duplicates.content(block, ground);
                let place = content.places.get(place);
                place.map(|place| place.path.clone())
            }
            _ => None,
        };
        let cells = match item {
            _ if is_header(&row) => self.header(row, colors, cx),
            Item::Place(block, place) => {
                let content = duplicates.content(block, ground);
                let place = content.places.get(place);
                place.map(|place| self.place_cells(item, place, colors, cx))
            }
            Item::Copy(set, copy) => {
                let modified = duplicates.modified(set, ground).nth(copy).flatten();
                let copy = duplicates.copies(set, ground).nth(copy);
                copy.map(|(side, path, _)| {
                    let modified = modified.map(date).unwrap_or_default();
                    self.copy_cells(item, side, path, modified, colors, cx)
                })
            }
            Item::Count(block) => {
                let text = duplicates.subfolders(block, ground);
                Some(vec![
                    small(colors).pl(px(26.)).child(text).into_any_element(),
                ])
            }
            _ => Some(self.inside_cells(row, with_date, colors, cx)),
        };
        // The lines are drawn one by one, so each of them has its part of the frame.
        let is_framed = match item {
            Item::Inside(block, _) => self.selected == Some(Item::Block(block)),
            Item::Set(set) if row.depth > 0 => {
                let block = duplicates.block_of(set).map(Item::Block);
                block.is_some() && self.selected == block
            }
            _ => is_selected,
        };
        let window = cx.entity();
        div()
            .h(height(&row))
            .w_full()
            .relative()
            .px(px(12.))
            .when(is_header(&row), |this| this.pt(GAP))
            .child(
                div()
                    .id(("duplicates", place))
                    .test_support()
                    .size_full()
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .border_l_1()
                    .border_r_1()
                    .border_color(colors.line)
                    .map(|this| match item {
                        _ if is_header(&row) => {
                            this.border_t_1().rounded_t(px(8.)).cursor_pointer().bg(
                                if is_selected {
                                    colors.selected
                                } else {
                                    colors.soft
                                },
                            )
                        }
                        Item::Place(..) | Item::Copy(..) => {
                            this.border_t_1().hover(|this| this.bg(colors.soft))
                        }
                        Item::Count(_) => this.border_t_1(),
                        _ if is_selected => this.bg(colors.selected),
                        _ => this.hover(|this| this.bg(colors.soft)),
                    })
                    .when(is_last, |this| this.border_b_1().rounded_b(px(8.)))
                    .children(cells.into_iter().flatten())
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| this.select_here(owner, cx)),
                    )
                    .on_click(cx.listener({
                        let path = path.clone();
                        move |this, event: &ClickEvent, window, cx| {
                            this.focus.focus(window, cx);
                            let is_double = event.click_count() == 2;
                            match (item, &path) {
                                // The whole line opens it: it is easier to reach than an arrow.
                                (Item::Block(_), _) if !is_double => this.toggle(item, is_open, cx),
                                (Item::Block(_), _) => {}
                                (Item::Inside(..), _) if is_double => {
                                    this.toggle(item, is_open, cx)
                                }
                                (Item::Set(_) | Item::Copy(..), Some(path)) if is_double => {
                                    this.open(path, cx);
                                }
                                _ => this.select_here(owner, cx),
                            }
                        }
                    }))
                    .context_menu(move |mut menu, _, cx| {
                        let Some([open, show, copy, whole]) =
                            path.clone().map(|p| [p.clone(), p.clone(), p.clone(), p])
                        else {
                            return menu;
                        };
                        let colors = Colors::of(cx);
                        let mark = |icon| mark(icon, colors.muted);
                        menu = menu
                            .item(entry(
                                &window,
                                mark(IconName::ExternalLink),
                                "Open",
                                move |this, cx| this.open(&open, cx),
                            ))
                            .item(entry(
                                &window,
                                mark(IconName::FolderOpen),
                                "Show in folder",
                                move |this, cx| {
                                    this.show_in_folder(&show, cx);
                                },
                            ))
                            .item(entry(
                                &window,
                                mark(IconName::Copy),
                                "Copy path",
                                move |this, cx| {
                                    this.copy_path(&copy, cx);
                                },
                            ));
                        if let Some(bin) = window.read(cx).bin_entry(item, &window, &colors) {
                            menu = menu.separator().item(bin);
                        }
                        if window.read(cx).can_ignore(owner) {
                            let ignore = move |this: &mut Self, cx: &mut Context<Self>| {
                                this.ignore(owner, cx);
                            };
                            menu = menu
                                .separator()
                                .item(entry(
                                    &window,
                                    mark(IconName::EyeOff),
                                    "Ignore for now",
                                    ignore,
                                ))
                                .item(always_ignore(&window, &whole, &colors));
                        }
                        menu
                    }),
            )
            .when(is_framed, |this| {
                this.child(frame(is_header(&row), is_last, colors.ring))
            })
            .into_any_element()
    }

    /// The first line of a block, or of a file that is a block by itself.
    fn header(&self, row: Row, colors: &Colors, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let results = self.results.as_ref()?;
        let duplicates = results.duplicates();
        let gain = duplicates.gain_text(row.item);
        let mut parts = Vec::new();
        let kind = match row.item {
            Item::Block(block) => Some(duplicates.kind(block)),
            Item::Set(set) => duplicates.kind_of_set(set),
            _ => None,
        };
        parts.push(match kind {
            Some(Kind::Reference) | None => no_tick(),
            _ => {
                let label = "Select everything that can go in this block";
                self.tick_line(row.item, false, label.into(), cx)
            }
        });
        let (title, note) = match row.item {
            Item::Block(block) => {
                parts.push(arrow(row.is_open, 18., colors.ink).into_any_element());
                parts.push(icon(FOLDER, colors.gray_ink).into_any_element());
                duplicates.title(block, results.ground())
            }
            Item::Set(set) => {
                let path = results.path(row.item);
                parts.push(file_icon(path, colors).into_any_element());
                (name(path), self.names(set))
            }
            _ => return None,
        };
        parts.push(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .gap(px(8.))
                .child(
                    div()
                        .min_w_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(title),
                )
                .child(div().flex_shrink_0().text_color(colors.muted).child(note))
                .into_any_element(),
        );
        parts.push(
            div()
                .flex_shrink_0()
                .font_weight(FontWeight::MEDIUM)
                .child(gain)
                .into_any_element(),
        );
        Some(parts)
    }

    fn tick_line(
        &self,
        item: Item,
        is_inside: bool,
        label: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ticked = self
            .results
            .as_ref()
            .map(|results| results.ticked(item, is_inside));
        self.tick_box(
            SharedString::from(format!("tick-{item:?}")),
            ticked.unwrap_or_default(),
            label,
            move |this, cx| {
                this.selected = Some(match item.owner() {
                    // The details are about the whole block.
                    Item::Set(set) if !is_inside => Item::Set(set),
                    owner => owner,
                });
                this.tick(item, is_inside, cx);
            },
            cx,
        )
    }

    /// How many copies there are, and whether they have the same name.
    fn names(&self, set: usize) -> String {
        let Some(results) = &self.results else {
            return String::new();
        };
        let copies = results.duplicates().copies(set, results.ground());
        let mut names: Vec<_> = copies.map(|(_, path, _)| path.file_name()).collect();
        let copies = several(names.len(), "file");
        names.dedup();
        match names.len() {
            1 => format!("{copies}, same name"),
            _ => format!("{copies}, names differ"),
        }
    }

    fn place_cells(
        &self,
        item: Item,
        place: &Place,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let path = self.session.shown(&place.path);
        let spread = match place.spread {
            0 => String::new(),
            n => format!("spread over {}", several(n, "subfolder")),
        };
        self.line(item, place.side, &path, spread, place.count(), colors, cx)
    }

    fn copy_cells(
        &self,
        item: Item,
        side: Side,
        path: &Path,
        modified: String,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let path = self.session.shown(path);
        self.line(item, side, &path, String::new(), modified, colors, cx)
    }

    /// One of the places of a block or of a file.
    #[allow(clippy::too_many_arguments)] // One for each column.
    fn line(
        &self,
        item: Item,
        side: Side,
        path: &Path,
        more: String,
        count: String,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (_, ink, _) = colors.side(side);
        let results = self.results.as_ref();
        // In a block with copies in the same folder, a line is several copies: only one of them goes.
        let is_twice = match item {
            Item::Place(block, _) => results.is_some_and(|r| r.duplicates().is_twice(block)),
            _ => false,
        };
        let can_tick = side == Side::Cleanup && !is_twice;
        let choice = results
            .filter(|_| side == Side::Cleanup)
            .and_then(|r| r.choice(item, false));
        let answer = choice.or_else(|| Some(results?.answer(item)));
        let tick = match side {
            Side::Cleanup if can_tick => {
                self.tick_line(item, false, format!("Select {}", name(path)), cx)
            }
            Side::Cleanup => no_tick(),
            Side::Reference => Icon::empty()
                .path(IconName::Lock.path())
                .size(px(16.))
                .flex_shrink_0()
                .text_color(ink)
                .into_any_element(),
        };
        let start = match (path.parent(), item) {
            // There is room for the whole path, and the name says the least here.
            (Some(parent), Item::Copy(..) | Item::Place(..)) => {
                let parent = parent.display().to_string();
                match parent.ends_with(std::path::MAIN_SEPARATOR) || parent.is_empty() {
                    true => parent,
                    false => format!("{parent}{}", std::path::MAIN_SEPARATOR),
                }
            }
            _ => before(path),
        };
        vec![
            tick,
            div()
                .w(px(68.))
                .flex_shrink_0()
                .text_size(px(12.))
                .text_color(ink)
                .child(side.name())
                .into_any_element(),
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .child(
                    // Without enough room, the name stays and this goes.
                    div()
                        .min_w_0()
                        .text_color(colors.muted)
                        .truncate()
                        .child(start),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .max_w_full()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(name(path)),
                )
                .when(!more.is_empty(), |this| {
                    this.child(
                        div()
                            .flex_shrink_0()
                            .pl(px(10.))
                            .text_color(colors.muted)
                            .child(more),
                    )
                })
                .into_any_element(),
            div()
                .w(px(144.))
                .flex_shrink_0()
                .text_color(colors.muted)
                .truncate()
                .child(count)
                .into_any_element(),
            status(answer.map(|(tone, text)| pill(text, tone, colors)), results),
        ]
    }

    /// A folder or a file of an open block.
    fn inside_cells(
        &self,
        row: Row,
        with_date: bool,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(results) = &self.results else {
            return Vec::new();
        };
        let (duplicates, ground) = (results.duplicates(), results.ground());
        let Row {
            item,
            depth,
            is_open,
        } = row;
        let mut is_leaving = false;
        let (picture, title, note, bytes, modified) = match item {
            Item::Inside(block, folder) => {
                let inside = duplicates.inside(block, folder, ground);
                (
                    icon(FOLDER, colors.gray_ink).into_any_element(),
                    duplicates.folder_name(folder),
                    files(inside.files),
                    inside.bytes,
                    None,
                )
            }
            Item::Set(set) => {
                let path = results.path(item);
                let block = duplicates.block_of(set);
                let is_twice = block.is_some_and(|block| duplicates.is_twice(block));
                let goes = results.goes(Mode::Duplicates);
                let copies = duplicates.copies(set, ground);
                let leaving = copies.filter(|(.., file)| file.is_some_and(|f| goes.contains(&f)));
                let leaving: Vec<String> = leaving.map(|(_, copy, _)| name(copy)).collect();
                // Only used when they are all in the same folder.
                let goal = Goal::of([results.destination(path)]);
                let copies = duplicates.copies(set, ground);
                let mut names: Vec<String> = Vec::new();
                for (_, copy, _) in copies.take(COPIES) {
                    let other = name(copy);
                    if other != name(path) && !names.contains(&other) {
                        names.push(other);
                    }
                }
                (
                    file_icon(path, colors).into_any_element(),
                    name(path),
                    match &names[..] {
                        // Which of them goes, when nothing else says it.
                        _ if is_twice && !leaving.is_empty() => {
                            is_leaving = true;
                            match &leaving[..] {
                                [one] => goal.in_sentence(format!("{one} goes")),
                                [one, more @ ..] => {
                                    goal.in_sentence(format!("{one} and {} more go", more.len()))
                                }
                                [] => String::new(),
                            }
                        }
                        [] => String::new(),
                        [other] => format!("also named {other}"),
                        [other, more @ ..] => {
                            format!("also named {other} and {} more", more.len())
                        }
                    },
                    duplicates.set(set).size,
                    duplicates.modified(set, ground).last().flatten(),
                )
            }
            _ => return Vec::new(),
        };
        let arrow = match item {
            Item::Inside(..) => arrow(is_open, 16., colors.ink)
                .id("arrow")
                .p(px(4.))
                .m(px(-4.))
                .rounded(px(4.))
                .cursor_pointer()
                .hover(|this| this.bg(colors.line))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle(item, is_open, cx);
                }))
                .into_any_element(),
            _ => div().w(px(16.)).flex_shrink_0().into_any_element(),
        };
        let (tone, answer) = results
            .choice(item, true)
            .unwrap_or_else(|| results.answer(item));
        let kind = match item {
            Item::Inside(block, _) => Some(duplicates.kind(block)),
            Item::Set(set) => duplicates.kind_of_set(set),
            _ => None,
        };
        let tick = match kind {
            Some(Kind::Reference) | None => no_tick(),
            _ => self.tick_line(item, true, format!("Select {title}"), cx),
        };
        vec![
            tick,
            div()
                .flex_1()
                .min_w_0()
                .pl(px(16.) * (depth.saturating_sub(1)) as f32)
                .flex()
                .items_center()
                .gap(px(8.))
                .child(arrow)
                .child(div().flex_shrink_0().child(picture))
                .child(div().flex_shrink_0().max_w_full().truncate().child(title))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(match is_leaving {
                            true => colors.red_ink,
                            false => colors.muted,
                        })
                        .child(note),
                )
                .into_any_element(),
            div()
                .w(px(70.))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .text_color(colors.muted)
                .child(size(bytes))
                .into_any_element(),
            match with_date {
                true => div()
                    .w(px(144.))
                    .flex_shrink_0()
                    .text_color(colors.muted)
                    .child(modified.map(date).unwrap_or_default())
                    .into_any_element(),
                false => div().into_any_element(),
            },
            status(Some(pill(answer, tone, colors)), Some(results)),
        ]
    }

    // The right side.

    pub fn duplicates_details(
        &self,
        item: Item,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        let results = self.results.as_ref()?;
        let (duplicates, ground) = (results.duplicates(), results.ground());
        // What happens to the files of a line, once the user has chosen.
        let fate = |line: Item, side: Side, path: &Path, count| -> Option<(String, Hsla)> {
            let goal = Goal::of([results.destination(path)]);
            let choice = results
                .choice(line, false)
                .filter(|_| side == Side::Cleanup);
            let (_, words) = choice?;
            Some(match results.ticked(line, false).files {
                0 => (words, colors.muted),
                n if n == count => (goal.in_sentence("Goes"), colors.red_ink),
                n => (goal.in_sentence(files(n)), colors.red_ink),
            })
        };
        let location = |index, side, path: &Path, note: String, line: Option<(Item, usize)>| {
            let fate = line.and_then(|(line, count)| fate(line, side, path, count));
            let (fate, note_color) = fate.unwrap_or((String::new(), colors.muted));
            let title = match side {
                Side::Cleanup => "Cleanup",
                Side::Reference => "Reference, always kept",
            };
            Location {
                index,
                side,
                title,
                text: self.session.shown(path).display().to_string(),
                note: match (note.is_empty(), fate.is_empty()) {
                    (false, false) => format!("{note}. {fate}"),
                    _ => format!("{note}{fate}"),
                },
                note_color,
                path: Some(path.to_path_buf()),
                bin: line
                    .filter(|_| side == Side::Cleanup)
                    .and_then(|(line, _)| self.bin_action(line)),
            }
        };
        if let Item::Set(set) = item {
            let path = results.path(item);
            let kind = path.extension().map(|e| e.to_string_lossy().to_uppercase());
            let mut kind = kind.map_or("File".into(), |kind| format!("{kind} file"));
            kind += &format!(", {} per copy", size(duplicates.set(set).size));
            if let Preview::Ready(Picture {
                size: Some((width, height)),
                ..
            }) = self.previews.get(path)
            {
                kind += &format!(", {width} × {height}");
            }
            let mut parts = vec![self.file_title(path, kind, colors)];
            let modified = duplicates.modified(set, ground);
            let copies = duplicates.copies(set, ground).zip(modified);
            for (i, ((side, path, _), modified)) in copies.enumerate() {
                if i == COPIES {
                    let left = duplicates.copies(set, ground).count() - COPIES;
                    let text = format!("and {} more", number(left as u64));
                    parts.push(small(colors).child(text).into_any_element());
                    break;
                }
                let note = modified.map(|time| format!("Modified {}", date(time)));
                let note = note.unwrap_or_default();
                let line = Some((Item::Copy(set, i), 1));
                parts.push(location(i, side, path, note, line).draw(self, colors, cx));
            }
            parts.extend(self.ignore_button(item, cx));
            return Some(parts);
        }
        let (name, files, bytes, places, spread) = match item {
            Item::Block(block) => {
                let content = duplicates.content(block, ground);
                let (name, _) = duplicates.title(block, ground);
                let (places, spread) = (content.places.clone(), content.spread.clone());
                (name, content.files, content.bytes, places, spread)
            }
            Item::Inside(block, folder) => {
                let inside = duplicates.inside(block, folder, ground);
                let (places, spread) = duplicates.places_inside(block, folder, ground);
                let name = duplicates.folder_name(folder);
                (name, inside.files, inside.bytes, places, spread)
            }
            _ => return None,
        };
        let picture = icon(FOLDER, colors.gray_ink).size(px(24.));
        let kind = format!("{}, {} per copy", several(files, "file"), size(bytes));
        let mut parts = vec![title(picture.into_any_element(), name, kind, colors)];
        for (i, place) in places.iter().enumerate().filter(|(_, p)| p.spread == 0) {
            let note = place.count();
            let mut note: String = note[..1].to_uppercase() + &note[1..];
            if duplicates_is_twice(item, duplicates) {
                note += ", with copies in the same folder";
            }
            let line = match item {
                Item::Block(block) => Some((Item::Place(block, i), place.files)),
                _ => None,
            };
            let here = location(i, place.side, &place.path, note, line);
            parts.push(here.draw(self, colors, cx));
        }
        parts.extend(self.spread(item, &places, &spread, colors, cx));
        Some(parts)
    }

    /// The folders of Reference that have the copies, when there are several.
    fn spread(
        &self,
        item: Item,
        places: &[Place],
        spread: &[(PathBuf, usize)],
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let places = places.iter().filter(|place| place.spread > 0);
        let names: Vec<String> = places
            .map(|place| name(&self.session.shown(&place.path)))
            .collect();
        if names.is_empty() {
            return None;
        }
        let title = format!(
            "The copies in Reference are in {} of {}",
            several(spread.len(), "subfolder"),
            names.join(" and ")
        );
        let lines = spread.iter().map(|(path, count)| {
            let shown = place(&self.session, Side::Reference, path);
            (shown, files(*count), path.clone())
        });
        Some(self.few("spread", item, title, lines.collect(), colors, cx))
    }

    /// Selects without moving the list under the mouse.
    fn select_here(&mut self, item: Item, cx: &mut Context<Self>) {
        self.selected = Some(item);
        cx.notify();
    }
}

fn duplicates_is_twice(item: Item, duplicates: &crate::duplicates::Duplicates) -> bool {
    match item {
        Item::Block(block) | Item::Inside(block, _) => duplicates.is_twice(block),
        _ => false,
    }
}

fn arrow(is_open: bool, size: f32, color: Hsla) -> Div {
    let arrow = match is_open {
        true => IconName::ChevronDown,
        false => IconName::ChevronRight,
    };
    div()
        .flex_shrink_0()
        .child(Icon::new(arrow).size(px(size)).text_color(color))
}

/// The part of the frame of the selected block that goes around one line. It is drawn over the line, so that
/// nothing moves when a block is selected.
fn frame(is_first: bool, is_last: bool, color: Hsla) -> impl IntoElement {
    let out = px(1.);
    let top = if is_first { GAP - out } else { px(0.) };
    let bottom = if is_last { -out } else { px(0.) };
    div()
        .absolute()
        .top(top)
        .bottom(bottom)
        .left(px(12.) - out)
        .right(px(12.) - out)
        .border_color(color)
        .border_l_2()
        .border_r_2()
        .when(is_first, |this| this.border_t_2().rounded_t(px(9.)))
        .when(is_last, |this| this.border_b_2().rounded_b(px(9.)))
}

/// The lines without a checkbox stay under the others.
fn no_tick() -> AnyElement {
    div().w(px(16.)).flex_shrink_0().into_any_element()
}

/// The last column. It has room for thousands of files, with the longest name that it can need.
fn status(pill: Option<Div>, results: Option<&Results>) -> AnyElement {
    let is_own = |(_, place): &(PathBuf, Destination)| matches!(place, Destination::OwnTrash(_));
    let width = match results.is_some_and(|r| r.destinations().iter().any(is_own)) {
        true => 190.,
        false if cfg!(windows) => 165.,
        false => 130.,
    };
    div()
        .w(px(width))
        .flex_shrink_0()
        .flex()
        .children(pill)
        .into_any_element()
}
