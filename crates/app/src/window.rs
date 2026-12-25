//! The main window. It only shows a placeholder for now.

use gpui_kit::component::{ActiveTheme, Theme};
use gpui_kit::*;

const TITLE: &str = "SleekTwin";

pub struct MainWindow {
    _appearance: Subscription,
}

impl MainWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Theme::sync_system_appearance(Some(window), cx);
        Self {
            // Follow the system when it switches between light and dark while the app is open.
            _appearance: cx.observe_window_appearance(window, |_, window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
                cx.notify();
            }),
        }
    }
}

impl Render for MainWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("main")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(TITLE),
            )
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("Nothing to check yet: the app is being built."),
            )
    }
}

fn options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(1360.), px(860.)), cx)),
        window_min_size: Some(size(px(960.), px(600.))),
        titlebar: Some(TitlebarOptions {
            title: Some(TITLE.into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub fn open(cx: &mut App) {
    let options = options(cx);
    gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| MainWindow::new(window, cx))
    })
    .detach_and_log_err(cx);
}

#[cfg(test)]
mod tests {
    // Named imports: a glob would bring in GPUI's `test`, which hides the standard one it expands to.
    use super::MainWindow;
    use gpui_kit::{TestAppContext, test::TestWindowExt};

    #[gpui_kit::test]
    fn main_window_fills_its_frame(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (_, cx) = cx.add_window_view(MainWindow::new);
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("main").bounds().size, window.viewport_size());
        });
    }
}
