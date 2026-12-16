//! Panel captions and their pixel counts.
//!
//! Split from `panels` under HR-2.2; behaviour-neutral.

use super::*;

/// Button label with the released or pressed/checked palette indices —
/// `Button::SetCaption` (`button.cpp:412-449`) with the two `FontColor`s of
/// `GameManager_MenuInitButtons` (`game_manager.cpp:7834-7846`).
pub fn draw_panel_caption(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    button: PanelButton,
    pressed: bool,
) {
    let (base, outline, shadow) = button.caption_colors(pressed);

    draw_panel_caption_colored(frame, palette, button, base, outline, shadow);
}

/// Button label with explicit palette indices — `Button::SetCaption`
/// (button.cpp:412-449) and the End Turn label baked into the resource
/// (`Text_TextBox(..., 0, 0, w, h, true, true, FontColor(...))`).
///
/// C++ 1:1 geometry: `SetCaption(caption, x, y, …)` shrinks the centering area to
/// `width - x` / `height - y`, then `Text_TextLine` (`text.cpp:772`) centers the line
/// in it: `x = (swidth - (Text_GetWidth + 1)) / 2` (a shift only if > 0),
/// `y = ((height - y) - Text_GetHeight()) / 2 + y`.
pub fn draw_panel_caption_colored(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    button: PanelButton,
    base: u8,
    outline: u8,
    shadow: u8,
) {
    draw_panel_caption_colored_shifted(frame, palette, button, base, outline, shadow, 0, 0);
}

/// Label of the chat/goal slot — `"Chat"` or `"Goal"` by session
/// (`GameManager_MenuInitButtons`, `game_manager.cpp:7794-7800`), with the same
/// up/down colours and geometry as any panel button.
pub fn draw_chat_goal_caption(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    goal: bool,
    pressed: bool,
) {
    let button = PanelButton::Chat;
    let caption = PanelButton::chat_goal_caption(goal);
    let (base, outline, shadow) = button.caption_colors(pressed);
    let font = button.caption_font().font();
    let (x, y) = button.caption_position_for(caption);

    draw_text_gnw_shadowed(
        frame,
        x,
        y,
        font,
        caption,
        palette.rgba(base),
        palette.rgba(outline),
        palette.rgba(shadow),
    );
}

/// [`draw_panel_caption`] at a shifted button position: the widescreen layout
/// moves the right-anchored End Turn button with the frame edge.
pub fn draw_panel_caption_shifted(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    button: PanelButton,
    pressed: bool,
    dx: i32,
    dy: i32,
) {
    let (base, outline, shadow) = button.caption_colors(pressed);

    draw_panel_caption_colored_shifted(frame, palette, button, base, outline, shadow, dx, dy);
}

/// [`draw_panel_caption_colored`] at a shifted button position.
pub fn draw_panel_caption_colored_shifted(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    button: PanelButton,
    base: u8,
    outline: u8,
    shadow: u8,
    dx: i32,
    dy: i32,
) {
    let Some(caption) = button.caption() else {
        return;
    };
    let font = button.caption_font().font();
    let (x, y) = button.caption_position();

    draw_text_gnw_shadowed(
        frame,
        x + dx,
        y + dy,
        font,
        caption,
        palette.rgba(base),
        palette.rgba(outline),
        palette.rgba(shadow),
    );
}

/// Per-layer pixel counts of a button caption drawn in a frame — a **point**
/// check of `Button::SetCaption` (`button.cpp:412-449`).
///
/// `Button::SetCaption` bakes the label into the button picture, so the glyph
/// pixels lie on top of arbitrary picture colours. [`caption_pixels`] rebuilds
/// the same glyph mask with sentinel colours and samples the frame at those
/// pixels only: a glyph shadow pixel is told apart from a picture pixel that
/// merely happens to share its colour.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CaptionPixelCounts {
    /// Glyph-fill pixels in the expected base colour (`0xA2`).
    pub base: u32,
    /// Relief pixels in the expected outline colour (`0xA7` up, `0xA3` down).
    pub outline: u32,
    /// Shadow pixels in the expected shadow colour (`0xE6` up, `0x24` down).
    pub shadow: u32,
    /// Shadow pixels in the **opposite** state's colour — the up/down mix-up
    /// this check exists for.
    pub wrong_shadow: u32,
    /// Glyph pixels of any other colour (a wrong palette index entirely).
    pub other: u32,
}

impl CaptionPixelCounts {
    /// Total number of glyph pixels (all three layers).
    pub const fn total(self) -> u32 {
        self.base + self.outline + self.shadow + self.wrong_shadow + self.other
    }
}

/// Counts the caption glyph pixels of `button` in `frame` by colour.
///
/// `expected` — `(base, outline, shadow)` palette indices of the state that is
/// supposed to be drawn: up `(0xA2, 0xA7, 0xE6)`, down `(0xA2, 0xA3, 0x24)`
/// (`game_manager.cpp:7840-7845`). `wrong_shadow` — the shadow index of the
/// other state: a glyph-shadow pixel painted with it is counted as
/// [`CaptionPixelCounts::wrong_shadow`], not as `other`.
///
/// The mask is rebuilt with the very same draw call the caption uses
/// ([`draw_text_gnw_shadowed`], the port of `Text_TextLine`, `text.cpp:772-808`),
/// so the mask is exactly the set of pixels the caption paints — including the
/// relief overwrite of the lower-right diagonal. Returns `None` for a button
/// without a caption.
pub fn caption_pixels(
    frame: &RgbaBuffer,
    palette: &UiPalette,
    button: PanelButton,
    expected: (u8, u8, u8),
    wrong_shadow: u8,
) -> Option<CaptionPixelCounts> {
    let caption = button.caption()?;
    let font = button.caption_font().font();
    let (x, y) = button.caption_position();
    let width = (font.text_width(caption) + 1).max(1) as u32;
    let height = (font.height() + 1).max(1) as u32;

    let mut mask = RgbaBuffer::filled(width, height, Rgba::from_rgb(MASK_EMPTY));

    draw_text_gnw_shadowed(
        &mut mask,
        0,
        0,
        font,
        caption,
        Rgba::from_rgb(MASK_BASE),
        Rgba::from_rgb(MASK_OUTLINE),
        Rgba::from_rgb(MASK_SHADOW),
    );

    let (base_index, outline_index, shadow_index) = expected;
    let base = palette.rgba(base_index);
    let outline = palette.rgba(outline_index);
    let shadow = palette.rgba(shadow_index);
    let wrong = palette.rgba(wrong_shadow);
    let rgb = |color: Rgba| [color.r, color.g, color.b];
    let (base_rgb, outline_rgb, shadow_rgb, wrong_rgb) =
        (rgb(base), rgb(outline), rgb(shadow), rgb(wrong));
    let mut counts = CaptionPixelCounts::default();

    for row in 0..height as i32 {
        for column in 0..width as i32 {
            let Some(layer) = mask.get(column, row) else {
                continue;
            };
            let Some(pixel) = frame.get(x + column, y + row) else {
                continue;
            };
            let layer = [layer.r, layer.g, layer.b];
            let pixel = [pixel.r, pixel.g, pixel.b];

            match layer {
                MASK_BASE if pixel == base_rgb => counts.base += 1,
                MASK_OUTLINE if pixel == outline_rgb => counts.outline += 1,
                MASK_SHADOW if pixel == shadow_rgb => counts.shadow += 1,
                MASK_SHADOW if pixel == wrong_rgb => counts.wrong_shadow += 1,
                MASK_BASE | MASK_OUTLINE | MASK_SHADOW => counts.other += 1,
                _ => {}
            }
        }
    }

    Some(counts)
}
