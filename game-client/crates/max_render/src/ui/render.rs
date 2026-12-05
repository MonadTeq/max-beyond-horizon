//! UI rendering: the box skin slots, the procedural theme drawing of every
//! widget and the HD skin path.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

/// Box part of a widget that a pre-baked skin can supply (`remaster-hd.md` §R5).
///
/// [`render_ui`] paints these parts procedurally from [`UiTheme`] (a fill and a
/// 1 px border). The HD remaster may substitute pre-baked RGBA8 art for any
/// part through [`UiBoxPainter`]; a part without a skin keeps the procedural
/// drawing, so the fallback is per part (guardrail 4 of the remaster plan).
///
/// The names are stable manifest slots (`max_assets::remaster::ui_skin_tag`),
/// not display strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UiBox {
    /// The themed screen background ([`UiTheme::background`]).
    Background,
    /// Background of input fields and lists (also inside the list box).
    Panel,
    /// A normal button.
    Button,
    /// A button under the cursor or in focus.
    ButtonHover,
    /// A disabled button.
    ButtonDisabled,
    /// The selected list row.
    Selection,
}

impl UiBox {
    /// Every slot, in drawing order (the order the remaster manifest lists them).
    pub const ALL: [Self; 6] = [
        Self::Background,
        Self::Panel,
        Self::Button,
        Self::ButtonHover,
        Self::ButtonDisabled,
        Self::Selection,
    ];

    /// Stable slot name used in the manifest tag (`button_hover`, ...).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Background => "background",
            Self::Panel => "panel",
            Self::Button => "button",
            Self::ButtonHover => "button_hover",
            Self::ButtonDisabled => "button_disabled",
            Self::Selection => "selection",
        }
    }
}

/// A source of pre-baked widget box art (`remaster-hd.md` §R5).
///
/// Implemented by `max_render::hd_chrome::HdUiSkin`. [`render_ui_with_skin`]
/// asks the painter for each box; `false` means "no HD art for this part", and
/// the procedural theme drawing of [`render_ui`] is used instead.
///
/// A painter never changes widget geometry: the rectangles it receives are the
/// logical widget rectangles, so layout and [`UiState::hit_test`] are untouched.
pub trait UiBoxPainter {
    /// Paints the box `part` of `rect` into `dst`; `true` when it handled the
    /// box (the procedural fill and border are then skipped).
    fn paint_box(&self, dst: &mut RgbaBuffer, rect: Rect, part: UiBox) -> bool;
}

/// Draws the UI into the buffer.
///
/// First fills the background (if the theme is not transparent), then draws in order
/// the labels, fields, lists and buttons: background → frame → selection → text.
///
/// This is the pixel-perfect (no HD skin) path; [`render_ui_with_skin`] is the
/// same renderer with a source of pre-baked box art.
pub fn render_ui(buffer: &mut RgbaBuffer, ui: &UiState) {
    render_ui_with_skin(buffer, ui, None);
}

/// Draws the UI with an optional HD box skin (`remaster-hd.md` §R5).
///
/// The geometry is exactly that of [`render_ui`]: `ui` is read-only, widget
/// rectangles, layout and [`UiState::hit_test`] are never touched, and the
/// caller keeps the 640×480 logical coordinates. For each box the painter is
/// asked first; a part it does not handle is drawn procedurally by the theme,
/// so a partial HD skin (or `None`) renders every widget as before.
///
/// `skin` is `None` for the byte-for-byte 1:1 path; a skin that reports
/// "no HD" for every part (e.g. a `PixelPerfect` `HdUiSkin`) is byte-identical
/// to `None`.
pub fn render_ui_with_skin(buffer: &mut RgbaBuffer, ui: &UiState, skin: Option<&dyn UiBoxPainter>) {
    let theme = ui.theme;

    if !theme.background.is_transparent() {
        let bounds = Rect::new(0, 0, buffer.width() as i32, buffer.height() as i32);

        if !paint_box(buffer, skin, bounds, UiBox::Background) {
            buffer.fill(theme.background);
        }
    }

    for (index, widget) in ui.widgets.iter().enumerate() {
        let focused = ui.focus == Some(index);
        let hovered = ui.hover == Some(index);

        match widget {
            Widget::Label(label) => {
                let color = label.color.unwrap_or(theme.text);
                let max_chars = ((label.rect.width - 4).max(0) / GLYPH_WIDTH) as usize;
                let text = fit_text(&label.text, max_chars);
                let y = label.rect.y + (label.rect.height - GLYPH_HEIGHT) / 2;

                draw_text_line(buffer, label.rect.x + 2, y, &text, color);
            }
            Widget::Button(button) => {
                let fill = if !button.enabled {
                    theme.button_disabled
                } else if focused || hovered {
                    theme.button_hover
                } else {
                    theme.button
                };
                let border = if focused { theme.accent } else { theme.border };
                let part = if !button.enabled {
                    UiBox::ButtonDisabled
                } else if focused || hovered {
                    UiBox::ButtonHover
                } else {
                    UiBox::Button
                };

                if !paint_box(buffer, skin, button.rect, part) {
                    buffer.fill_rect(button.rect.into(), fill);
                    stroke_rect(buffer, button.rect, border);
                }

                let color = if button.enabled {
                    theme.text
                } else {
                    theme.text_disabled
                };
                let max_chars = ((button.rect.width - 8).max(0) / GLYPH_WIDTH) as usize;
                let label = fit_text(&button.label, max_chars);
                let text_width = crate::text::line_width(&label);
                let x = if text_width + 8 <= button.rect.width {
                    button.rect.x + (button.rect.width - text_width) / 2
                } else {
                    button.rect.x + 4
                };
                let y = button.rect.y + (button.rect.height - GLYPH_HEIGHT) / 2;

                draw_text_line(buffer, x, y, &label, color);
            }
            Widget::TextBox(text_box) => {
                let border = if focused { theme.accent } else { theme.border };

                if !paint_box(buffer, skin, text_box.rect, UiBox::Panel) {
                    buffer.fill_rect(text_box.rect.into(), theme.panel);
                    stroke_rect(buffer, text_box.rect, border);
                }

                let empty = text_box.text.is_empty();
                let value = if empty {
                    &text_box.placeholder
                } else {
                    &text_box.text
                };
                let mut line = if text_box.label.is_empty() {
                    value.clone()
                } else {
                    format!("{}: {}", text_box.label, value)
                };

                if focused {
                    line.push('_');
                }

                let max_chars = ((text_box.rect.width - 8).max(0) / GLYPH_WIDTH) as usize;
                let line = fit_text(&line, max_chars);
                let color = if empty {
                    theme.text_disabled
                } else {
                    theme.text
                };
                let y = text_box.rect.y + (text_box.rect.height - GLYPH_HEIGHT) / 2;

                draw_text_line(buffer, text_box.rect.x + 4, y, &line, color);
            }
            Widget::ListBox(list) => {
                let border = if focused || hovered {
                    theme.accent
                } else {
                    theme.border
                };

                if !paint_box(buffer, skin, list.rect, UiBox::Panel) {
                    buffer.fill_rect(list.rect.into(), theme.panel);
                    stroke_rect(buffer, list.rect, border);
                }

                if list.items.is_empty() {
                    draw_text_line(
                        buffer,
                        list.rect.x + 4,
                        list.rect.y + (list.row_height - GLYPH_HEIGHT) / 2,
                        "(empty)",
                        theme.text_disabled,
                    );
                    continue;
                }

                let row_height = list.row_height.max(GLYPH_HEIGHT);

                for row in 0..list.visible_rows() {
                    let index = list.scroll + row;
                    let Some(item) = list.items.get(index) else {
                        break;
                    };
                    let row_rect = Rect::new(
                        list.rect.x + 2,
                        list.rect.y + row as i32 * row_height,
                        list.rect.width - 4,
                        row_height,
                    );

                    if list.selected == Some(index)
                        && !paint_box(buffer, skin, row_rect, UiBox::Selection)
                    {
                        buffer.fill_rect(row_rect.into(), theme.selection);
                    }

                    let color = if list.selected == Some(index) {
                        theme.selection_text
                    } else {
                        theme.text
                    };
                    let max_chars = ((row_rect.width - 8).max(0) / GLYPH_WIDTH) as usize;
                    let text = fit_text(item, max_chars);
                    let y = row_rect.y + (row_rect.height - GLYPH_HEIGHT) / 2;

                    draw_text_line(buffer, row_rect.x + 4, y, &text, color);
                }
            }
        }
    }
}

/// Asks the skin to paint one box; `false` — the procedural theme drawing is used.
fn paint_box(
    buffer: &mut RgbaBuffer,
    skin: Option<&dyn UiBoxPainter>,
    rect: Rect,
    part: UiBox,
) -> bool {
    skin.is_some_and(|skin| skin.paint_box(buffer, rect, part))
}

/// Draws a 1 px frame along the edges of the rectangle.
fn stroke_rect(buffer: &mut RgbaBuffer, rect: Rect, color: Rgba) {
    if rect.is_empty() {
        return;
    }

    buffer.fill_rect(PixelRect::new(rect.x, rect.y, rect.width, 1), color);
    buffer.fill_rect(
        PixelRect::new(rect.x, rect.bottom() - 1, rect.width, 1),
        color,
    );
    buffer.fill_rect(PixelRect::new(rect.x, rect.y, 1, rect.height), color);
    buffer.fill_rect(
        PixelRect::new(rect.right() - 1, rect.y, 1, rect.height),
        color,
    );
}

/// Truncates the string to `max_chars` characters (the font is monospaced).
fn fit_text(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        text.chars().take(max_chars).collect()
    }
}
