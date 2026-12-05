//! The unit selector: palette, lines and the foreground blit.
//!
//! Split from `render` under HR-2.2; behaviour-neutral.

use super::*;

/// Palette for the selection/construction markers without assets: index `0xFF` — white,
/// `0x00` — black.
pub(crate) fn fallback_selector_palette() -> PaletteRgba {
    let mut palette = [[0u8, 0, 0, 255]; 256];
    palette[0xFF] = [255, 255, 255, 255];
    palette
}

/// Pixel segment with clipping by the buffer (only horizontal or
/// vertical — there are no other `draw_line` in `GameManager_DrawUnitSelector`).
pub(crate) fn selector_line(
    frame: &mut RgbaBuffer,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: Rgba,
) -> u32 {
    let mut painted = 0;

    if y0 == y1 {
        let y = y0;
        for x in x0.min(x1)..=x0.max(x1) {
            if frame.set(x, y, color) {
                painted += 1;
            }
        }
    } else if x0 == x1 {
        let x = x0;
        for y in y0.min(y1)..=y0.max(y1) {
            if frame.set(x, y, color) {
                painted += 1;
            }
        }
    }

    painted
}

/// Selected unit indicator — `GameManager_DrawUnitSelector`
/// (`game_manager.cpp:744-836`), called from `DrawMap_RenderUnit`
/// (`drawmap.cpp:813-833`).
///
/// `anchor` — the screen center of the sprite (`UnitInfo::x/y`, i.e. the cell center,
/// for `BUILDING` — `+31`, for the builder — with the tape shift). `is_building`
/// selects the corner length: C++ `size1` = 32 for a building and 16 for the others, the frame
/// step `size2` = 128/64, the anchor "half-size" — 64/32; everything is converted to
/// screen pixels as `value * 64 / Gfx_MapScalingFactor` =
/// `value * zoom / 64`.
///
/// The map always passes `double_marker = true`, so **three** nested
/// frames are drawn: color `marker_color`, `marker_color ^ 0xFF`,
/// `marker_color` (the inner frame is 1 px closer and 2 px shorter).
/// Returns the number of drawn pixels.
pub fn draw_unit_selector(
    frame: &mut RgbaBuffer,
    palette: &PaletteRgba,
    anchor: (i32, i32),
    is_building: bool,
    zoom: u32,
    marker_color: u8,
) -> u32 {
    let zoom = zoom.max(1) as i32;
    let (size1_world, size2_world, half_world) = if is_building {
        (32, 128, 64)
    } else {
        (16, 64, 32)
    };

    let mut size1 = size1_world * zoom / 64;
    let mut size2 = size2_world * zoom / 64 - 2;
    let half = half_world * zoom / 64;
    let mut offsetx = anchor.0 - half + 1;
    let mut offsety = anchor.1 - half + 1;
    let mut color = marker_color;
    let mut painted = 0;

    for _ in 0..3 {
        let rgba = Rgba::from_rgba(palette[usize::from(color)]);
        let x0 = offsetx;
        let y0 = offsety;

        // Top-left.
        painted += selector_line(frame, x0, y0, x0 + size1, y0, rgba);
        painted += selector_line(frame, x0, y0, x0, y0 + size1, rgba);

        let x1 = x0 + size2;

        // Top-right.
        painted += selector_line(frame, x1 - size1, y0, x1, y0, rgba);
        painted += selector_line(frame, x1, y0, x1, y0 + size1, rgba);

        let y1 = y0 + size2;

        // Bottom-right.
        painted += selector_line(frame, x1 - size1, y1, x1, y1, rgba);
        painted += selector_line(frame, x1, y1, x1, y1 - size1, rgba);

        // Bottom-left.
        painted += selector_line(frame, x0, y1, x0 + size1, y1, rgba);
        painted += selector_line(frame, x0, y1, x0, y1 - size1, rgba);

        size2 -= 2;
        offsetx += 1;
        offsety += 1;
        size1 -= 1;
        color ^= 0xFF;
    }

    painted
}

/// A 1:1 UI layer composited over the HD frame ([`App::render_frame_hd`]).
///
/// The remaster keeps the 640×480 layout for the interface (`remaster-hd.md`
/// §R5): these layers are drawn by the historical code and enter the HD frame
/// as the nearest `×S` upscale, the per-asset fallback of the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Foreground {
    /// The in-game panels (`Panels::draw`): buttons, counters, minimap.
    Panels,
    /// The modal windows and dialogs (`App::draw_modals`).
    Modals,
}

/// Copies `source` into `frame` at `(ulx, uly)` with clipping.
pub(crate) fn blit_at(frame: &mut RgbaBuffer, source: &RgbaBuffer, ulx: i32, uly: i32) -> u32 {
    let mut painted = 0;

    for y in 0..source.height() as i32 {
        for x in 0..source.width() as i32 {
            let Some(color) = source.get(x, y) else {
                continue;
            };

            if frame.set(ulx + x, uly + y, color) {
                painted += 1;
            }
        }
    }

    painted
}

/// Composites a 640×480 UI layer over an HD frame as the nearest `×S` upscale.
///
/// Only pixels the layer actually painted are copied (`A = 0` is "untouched"):
/// the layer was drawn into an empty buffer, so the HD frame — chrome, map,
/// sprites — stays visible everywhere the UI did not draw. That is the
/// per-asset fallback: an interface asset without an HD counterpart is the
/// `×S` upscale of its 1:1 picture.
pub(crate) fn composite_upscaled(frame: &mut RgbaBuffer, layer: &RgbaBuffer, factor: u32) {
    let factor = factor.max(1) as i32;

    for y in 0..layer.height() as i32 {
        for x in 0..layer.width() as i32 {
            let Some(color) = layer.get(x, y) else {
                continue;
            };

            if color.is_transparent() {
                continue;
            }

            for dy in 0..factor {
                for dx in 0..factor {
                    frame.set(x * factor + dx, y * factor + dy, color);
                }
            }
        }
    }
}
