//! What the window does when the app has failed: now, or the last time.

use gpui_kit::*;

use crate::crash::{PAGE, Report};
use crate::window::{MainWindow, Offer};

/// The last report, and its window.
#[derive(Default)]
pub struct Reported {
    pub last: Option<Report>,
    pub is_open: bool,
    /// The user has it, to paste it.
    pub is_copied: bool,
}

impl MainWindow {
    /// Some work has failed, and the window is still there.
    pub fn say_stopped(
        &mut self,
        report: Report,
        text: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.reported.last = Some(report);
        self.show_toast(text, Offer::Report, false, cx);
    }

    pub fn open_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reported.is_open = self.reported.last.is_some();
        self.reported.is_copied = false;
        self.is_about = false;
        self.toast
            .take_if(|toast| matches!(toast.offer, Offer::Report));
        // The shortcuts of the window wait.
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub fn close_report(&mut self, cx: &mut Context<Self>) {
        self.reported.is_open = false;
        cx.notify();
    }

    /// The page stays empty until the user pastes the report: a link with the text would already send it.
    pub fn copy_report(&mut self, cx: &mut Context<Self>) {
        if let Some(report) = &self.reported.last {
            cx.write_to_clipboard(ClipboardItem::new_string(report.text.clone()));
            cx.open_url(PAGE);
            self.reported.is_copied = true;
            cx.notify();
        }
    }

    pub fn close_toast(&mut self, cx: &mut Context<Self>) {
        self.toast = None;
        cx.notify();
    }
}
