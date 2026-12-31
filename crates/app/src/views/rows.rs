//! The results: the filters, the columns and the rows.

use std::ops::Range;
use std::path::Path;
use std::slice::from_ref;

use gpui_kit::assets::IconName as IconPath;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use sleektwin_core::text::{files, number, several, size};

use super::button;
use super::folders::{icon, small};
use crate::colors::{Colors, FOLDER, TREE};
use crate::delete::What;
use crate::kind::Kind;
use crate::panels::{Layout, Panel};
use crate::results::{Filter, Item, Results, Row, Sort, Tone, before, place};
use crate::session::{Side, name};
use crate::trash::Goal;
use crate::window::{MainWindow, Mode};

/// Every row has the same height, so that only those on the screen are drawn.
const ROW: Pixels = px(48.);

impl MainWindow {
    pub fn results(
        &self,
        layout: Layout,
        window: &Window,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let with_date = layout.with_dates;
        let list = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(self.toolbar(colors, cx))
            .when(self.mode == Mode::Missing, |this| {
                this.child(self.columns(with_date, colors, cx))
            })
            .child(self.rows(with_date, colors, cx));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .flex()
                    .child(list)
                    .when_some(layout.right, |this, width| {
                        let edge = self.edge(Panel::Right, colors, cx);
                        this.child(self.details(width, window, colors, cx))
                            .child(edge.right(px(width - 4.)))
                    }),
            )
            .child(self.bar(layout.is_wide, colors, cx))
            .into_any_element()
    }

    fn toolbar(&self, colors: &Colors, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let parts = match self.mode {
            Mode::Missing => self.missing_toolbar(colors, cx),
            Mode::Duplicates => self.duplicates_toolbar(colors, cx),
        };
        div()
            .flex_shrink_0()
            .min_h(px(50.))
            .py(px(9.))
            .px(px(16.))
            .flex()
            // In a small window, the name goes on a second line.
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .when(self.mode == Mode::Duplicates, |this| {
                this.border_b_1().border_color(colors.line)
            })
            .children(parts)
            .child(
                div().flex_1().min_w(px(130.)).flex().justify_end().child(
                    div()
                        .flex_1()
                        .max_w(px(170.))
                        .child(Input::new(&self.name).text_size(px(13.)).cleanable(true)),
                ),
            )
    }

    fn missing_toolbar(&self, colors: &Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let shape = |id, label, as_list: bool, icon: Icon| {
            let on = self.view.as_list == as_list;
            shape(id, label, icon, on, colors).on_click(cx.listener(move |this, _, _, cx| {
                this.change_view(cx, |view| view.as_list = as_list);
            }))
        };
        let results = self.results.as_ref();
        let count = |filter| results.map_or(0, |results| results.counts(filter));
        let unread = match results.is_some_and(Results::is_checking) {
            true => "Checking",
            false => "Not checked",
        };
        let filters = [
            (Filter::All, "All", "filter-all"),
            (Filter::Safe, "Safe", "filter-safe"),
            (Filter::Missing, "Missing", "filter-missing"),
            (Filter::CantTell, "Can’t tell", "filter-cant-tell"),
            (Filter::Unread, unread, "filter-unread"),
            (Filter::Ignored, "Ignored", "filter-ignored"),
        ];
        let filters = filters.into_iter().filter(|(filter, ..)| match filter {
            _ if self.view.filter == *filter => true,
            Filter::Unread => count(Filter::Unread) > 0,
            // There is no room for both in a small window. This one is only final at the end.
            Filter::CantTell => count(Filter::Unread) == 0,
            _ => true,
        });
        let filters = filters.map(|(filter, label, id)| {
            let on = self.view.filter == filter;
            let chip = chip(id, label, count(filter), on, colors).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.change_view(cx, |view| view.filter = filter);
                },
            ));
            // `All` does not have them: they are apart.
            let line = (filter == Filter::Ignored).then(|| {
                let line = div().w(px(1.)).h(px(18.)).mx(px(5.));
                line.bg(colors.control_line)
            });
            div()
                .flex()
                .items_center()
                .children(line)
                .child(chip)
                .into_any_element()
        });
        let shapes = shapes(colors)
            .child(shape("as-tree", "Tree", false, Icon::empty().path(TREE)))
            .child(shape("as-list", "List", true, IconName::Menu.into()));
        let mut parts = vec![shapes.into_any_element()];
        parts.extend(filters);
        parts
    }

    fn columns(
        &self,
        with_date: bool,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tick = self.tick_box(
            "tick-all",
            self.ticks.shown,
            "Select everything that is safe to delete".into(),
            |this, cx| this.tick_shown(cx),
            cx,
        );
        let title = |id: &'static str, label: &'static str, sort: Sort| {
            let on = self.view.sort == sort;
            // Names go up, from A to Z. The others start with the largest, the newest or the worst.
            let is_up = (sort == Sort::Name) != self.view.reversed;
            div()
                .id(id)
                .test_support()
                .flex()
                .items_center()
                .gap(px(4.))
                .cursor_pointer()
                .child(label)
                .when(on, |this| {
                    let arrow = match is_up {
                        true => IconName::ArrowUp,
                        false => IconName::ArrowDown,
                    };
                    this.child(Icon::new(arrow).size(px(12.)))
                })
                .on_click(cx.listener(move |this, _, _, cx| this.sort_by(sort, cx)))
        };
        div()
            .flex_shrink_0()
            .h(px(32.))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.muted)
            .border_t_1()
            .border_b_1()
            .border_color(colors.line)
            .child(cells(
                with_date,
                tick,
                [
                    title("sort-name", "Cleanup", Sort::Name)
                        .pl(px(20.))
                        .text_color(colors.orange_ink)
                        .into_any_element(),
                    title("sort-size", "Size", Sort::Size).into_any_element(),
                    title("sort-date", "Modified", Sort::Modified).into_any_element(),
                    div().into_any_element(),
                    div()
                        .text_color(colors.blue_ink)
                        .child("Reference")
                        .into_any_element(),
                    title("sort-status", "Status", Sort::Status).into_any_element(),
                ],
            ))
    }

    fn rows(
        &self,
        with_date: bool,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = *colors;
        let draw =
            move |this: &mut Self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>| {
                let rows: Vec<Row> = this.rows[range].to_vec();
                let rows = rows.into_iter();
                rows.filter_map(|row| this.row(row, with_date, &colors, cx))
                    .collect::<Vec<_>>()
            };
        div()
            .id("rows")
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .map(|this| match self.rows.is_empty() {
                true => this.child(div().p(px(20.)).text_color(colors.muted).child(
                    match self.view.name.trim() {
                        "" => "Nothing here.".to_string(),
                        text => format!("No name contains “{text}” here."),
                    },
                )),
                false if self.mode == Mode::Duplicates => {
                    this.child(self.duplicates_rows(with_date, &colors, cx))
                }
                false => this
                    .child(
                        uniform_list("list", self.rows.len(), cx.processor(draw))
                            .track_scroll(&self.list)
                            .size_full(),
                    )
                    .vertical_scrollbar(&self.list),
            })
    }

    fn row(
        &self,
        row: Row,
        with_date: bool,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let results = self.results.as_ref()?;
        let Row {
            item,
            depth,
            is_open,
        } = row;
        let path = results.path(item);
        let (tone, answer) = results.answer(item);
        let twin = results.twin(item, &self.session);
        let ticked = results.ticked(item, false);
        let label = format!("Select {}", name(path));
        let is_selected = self.selected == Some(item);
        let (id, note, bytes, modified) = match item {
            Item::Folder(folder) => {
                let totals = results.folder(folder).totals;
                let found = totals.found();
                let note = match totals.files {
                    0 if totals.ignored > 0 => several(totals.ignored, "file"),
                    0 => String::new(),
                    all => format!("{} of {} found", number(found as u64), number(all as u64)),
                };
                // The size of what was left out is not in the totals.
                let bytes = (totals.files > 0).then_some(totals.bytes);
                let note = match ticked.files {
                    0 => note,
                    n => Goal::of([results.destination(path)]).in_sentence(files(n)),
                };
                (("folder", folder), note, bytes, None)
            }
            Item::File(file) => {
                let result = results.file(file);
                let folder = path.parent().filter(|_| self.view.as_list);
                let note = folder.map(|folder| place(&self.session, Side::Cleanup, folder));
                let note = note.unwrap_or_default();
                let bytes = (!results.is_system(item)).then_some(result.size);
                (("file", file), note, bytes, result.modified)
            }
            _ => return None,
        };
        let is_hidden = name(path).starts_with('.');
        // Something stays in the others.
        let goes_whole = match item {
            Item::Folder(folder) => ticked.files == results.folder(folder).totals.files,
            _ => true,
        };
        let arrow = match (item, is_open) {
            (Item::Folder(_), true) => Some(IconName::ChevronDown),
            (Item::Folder(_), false) => Some(IconName::ChevronRight),
            _ => None,
        };
        let prefix = match results.is_root(item) {
            true => before(&self.session.shown(path)),
            false => String::new(),
        };
        let name_cell = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(14.) * depth as f32)
            .child(match arrow {
                Some(arrow) => div()
                    .id("arrow")
                    .flex_shrink_0()
                    .p(px(3.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(|this| this.bg(colors.line))
                    .child(Icon::new(arrow).size(px(14.)).text_color(colors.muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle(item, is_open, cx);
                    }))
                    .into_any_element(),
                // In a list there is nothing to line up with.
                None if self.view.as_list => div().into_any_element(),
                None => div().w(px(20.)).flex_shrink_0().into_any_element(),
            })
            .child(
                div()
                    .flex_shrink_0()
                    .when(is_hidden, |this| this.opacity(0.45))
                    .child(match item {
                        Item::Folder(_) => icon(FOLDER, colors.orange).into_any_element(),
                        _ if results.is_system(item) => {
                            icon(FOLDER, colors.muted).into_any_element()
                        }
                        _ => file_icon(path, colors).into_any_element(),
                    }),
            )
            .child(match ticked.files {
                0 => two_lines(
                    prefix,
                    name(path),
                    String::new(),
                    note,
                    String::new(),
                    colors,
                )
                .into_any_element(),
                _ => {
                    // The one of a file says where it is.
                    let is_folder = matches!(item, Item::Folder(_));
                    let color = if is_folder {
                        colors.red_ink
                    } else {
                        colors.muted
                    };
                    leaving(prefix, name(path), goes_whole, (note, color), colors)
                        .into_any_element()
                }
            });
        let sign = div()
            .text_size(px(16.))
            .text_center()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if twin.sign == "≠" {
                colors.red_ink
            } else {
                colors.muted
            })
            .child(twin.sign);
        let twin = match twin.name.is_empty() {
            true => div()
                .text_color(colors.muted)
                .truncate()
                .child(twin.note)
                .into_any_element(),
            false => {
                let more = match twin.others {
                    0 => String::new(),
                    1 => "+1 copy".into(),
                    n => format!("+{} copies", number(n as u64)),
                };
                two_lines(
                    twin.before,
                    twin.name,
                    more,
                    twin.note,
                    twin.differs,
                    colors,
                )
                .into_any_element()
            }
        };
        let pill = div().flex().child(pill(answer, tone, colors));
        let tick_id = SharedString::from(format!("tick-{}-{}", id.0, id.1));
        let tick = self.tick_box(
            tick_id,
            ticked,
            label,
            move |this, cx| {
                this.selected = Some(item);
                this.tick(item, false, cx);
            },
            cx,
        );
        let window = cx.entity();
        Some(
            div()
                .id(id)
                .test_support()
                .h(ROW)
                .w_full()
                .border_b_1()
                .border_color(colors.faint_line)
                .map(|this| match is_selected {
                    true => this.bg(colors.selected),
                    false => this.hover(|this| this.bg(colors.soft)),
                })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, _, cx| this.select(item, cx)),
                )
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    this.focus.focus(window, cx);
                    this.select(item, cx);
                    if event.click_count() == 2 {
                        this.activate(item, is_open, cx);
                    }
                }))
                .child(cells(
                    with_date,
                    tick,
                    [
                        name_cell.into_any_element(),
                        div()
                            .child(bytes.map(size).unwrap_or_default())
                            .into_any_element(),
                        div()
                            .text_color(colors.muted)
                            .child(modified.map(date).unwrap_or_default())
                            .into_any_element(),
                        sign.into_any_element(),
                        twin,
                        pill.into_any_element(),
                    ],
                ))
                .context_menu(move |menu, _, cx| {
                    let colors = Colors::of(cx);
                    window.read(cx).menu(menu, item, &window, &colors)
                })
                .into_any_element(),
        )
    }

    fn menu(
        &self,
        menu: PopupMenu,
        item: Item,
        window: &Entity<Self>,
        colors: &Colors,
    ) -> PopupMenu {
        let mark = |icon| mark(icon, colors.muted);
        let Some(results) = &self.results else {
            return menu;
        };
        let path = results.path(item).to_path_buf();
        let [open, show, copy] = [path.clone(), path.clone(), path];
        let mut menu = menu
            .item(entry(
                window,
                mark(IconPath::ExternalLink),
                "Open",
                move |this, cx| this.open(&open, cx),
            ))
            .item(entry(
                window,
                mark(IconPath::FolderOpen),
                "Show in folder",
                move |this, cx| {
                    this.show_in_folder(&show, cx);
                },
            ));
        if let Some(twin) = results.twin(item, &self.session).path {
            let label = match item {
                Item::File(_) => "Show the copy in Reference",
                _ => "Show the copies in Reference",
            };
            menu = menu.item(entry(
                window,
                mark(IconPath::FolderSearch),
                label,
                move |this, cx| {
                    this.show_in_folder(&twin, cx);
                },
            ));
        }
        menu = menu.item(entry(
            window,
            mark(IconPath::Copy),
            "Copy path",
            move |this, cx| {
                this.copy_path(&copy, cx);
            },
        ));
        let missing = results.count_missing(item);
        if missing > 0 && self.can_copy() {
            let label = match item {
                Item::File(_) => "Copy to Reference…".into(),
                _ => format!("Copy {} to Reference…", several(missing, "missing file")),
            };
            let window = window.clone();
            let copy = PopupMenuItem::new(label)
                .icon(mark(IconPath::FolderInput))
                .on_click(move |_, w, cx| {
                    window.update(cx, |this, cx| this.open_copy(Some(item), w, cx));
                });
            menu = menu.separator().item(copy);
        }
        let bin = self.bin_entry(item, window, colors);
        let anyway = results.has_unsafe_files(item).then_some(What::Anyway(item));
        let anyway = anyway.map(|what| self.delete_entry(what, window, colors));
        if bin.is_some() || anyway.is_some() {
            menu = menu.separator();
        }
        for entry in bin.into_iter().chain(anyway) {
            menu = menu.item(entry);
        }
        if let Some((folder, inside)) = self.ignored_by(item) {
            let stop = entry(
                window,
                mark(IconPath::Eye),
                "Stop ignoring",
                move |this, cx| {
                    this.stop_ignoring(Side::Cleanup, folder, from_ref(&inside), cx);
                },
            );
            menu = menu.separator().item(stop);
        } else if self.can_ignore(item) {
            let ignore = entry(
                window,
                mark(IconPath::EyeOff),
                "Ignore for now",
                move |this, cx| {
                    this.ignore(item, cx);
                },
            );
            let always = always_ignore(window, results.path(item), colors);
            menu = menu.separator().item(ignore).item(always);
        }
        menu
    }

    /// Only for a row whose files have a copy somewhere else.
    pub fn bin_entry(
        &self,
        item: Item,
        window: &Entity<Self>,
        colors: &Colors,
    ) -> Option<PopupMenuItem> {
        let results = self.results.as_ref()?;
        let is_safe = results.safe_count(item) > 0;
        is_safe.then(|| self.delete_entry(What::Safe(item), window, colors))
    }

    fn delete_entry(&self, what: What, window: &Entity<Self>, colors: &Colors) -> PopupMenuItem {
        let (window, label) = (window.clone(), self.bin_label(what));
        let (entry, ink) = match self.lost_by(what) {
            // In red, with the reason below.
            Some(note) => {
                let name = format!("{label} {note}");
                let item = PopupMenuItem::element(move |_, cx| {
                    let colors = Colors::of(cx);
                    div()
                        .py(px(4.))
                        .line_height(px(17.))
                        .text_color(colors.red_ink)
                        .child(label.clone())
                        .child(div().text_size(px(12.)).child(note.clone()))
                });
                (item.accessibility_label(name), colors.red_ink)
            }
            None => (PopupMenuItem::new(label), colors.muted),
        };
        entry
            .icon(mark(IconPath::Trash, ink))
            .disabled(!self.can_delete())
            .on_click(move |_, w, cx| window.update(cx, |this, cx| this.delete(what, w, cx)))
    }
}

/// The two ways to show the results, side by side.
pub fn shapes(colors: &Colors) -> Div {
    div()
        .p(px(2.))
        .mr(px(6.))
        .flex()
        .rounded(px(8.))
        .bg(colors.chrome)
}

pub fn shape(
    id: &'static str,
    label: &'static str,
    icon: Icon,
    on: bool,
    colors: &Colors,
) -> Button {
    button(id, label)
        .ghost()
        .icon(icon)
        .toggled(on)
        .h(px(26.))
        .when(on, |this| this.bg(colors.card))
}

/// A filter, with how many there are.
pub fn chip(
    id: &'static str,
    label: &'static str,
    count: usize,
    on: bool,
    colors: &Colors,
) -> Button {
    let count = number(count as u64);
    Button::new(id)
        .outline()
        .small()
        .h(px(28.))
        .text_size(px(13.))
        .toggled(on)
        .border_color(if on { colors.ink } else { colors.line })
        .bg(colors.card)
        .accessibility_label(format!("{label}, {count}"))
        .child(
            div()
                .flex()
                .gap(px(5.))
                .child(label)
                .child(div().text_color(colors.muted).child(count)),
        )
}

/// Opens the window for what is always ignored, with this name.
pub fn always_ignore(window: &Entity<MainWindow>, path: &Path, colors: &Colors) -> PopupMenuItem {
    let (window, name) = (window.clone(), name(path));
    PopupMenuItem::new("Always ignore…")
        .icon(mark(IconPath::Ban, colors.muted))
        .on_click(move |_, w, cx| {
            window.update(cx, |this, cx| this.open_rules(name.clone(), w, cx));
        })
}

/// The icon of a menu entry. They all have one: without it, the labels would not be in line.
pub fn mark(icon: IconPath, color: Hsla) -> Icon {
    let icon = Icon::empty().path(icon.path());
    icon.size(px(15.)).mr(px(5.)).text_color(color)
}

pub fn entry(
    window: &Entity<MainWindow>,
    icon: Icon,
    label: &'static str,
    run: impl Fn(&mut MainWindow, &mut Context<MainWindow>) + 'static,
) -> PopupMenuItem {
    let window = window.clone();
    PopupMenuItem::new(label)
        .icon(icon)
        .on_click(move |_, _, cx| window.update(cx, |this, cx| run(this, cx)))
}

/// The columns, for the titles and for the rows.
fn cells(with_date: bool, tick: AnyElement, cells: [AnyElement; 6]) -> impl IntoElement {
    let [name, size, date, sign, twin, status] = cells;
    let fixed = |width: f32| div().w(px(width)).flex_shrink_0();
    // The two sides share what is left, with more for Cleanup.
    let shared = |width: f32, share: f32| {
        let mut cell = div().flex_basis(px(width)).flex_shrink_1().min_w_0();
        cell.style().flex_grow = Some(share);
        cell
    };
    div()
        .size_full()
        .px(px(16.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(tick)
        .child(shared(220., 2.).child(name))
        .child(fixed(66.).flex().justify_end().child(size))
        .when(with_date, |this| this.child(fixed(80.).child(date)))
        .child(fixed(18.).child(sign))
        .child(shared(176., 1.).child(twin))
        .child(fixed(156.).child(status))
}

/// A name, with the start of its path before it, something to add after it, and a note under it.
fn two_lines(
    before: String,
    name: String,
    more: String,
    note: String,
    warning: String,
    colors: &Colors,
) -> impl IntoElement {
    let separator = if note.is_empty() || warning.is_empty() {
        ""
    } else {
        ", "
    };
    let orange = HighlightStyle {
        color: Some(colors.orange_ink),
        ..HighlightStyle::default()
    };
    let second = format!("{note}{separator}{warning}");
    let marked = second.len() - warning.len()..second.len();
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .flex()
                .gap(px(6.))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .child(
                            // Without enough room, the name stays and this goes.
                            div()
                                .min_w_0()
                                .text_color(colors.muted)
                                .truncate()
                                .child(before),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .max_w_full()
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(name),
                        ),
                )
                .when(!more.is_empty(), |this| {
                    this.child(
                        small(colors)
                            .flex_shrink_0()
                            .line_height(px(18.))
                            .child(more),
                    )
                }),
        )
        .when(!second.is_empty(), |this| {
            this.child(
                small(colors)
                    .truncate()
                    .child(StyledText::new(second).with_highlights([(marked, orange)])),
            )
        })
}

/// The same for what goes to the Recycle Bin. The name is only struck through when nothing stays.
fn leaving(
    before: String,
    name: String,
    is_whole: bool,
    (note, color): (String, Hsla),
    colors: &Colors,
) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .flex()
                .child(
                    div()
                        .min_w_0()
                        .text_color(colors.muted)
                        .truncate()
                        .child(before),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .max_w_full()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .when(is_whole, |this| this.line_through())
                        .child(name),
                ),
        )
        .when(!note.is_empty(), |this| {
            this.child(small(colors).text_color(color).truncate().child(note))
        })
}

pub fn file_icon(path: &Path, colors: &Colors) -> Icon {
    Icon::empty()
        .path(Kind::of(path).icon())
        .size(px(17.))
        .text_color(colors.gray_ink)
}

/// The answer for a file or a folder.
pub fn pill(answer: String, tone: Tone, colors: &Colors) -> Div {
    let (ink, soft) = colors.tone(tone);
    div()
        .px(px(8.))
        .py(px(2.))
        .rounded(px(6.))
        .bg(soft)
        .text_color(ink)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(answer)
}

/// In the time zone of the computer.
pub fn date(time: std::time::SystemTime) -> String {
    let time = Timestamp::try_from(time);
    let time = time.map(|time| time.to_zoned_datetime(TimeZone::system()));
    time.map(|time| time.date().to_string()).unwrap_or_default()
}
