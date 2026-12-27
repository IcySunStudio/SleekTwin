//! What the window shows during a scan, instead of the results.

use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::Relaxed;

use gpui_kit::component::progress::Progress as Bar;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sleektwin_core::Phase;
use sleektwin_core::text::{files, number, size};

use crate::colors::Colors;
use crate::time_left;
use crate::window::Scan;

pub fn scanning(scan: &Scan, colors: &Colors) -> AnyElement {
    let is_listing = scan.progress.phase() == Phase::Listing;
    let done = scan.share_done();
    let (large, small) = match is_listing {
        // How many there are is not known yet.
        true => (
            number(load(&scan.progress.files_found)),
            "files found".into(),
        ),
        // 100% is only for the end.
        false => (format!("{}%", (done * 100.) as u32), time_note(scan)),
    };
    div()
        .id("scanning")
        .test_support()
        .flex_1()
        .min_h_0()
        .px(px(20.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(500.))
                .max_w_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(12.))
                        .child(
                            div()
                                .text_size(px(56.))
                                .line_height(px(62.))
                                .font_weight(FontWeight::SEMIBOLD)
                                // Digits of the same width, so that the text after them stays still.
                                .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
                                .child(large),
                        )
                        .child(
                            // On the same line as the large text.
                            div()
                                .pb(px(5.))
                                .text_size(px(16.))
                                .line_height(px(22.))
                                .text_color(colors.muted)
                                .child(small),
                        ),
                )
                .child(
                    div().mt(px(14.)).mb(px(28.)).child(
                        Bar::new("scan-bar")
                            .with_size(px(12.))
                            .rounded(px(6.))
                            .color(colors.ring)
                            .loading(is_listing)
                            .value(done * 100.)
                            .accessibility_label("Scan"),
                    ),
                )
                .children(steps(scan).map(|step| line(step, colors))),
        )
        .into_any_element()
}

/// Above the results, once there are some. `done` goes from 0 to 1.
pub fn band(done: f32, color: Hsla) -> AnyElement {
    div()
        .absolute()
        .bottom_0()
        .left_0()
        .w_full()
        .child(
            Bar::new("scan-band")
                .with_size(px(8.))
                .rounded(px(0.))
                .color(color)
                .value(done * 100.)
                .accessibility_label("Scan"),
        )
        .into_any_element()
}

/// The same as the large screen, on one line.
pub fn note(scan: &Scan) -> String {
    if !scan.has_results {
        // The results on screen are those of before a pause.
        let progress = &scan.progress;
        let found = number(load(&progress.files_found));
        return match progress.phase() {
            Phase::Listing => format!("Looking for changes… {found} files found"),
            _ => "Looking for changes…".into(),
        };
    }
    let percents = (scan.share_done() * 100.) as u32;
    if scan.progress.is_answered() {
        // Everything is known about what is on both sides.
        let left = scan
            .time_left()
            .map(|left| time_left::text(left).to_lowercase());
        let left = left.map(|left| format!(", {left}")).unwrap_or_default();
        return format!("Now comparing the files of the same side: {percents}%{left}");
    }
    let left = match scan.time_left() {
        Some(left) => time_left::text(left).to_lowercase(),
        None => "reading the files that look identical".into(),
    };
    format!("{percents}%, {left}")
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Done,
    Now,
    Later,
}

struct Step {
    state: State,
    title: &'static str,
    note: String,
}

fn steps(scan: &Scan) -> [Step; 3] {
    let progress = &scan.progress;
    let now = progress.phase();
    let step = |phase: Phase, title, note: [String; 2]| {
        let [during, after] = note;
        let (state, note) = match phase as u8 {
            this if this < now as u8 => (State::Done, after),
            this if this == now as u8 => (State::Now, during),
            _ => (State::Later, String::new()),
        };
        Step { state, title, note }
    };
    let found = files(load(&progress.files_found) as usize);
    let done = number(load(&progress.files_done));
    let total = number(load(&progress.files_total));
    let read = size(load(&progress.bytes_done));
    let to_read = size(load(&progress.bytes_total));
    [
        step(Phase::Listing, "List the files", [String::new(), found]),
        step(
            Phase::Comparing,
            "Compare their size, start and end",
            [
                format!("{done} of {total}"),
                files(load(&progress.files_compared) as usize),
            ],
        ),
        step(
            Phase::Confirming,
            "Read in full those that look identical",
            [format!("{read} of {to_read}"), String::new()],
        ),
    ]
}

fn line(step: Step, colors: &Colors) -> Div {
    let mark = div()
        .size(px(22.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full();
    div()
        .px(px(12.))
        .py(px(11.))
        .flex()
        .items_center()
        .gap(px(12.))
        .rounded(px(8.))
        .text_size(px(14.))
        .line_height(px(22.))
        .child(match step.state {
            State::Done => mark
                .bg(colors.green_soft)
                .text_color(colors.green_ink)
                .child(Icon::new(IconName::Check).size(px(14.))),
            State::Now => mark.child(
                Spinner::new()
                    .icon(IconName::LoaderCircle)
                    .with_size(px(20.))
                    .color(colors.ring)
                    .ease(|turn| turn),
            ),
            State::Later => mark.border_2().border_color(colors.control_line),
        })
        .child(div().flex_1().min_w_0().truncate().child(step.title))
        .child(
            div()
                .flex_shrink_0()
                .font_weight(FontWeight::NORMAL)
                .text_color(colors.muted)
                .child(step.note),
        )
        .map(|this| match step.state {
            State::Done => this,
            State::Now => this.bg(colors.soft).font_weight(FontWeight::SEMIBOLD),
            State::Later => this.text_color(colors.muted),
        })
}

fn time_note(scan: &Scan) -> String {
    if scan.progress.phase() == Phase::Comparing {
        return "Looking for files that may be identical".into();
    }
    match scan.time_left() {
        Some(left) => time_left::text(left),
        None => "Reading the files in full".into(),
    }
}

impl Scan {
    /// From 0 to 1. The full reading is most of the time.
    pub fn share_done(&self) -> f32 {
        let progress = &self.progress;
        let share = |done: &AtomicU64, total: &AtomicU64| match load(total) {
            0 => 0.,
            total => (load(done) as f32 / total as f32).min(1.),
        };
        match progress.phase() {
            Phase::Listing => 0.,
            Phase::Comparing => 0.02 + 0.18 * share(&progress.files_done, &progress.files_total),
            Phase::Confirming => 0.2 + 0.8 * share(&progress.bytes_done, &progress.bytes_total),
        }
    }
}

fn load(n: &AtomicU64) -> u64 {
    n.load(Relaxed)
}
