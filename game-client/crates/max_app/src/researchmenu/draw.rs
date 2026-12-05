//! Free drawing helpers of the research window (arrow frames).
//!
//! Split from `researchmenu` under HR-2.2; behaviour-neutral.

use super::*;

/// Button rectangle in frame coordinates.
pub(crate) fn frame_rect(rect: PixelRect) -> PixelRect {
    PixelRect::new(
        WINDOW_RECT.ulx + rect.ulx,
        WINDOW_RECT.uly + rect.uly,
        rect.width,
        rect.height,
    )
}

/// Arrow with a disabled variant (`UPGLFT_X`/`UPGRGT_X` 16×16).
pub(crate) fn draw_arrow(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    image: Option<&MenuButtonPair>,
    disabled: Option<&SimpleImage>,
    rect: PixelRect,
    enabled: bool,
) -> u32 {
    let chosen = if enabled {
        image.map(|pair| pair.image(false))
    } else {
        disabled.or_else(|| image.map(|pair| pair.image(false)))
    };

    match chosen {
        Some(chosen) => blit_simple(frame, palette, chosen, rect.ulx, rect.uly, true),
        None => 0,
    }
}
