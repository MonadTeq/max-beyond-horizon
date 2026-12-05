//! Screen widgets of the client's UI: points, rectangles, buttons, input
//! fields, lists and labels.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

/// A point in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    /// Coordinate along x.
    pub x: i32,
    /// Coordinate along y.
    pub y: i32,
}

impl Point {
    /// Point `(x, y)`.
    #[inline]
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// A rectangle in screen pixels: top-left corner + size.
///
/// The right (`right`) and bottom (`bottom`) edges are exclusive — as with
/// [`PixelRect`], so neighboring rectangles do not overlap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width (may be 0).
    pub width: i32,
    /// Height (may be 0).
    pub height: i32,
}

impl Rect {
    /// Rectangle from a corner and a size.
    #[inline]
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Rectangle from two corners (in any order).
    #[inline]
    pub fn from_corners(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self {
            x: x0.min(x1),
            y: y0.min(y1),
            width: (x1 - x0).abs(),
            height: (y1 - y0).abs(),
        }
    }

    /// Right edge (exclusive).
    #[inline]
    pub const fn right(self) -> i32 {
        self.x + self.width
    }

    /// Bottom edge (exclusive).
    #[inline]
    pub const fn bottom(self) -> i32 {
        self.y + self.height
    }

    /// The area is zero or negative.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// The point is inside the rectangle (the edges are not included).
    #[inline]
    pub const fn contains(self, point: Point) -> bool {
        point.x >= self.x && point.y >= self.y && point.x < self.right() && point.y < self.bottom()
    }

    /// Center of the rectangle.
    #[inline]
    pub const fn center(self) -> Point {
        Point::new(self.x + self.width / 2, self.y + self.height / 2)
    }

    /// Shrinks the rectangle by `dx`/`dy` on each side.
    #[inline]
    pub fn inset(self, dx: i32, dy: i32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            width: (self.width - dx * 2).max(0),
            height: (self.height - dy * 2).max(0),
        }
    }

    /// Intersection (empty — `None`).
    pub fn intersect(self, other: Self) -> Option<Self> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());

        (x0 < x1 && y0 < y1).then(|| Self::from_corners(x0, y0, x1, y1))
    }
}

impl From<Rect> for PixelRect {
    fn from(rect: Rect) -> Self {
        Self::new(rect.x, rect.y, rect.width, rect.height)
    }
}

/// A button with a caption.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    /// Text on the button.
    pub label: String,
    /// Area of the button.
    pub rect: Rect,
    /// A disabled button cannot be pressed and is drawn gray.
    pub enabled: bool,
}

impl Button {
    /// Enabled button.
    pub fn new(label: impl Into<String>, rect: Rect) -> Self {
        Self {
            label: label.into(),
            rect,
            enabled: true,
        }
    }

    /// Disables/enables the button.
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Whether the point hits the enabled button.
    pub fn hit_test(&self, point: Point) -> bool {
        self.enabled && self.rect.contains(point)
    }
}

/// Single-line input field.
///
/// The cursor is always at the end: that is enough for the UI skeleton, and keyboard
/// input reduces to [`TextBox::push_char`] / [`TextBox::backspace`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextBox {
    /// Field label (drawn as `label: value`).
    pub label: String,
    /// Entered value.
    pub text: String,
    /// Hint when the value is empty.
    pub placeholder: String,
    /// Area of the field.
    pub rect: Rect,
    /// Maximum number of characters.
    pub max_chars: usize,
}

impl TextBox {
    /// Empty field with a label and an area.
    pub fn new(label: impl Into<String>, rect: Rect) -> Self {
        Self {
            label: label.into(),
            text: String::new(),
            placeholder: String::new(),
            rect,
            max_chars: 32,
        }
    }

    /// Field with a ready value and a hint.
    pub fn with_value(
        label: impl Into<String>,
        value: impl Into<String>,
        placeholder: impl Into<String>,
        rect: Rect,
    ) -> Self {
        Self {
            label: label.into(),
            text: value.into(),
            placeholder: placeholder.into(),
            rect,
            max_chars: 32,
        }
    }

    /// Limits the number of characters.
    pub fn with_max_chars(mut self, max_chars: usize) -> Self {
        self.max_chars = max_chars;
        self
    }

    /// Current value.
    pub fn value(&self) -> &str {
        &self.text
    }

    /// Sets the value (truncated by `max_chars`).
    pub fn set_value(&mut self, value: impl Into<String>) {
        self.text = value.into().chars().take(self.max_chars).collect();
    }

    /// Appends a printable ASCII character; `false` if the character was not accepted.
    pub fn push_char(&mut self, ch: char) -> bool {
        if !(ch.is_ascii_graphic() || ch == ' ') {
            return false;
        }
        if self.text.chars().count() >= self.max_chars {
            return false;
        }

        self.text.push(ch);
        true
    }

    /// Removes the last character; `false` if the field is already empty.
    pub fn backspace(&mut self) -> bool {
        self.text.pop().is_some()
    }

    /// Clears the field.
    pub fn clear(&mut self) {
        self.text.clear();
    }

    /// Whether the point hits the field.
    pub fn hit_test(&self, point: Point) -> bool {
        self.rect.contains(point)
    }
}

/// A list of strings with selection and vertical scrolling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListBox {
    /// Lines of the list.
    pub items: Vec<String>,
    /// Area of the list.
    pub rect: Rect,
    /// Selected index (may be outside the visible part).
    pub selected: Option<usize>,
    /// First visible line.
    pub scroll: usize,
    /// Line height in pixels.
    pub row_height: i32,
}

impl ListBox {
    /// Empty list with a 14 px line.
    pub fn new(rect: Rect) -> Self {
        Self {
            items: Vec::new(),
            rect,
            selected: None,
            scroll: 0,
            row_height: 14,
        }
    }

    /// List with ready lines.
    pub fn with_items(rect: Rect, items: Vec<String>) -> Self {
        let mut list = Self::new(rect);
        list.items = items;
        list.selected = (!list.items.is_empty()).then_some(0);
        list
    }

    /// How many lines fit into the visible part.
    pub fn visible_rows(&self) -> usize {
        if self.row_height <= 0 || self.rect.height <= 0 {
            0
        } else {
            (self.rect.height / self.row_height) as usize
        }
    }

    /// Selects a line, scrolling to it.
    pub fn select(&mut self, index: usize) {
        if self.items.is_empty() {
            self.selected = None;
            self.scroll = 0;
            return;
        }

        let index = index.min(self.items.len() - 1);
        self.selected = Some(index);
        self.ensure_visible();
    }

    /// Moves the selection (clamped at the bounds, without wrapping around).
    pub fn select_next(&mut self, delta: isize) {
        if self.items.is_empty() {
            self.selected = None;
            return;
        }

        let current = self.selected.unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, self.items.len() as isize - 1) as usize;
        self.select(next);
    }

    /// Scrolls so that the selected line is visible.
    pub fn ensure_visible(&mut self) {
        let Some(selected) = self.selected else {
            self.scroll = 0;
            return;
        };
        let visible = self.visible_rows().max(1);

        if selected < self.scroll {
            self.scroll = selected;
        } else if selected >= self.scroll + visible {
            self.scroll = selected + 1 - visible;
        }

        self.scroll = self.scroll.min(self.items.len().saturating_sub(1));
    }

    /// The line under the point (taking scrolling into account).
    pub fn row_at(&self, point: Point) -> Option<usize> {
        if !self.rect.contains(point) || self.row_height <= 0 {
            return None;
        }

        let row = ((point.y - self.rect.y) / self.row_height).max(0) as usize;
        let index = self.scroll + row;

        (row < self.visible_rows() && index < self.items.len()).then_some(index)
    }

    /// Whether the point hits the list.
    pub fn hit_test(&self, point: Point) -> bool {
        self.rect.contains(point)
    }
}

/// Text label (heading, status, hint).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// Text.
    pub text: String,
    /// Area (the text is aligned to the left and centered vertically).
    pub rect: Rect,
    /// Custom color; `None` — the theme color [`UiTheme::text`].
    pub color: Option<Rgba>,
}

impl Label {
    /// Label with text and an area.
    pub fn new(text: impl Into<String>, rect: Rect) -> Self {
        Self {
            text: text.into(),
            rect,
            color: None,
        }
    }

    /// Label of an explicit color.
    pub fn colored(text: impl Into<String>, rect: Rect, color: Rgba) -> Self {
        Self {
            text: text.into(),
            rect,
            color: Some(color),
        }
    }
}

/// Screen widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Widget {
    /// Button.
    Button(Button),
    /// Input field.
    TextBox(TextBox),
    /// List.
    ListBox(ListBox),
    /// Text label.
    Label(Label),
}

impl Widget {
    /// Area of the widget.
    pub fn rect(&self) -> Rect {
        match self {
            Self::Button(widget) => widget.rect,
            Self::TextBox(widget) => widget.rect,
            Self::ListBox(widget) => widget.rect,
            Self::Label(widget) => widget.rect,
        }
    }

    /// Changes the area of the widget (used by [`layout`]).
    pub fn set_rect(&mut self, rect: Rect) {
        match self {
            Self::Button(widget) => widget.rect = rect,
            Self::TextBox(widget) => widget.rect = rect,
            Self::ListBox(widget) => widget.rect = rect,
            Self::Label(widget) => widget.rect = rect,
        }
    }

    /// Whether the widget can receive focus/clicks.
    pub fn is_interactive(&self) -> bool {
        !matches!(self, Self::Label(_))
    }

    /// Whether the widget is enabled (only a button has `enabled`).
    pub fn is_enabled(&self) -> bool {
        match self {
            Self::Button(button) => button.enabled,
            _ => true,
        }
    }

    /// Whether the point hits the clickable part of the widget.
    pub fn hit_test(&self, point: Point) -> bool {
        match self {
            Self::Button(button) => button.hit_test(point),
            Self::TextBox(text_box) => text_box.hit_test(point),
            Self::ListBox(list) => list.hit_test(point),
            Self::Label(_) => false,
        }
    }
}
