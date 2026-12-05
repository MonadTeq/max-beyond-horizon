//! Pure UI primitives for the client's screens: rectangles, buttons, input
//! fields, lists and vertical layout.
//!
//! There is neither SDL nor game logic here: [`render_ui`] draws [`UiState`] into
//! [`RgbaBuffer`], so any screen (menu, lobby, form) is tested by a
//! headless test — a buffer of the required size is enough.
//!
//! Terms:
//!
//! * [`Rect`] — a rectangle in screen pixels, the right/bottom edges are
//!   exclusive;
//! * [`Button`] — a button with a caption and an `enabled` flag; a disabled button
//!   is not included in [`hit_test`];
//! * [`TextBox`] — a single-line field (value + label + hint);
//! * [`ListBox`] — a list of strings with selection and scrolling;
//! * [`UiState`] — widgets + hover/focus + theme; [`render_ui`] draws the background,
//!   buttons, frames, selection and text.
//!
//! The font is the built-in 8×8 from [`crate::text`], so the UI does not depend on
//! `PATCHES.RES` and works before the game data is loaded.
//!
//! ```
//! use max_render::buffer::RgbaBuffer;
//! use max_render::ui::{layout, render_ui, Button, Rect, UiState, Widget};
//!
//! let mut frame = RgbaBuffer::new(120, 60);
//! let rects = layout(Rect::new(10, 10, 100, 40), &[20, 20], 4);
//! let ui = UiState::new(vec![
//!     Widget::Button(Button::new("Create", rects[0])),
//!     Widget::Button(Button::new("Quit", rects[1])),
//! ]);
//! render_ui(&mut frame, &ui);
//! ```

use crate::buffer::{PixelRect, Rgba, RgbaBuffer};
use crate::text::{draw_text_line, GLYPH_HEIGHT, GLYPH_WIDTH};

// The `ui` body is split by concern into private child modules (HR-2.2); their
// items are re-exported below, so the `crate::ui::*` paths are unchanged.
mod render;
mod widget;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::render::{render_ui, render_ui_with_skin, UiBox, UiBoxPainter};
pub use self::widget::{Button, Label, ListBox, Point, Rect, TextBox, Widget};

/// UI colors. A dark palette in the spirit of the original M.A.X.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiTheme {
    /// Screen background; `TRANSPARENT` — do not fill (e.g. over the map).
    pub background: Rgba,
    /// Background of fields and lists.
    pub panel: Rgba,
    /// Normal button.
    pub button: Rgba,
    /// Button under the cursor/in focus.
    pub button_hover: Rgba,
    /// Disabled button.
    pub button_disabled: Rgba,
    /// Normal frame.
    pub border: Rgba,
    /// Focus frame.
    pub accent: Rgba,
    /// Main text.
    pub text: Rgba,
    /// Text of a hint/disabled element.
    pub text_disabled: Rgba,
    /// Background of the selected list line.
    pub selection: Rgba,
    /// Text of the selected line.
    pub selection_text: Rgba,
}

impl Default for UiTheme {
    fn default() -> Self {
        Self {
            background: Rgba::rgb(12, 16, 24),
            panel: Rgba::rgb(22, 28, 40),
            button: Rgba::rgb(52, 64, 88),
            button_hover: Rgba::rgb(76, 96, 136),
            button_disabled: Rgba::rgb(38, 42, 50),
            border: Rgba::rgb(120, 140, 180),
            accent: Rgba::rgb(240, 196, 96),
            text: Rgba::rgb(232, 236, 244),
            text_disabled: Rgba::rgb(128, 132, 140),
            selection: Rgba::rgb(72, 112, 176),
            selection_text: Rgba::rgb(255, 255, 255),
        }
    }
}

/// UI state: widgets, hover, focus and theme.
///
/// `hover`/`focus` are indices into [`UiState::widgets`]. [`hit_test`] itself
/// skips labels and disabled buttons, so hover can be stored
/// as `mouse.and_then(|point| ui.hit_test(point))`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UiState {
    /// Widgets in drawing order (the last one is on top for hit-test).
    pub widgets: Vec<Widget>,
    /// Index of the widget under the cursor.
    pub hover: Option<usize>,
    /// Index of the widget in focus.
    pub focus: Option<usize>,
    /// Colors.
    pub theme: UiTheme,
}

impl UiState {
    /// UI with widgets and the default theme.
    pub fn new(widgets: Vec<Widget>) -> Self {
        Self {
            widgets,
            ..Self::default()
        }
    }

    /// UI with an explicit theme.
    pub fn with_theme(widgets: Vec<Widget>, theme: UiTheme) -> Self {
        Self {
            widgets,
            hover: None,
            focus: None,
            theme,
        }
    }

    /// Topmost clickable widget under the point.
    pub fn hit_test(&self, point: Point) -> Option<usize> {
        self.widgets
            .iter()
            .enumerate()
            .rev()
            .find(|(_, widget)| widget.hit_test(point))
            .map(|(index, _)| index)
    }

    /// Recomputes `hover` from the cursor position.
    pub fn set_hover(&mut self, mouse: Option<Point>) {
        self.hover = mouse.and_then(|point| self.hit_test(point));
    }

    /// Button by index.
    pub fn button(&self, index: usize) -> Option<&Button> {
        match self.widgets.get(index) {
            Some(Widget::Button(button)) => Some(button),
            _ => None,
        }
    }

    /// Mutable button by index.
    pub fn button_mut(&mut self, index: usize) -> Option<&mut Button> {
        match self.widgets.get_mut(index) {
            Some(Widget::Button(button)) => Some(button),
            _ => None,
        }
    }

    /// List by index.
    pub fn list_box(&self, index: usize) -> Option<&ListBox> {
        match self.widgets.get(index) {
            Some(Widget::ListBox(list)) => Some(list),
            _ => None,
        }
    }

    /// Mutable list by index.
    pub fn list_box_mut(&mut self, index: usize) -> Option<&mut ListBox> {
        match self.widgets.get_mut(index) {
            Some(Widget::ListBox(list)) => Some(list),
            _ => None,
        }
    }

    /// Input field by index.
    pub fn text_box(&self, index: usize) -> Option<&TextBox> {
        match self.widgets.get(index) {
            Some(Widget::TextBox(text_box)) => Some(text_box),
            _ => None,
        }
    }

    /// Mutable input field by index.
    pub fn text_box_mut(&mut self, index: usize) -> Option<&mut TextBox> {
        match self.widgets.get_mut(index) {
            Some(Widget::TextBox(text_box)) => Some(text_box),
            _ => None,
        }
    }
}

/// Topmost clickable widget under the point (free function).
pub fn hit_test(ui: &UiState, point: Point) -> Option<usize> {
    ui.hit_test(point)
}

/// Vertical layout: rectangles top to bottom inside `area`.
///
/// `heights` are the element heights, `gap` is the spacing between them. Returns as many
/// rectangles as heights were passed; the width is the width of `area`.
pub fn layout(area: Rect, heights: &[i32], gap: i32) -> Vec<Rect> {
    let gap = gap.max(0);
    let mut y = area.y;

    heights
        .iter()
        .map(|&height| {
            let height = height.max(0);
            let rect = Rect::new(area.x, y, area.width, height);
            y += height + gap;
            rect
        })
        .collect()
}

/// Vertical layout of equal elements.
pub fn layout_uniform(area: Rect, count: usize, item_height: i32, gap: i32) -> Vec<Rect> {
    layout(area, &vec![item_height.max(0); count], gap)
}

impl UiState {
    /// Lays out all widgets vertically (changes their `rect`).
    pub fn layout_vertical(&mut self, area: Rect, item_height: i32, gap: i32) {
        let rects = layout_uniform(area, self.widgets.len(), item_height, gap);

        for (widget, rect) in self.widgets.iter_mut().zip(rects) {
            widget.set_rect(rect);
        }
    }
}

#[cfg(test)]
#[path = "ui_tests.rs"]
mod tests;
