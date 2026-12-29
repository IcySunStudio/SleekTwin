//! The picture of the selected file: at the top of its details, then in large over the whole window.

use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable, Icon, IconName};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sleektwin_core::text::number;

use super::folders::small;
use super::rows::{file_icon, pill};
use super::{button, toast};
use crate::colors::Colors;
use crate::kind::Kind;
use crate::preview::Preview;
use crate::results::{Item, place};
use crate::session::{Side, name};
use crate::window::MainWindow;

impl MainWindow {
    /// Its place always has the same size, so that nothing moves from one picture to the next. A file without
    /// a picture has no empty place.
    pub fn picture(
        &self,
        item: Item,
        width: f32,
        window: &Window,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.has_content(item) || !self.has_picture {
            return None;
        };
        let pixels = width * window.scale_factor();
        Some(
            div()
                .id("picture")
                .test_support()
                .flex_shrink_0()
                .w_full()
                .h(px((width * 0.75).round()))
                .rounded(px(8.))
                .overflow_hidden()
                .bg(colors.chrome)
                .cursor_pointer()
                .tooltip(|window, cx| Tooltip::new("Show in large (Space)").build(window, cx))
                .on_click(cx.listener(|this, _, window, cx| this.show_large(window, cx)))
                .child(self.content(item, pixels, colors, cx))
                .into_any_element(),
        )
    }

    /// The picture, entire. Without one, the icon of the file and a way to open it.
    fn content(
        &self,
        item: Item,
        width: f32,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let path = self.path_of(item).unwrap_or_default();
        let is_video = Kind::of(&path) == Kind::Video;
        let (mut picture, mut words, mut icon) = (None, None, None);
        match self.previews.get(&path) {
            Preview::Ready(found) => {
                picture = Some(found.fit(width).clone());
            }
            Preview::Nothing => icon = Some(file_icon(&path, colors).size(px(72.))),
            Preview::Reading { is_long: true } => words = Some("Reading…"),
            Preview::Reading { is_long: false } => {}
        }
        let open = match is_video {
            true => Some(("open-video", IconName::Play, "Open video")),
            false if icon.is_some() => Some(("open-file", IconName::ExternalLink, "Open")),
            false => None,
        };
        let open = open.map(|(id, icon, label)| {
            div()
                .id(id)
                .test_support()
                .h(px(40.))
                .pl(px(13.))
                .pr(px(17.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded_full()
                .bg(colors.strong)
                .text_color(colors.strong_ink)
                .font_weight(FontWeight::SEMIBOLD)
                .child(Icon::new(icon).size(px(16.)))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open(&path, cx);
                }))
        });
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(20.))
            .items_center()
            .justify_center()
            .text_color(colors.muted)
            .children(picture.map(|picture| {
                img(picture)
                    .object_fit(ObjectFit::ScaleDown)
                    .rounded(px(8.))
                    .absolute()
                    .size_full()
            }))
            .children(words)
            .children(icon)
            .children(open)
    }

    /// Over the two sides and the rows. The title bar stays.
    pub fn large(&self, colors: &Colors, cx: &mut Context<Self>) -> Option<AnyElement> {
        let results = self.results.as_ref().filter(|_| self.is_large)?;
        let item = self.selected?;
        let path = results.path(item);
        let (tone, answer) = results.answer(item);
        let folder = path.parent().unwrap_or(path);
        let is_file = |item: &Item| self.has_content(*item) && item.owner() == *item;
        let files = self.rows.iter().map(|row| row.item).filter(is_file);
        let position = files.clone().position(|file| file == item)?;
        let [before, after] = self.files_around();
        let key = |key: &'static str| Keystroke::parse(key).ok().map(Kbd::new);
        let step =
            |id: &'static str, icon, label: &'static str, is_forward: bool, is_there: bool| {
                button(id, "")
                    .outline()
                    .icon(icon)
                    .size(px(40.))
                    .rounded(px(20.))
                    .disabled(!is_there)
                    .accessibility_label(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.focus.focus(window, cx);
                        this.step(is_forward, cx);
                    }))
            };
        let top = div()
            .flex_shrink_0()
            .px(px(16.))
            .py(px(12.))
            .flex()
            .items_center()
            .gap(px(14.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .id("large-name")
                            .test_support()
                            .text_size(px(15.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(name(path)),
                    )
                    .child(small(colors).truncate().child(place(
                        &self.session,
                        Side::Cleanup,
                        folder,
                    ))),
            )
            .child(pill(answer, tone, colors))
            .child(
                button("close-large", "Close")
                    .outline()
                    .children(key("escape"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.focus.focus(window, cx);
                        this.close_large(cx);
                    })),
            );
        let bottom = div()
            .flex_shrink_0()
            .p(px(12.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(20.))
            .child(step(
                "previous-file",
                IconName::ChevronLeft,
                "Previous file",
                false,
                before.is_some(),
            ))
            // Always as wide, so that the buttons around it stay under the mouse.
            .child(
                div()
                    .w(px(270.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(16.))
                    .child(div().text_color(colors.muted).child(format!(
                        "{} of {}",
                        number(position as u64 + 1),
                        number(files.count() as u64)
                    )))
                    .when(self.can_ignore(item), |this| {
                        this.child(
                            button("ignore-large", "Ignore for now")
                                .outline()
                                .h(px(34.))
                                .px(px(12.))
                                .children(key("i"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.focus.focus(window, cx);
                                    this.ignore(item, cx);
                                })),
                        )
                    }),
            )
            .child(step(
                "next-file",
                IconName::ChevronRight,
                "Next file",
                true,
                after.is_some(),
            ));
        Some(
            div()
                .id("large")
                .test_support()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .flex_col()
                .bg(colors.chrome)
                .child(top)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .relative()
                        .px(px(16.))
                        .child(self.content(item, f32::MAX, colors, cx))
                        .children(self.toast.as_ref().map(|t| toast(t, colors, cx))),
                )
                .child(bottom)
                .into_any_element(),
        )
    }
}
