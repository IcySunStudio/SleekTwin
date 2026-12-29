//! The widths of the two sides, which the user can change.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    /// The chosen folders.
    Left,
    /// The details of the selected row.
    Right,
}

/// What the user chose, in pixels. Nothing means the usual width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Widths {
    left: Option<u16>,
    right: Option<u16>,
}

/// What is drawn in a window of a given width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub left: f32,
    /// Not shown when the rows need its place.
    pub right: Option<f32>,
    pub with_dates: bool,
    /// Whether all the buttons fit below the rows, next to what is ticked.
    pub is_wide: bool,
}

impl Panel {
    /// The smallest, the usual and the largest width.
    fn limits(self) -> (f32, f32, f32) {
        match self {
            Panel::Left => (220., 280., 520.),
            Panel::Right => (240., 320., 720.),
        }
    }
}

/// What the rows and their filters need between the two sides, without the dates and with them.
const ROWS: f32 = 680.;
const ROWS_WITH_DATES: f32 = 740.;
/// What the bottom of the window needs for all its buttons.
const WIDE: f32 = 920.;

impl Widths {
    pub fn layout(&self, window: f32) -> Layout {
        let (smallest, usual, largest) = Panel::Left.limits();
        let left = self.left.map_or(usual, f32::from).min(largest);
        let left = left.min(window - ROWS).max(smallest);
        let (smallest, usual, largest) = Panel::Right.limits();
        let right = self.right.map_or(usual, f32::from).clamp(smallest, largest);
        let right = right.min(window - left - ROWS);
        let right = (right >= smallest).then_some(right);
        Layout {
            left,
            right,
            with_dates: window - left - right.unwrap_or(0.) >= ROWS_WITH_DATES,
            is_wide: window - left >= WIDE,
        }
    }

    /// Follows the mouse. The other side does not move, and the rows keep the place they need.
    pub fn resize(&mut self, panel: Panel, width: f32, window: f32) {
        let now = self.layout(window);
        let (smallest, _, largest) = panel.limits();
        let other = match panel {
            Panel::Left => now.right.unwrap_or(0.),
            Panel::Right => now.left,
        };
        let largest = largest.min(window - other - ROWS).max(smallest);
        *self.chosen(panel) = Some(width.clamp(smallest, largest) as u16);
    }

    pub fn reset(&mut self, panel: Panel) {
        *self.chosen(panel) = None;
    }

    fn chosen(&mut self, panel: Panel) -> &mut Option<u16> {
        match panel {
            Panel::Left => &mut self.left,
            Panel::Right => &mut self.right,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_windows_keep_the_rows() {
        let usual = Widths::default();
        let expected = Layout {
            left: 280.,
            right: Some(320.),
            with_dates: true,
            is_wide: true,
        };
        assert_eq!(usual.layout(1440.), expected);
        for window in 600..2000 {
            let window = window as f32;
            let Layout { left, right, .. } = usual.layout(window);
            assert!((220. ..=280.).contains(&left), "{left} in {window}");
            assert!(right.is_none_or(|right| (240. ..=320.).contains(&right)));
            let rows = window - left - right.unwrap_or(0.);
            assert!(rows >= ROWS.min(window - 220.), "{rows} in {window}");
        }
        assert_eq!(usual.layout(960.).right, None);
    }

    #[test]
    fn a_side_stops_before_it_hides_the_other_one() {
        let mut widths = Widths::default();
        widths.resize(Panel::Right, 5000., 1440.);
        let Layout { left, right, .. } = widths.layout(1440.);
        assert_eq!((left, right), (280., Some(480.)));
        widths.resize(Panel::Left, 5000., 1440.);
        assert_eq!(widths.layout(1440.).left, 280.);
        widths.resize(Panel::Left, 0., 1440.);
        assert_eq!(widths.layout(1440.).left, 220.);
        widths.resize(Panel::Right, 0., 1440.);
        assert_eq!(widths.layout(1440.).right, Some(240.));
        widths.reset(Panel::Left);
        widths.reset(Panel::Right);
        assert_eq!(widths, Widths::default());
    }

    #[test]
    fn a_large_side_shrinks_with_the_window_and_comes_back() {
        let mut widths = Widths::default();
        widths.resize(Panel::Right, 700., 1900.);
        assert_eq!(widths.layout(1900.).right, Some(700.));
        assert_eq!(widths.layout(1440.).right, Some(480.));
        assert_eq!(widths.layout(1900.).right, Some(700.));
    }
}
