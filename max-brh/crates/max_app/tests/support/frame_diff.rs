//! Frames compared across the palette-cycle clock.
//!
//! The colour cycles animate the terrain: the original rotates system-palette
//! slots 96–127 (water) in `World::UpdateColorAnimations`, so two frames drawn at
//! different clock times legitimately differ in the water surface. A test about a
//! unit or a building frame has to compare the picture **without** those terrain
//! pixels; everything else (units, overlays, interface) is compared byte-for-byte.
//!
//! The mask comes from the real terrain renderer, not from a colour heuristic: a
//! pixel is "visible animated terrain" when both frames show the terrain there —
//! either untouched or darkened by the unit shadow (`Rgba::darken`,
//! [`SHADOW_BRIGHTNESS_LEVEL`]) — and the two palette snapshots paint that texel
//! differently. Pixels under an opaque unit sprite stay in the comparison, so a
//! sprite-frame regression is still caught even over water.

#![allow(dead_code)]

use max_app::App;
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::palette::SHADOW_BRIGHTNESS_LEVEL;
use max_render::terrain::PaletteRgba;
use max_render::viewport::Viewport;

/// A rendered frame plus the palette snapshot its terrain was drawn with.
pub struct Frame {
    /// The picture `App::render_frame` produced.
    pub picture: RgbaBuffer,
    palette: PaletteRgba,
}

/// Renders a frame and remembers the palette the terrain was drawn with.
pub fn capture(app: &App) -> Frame {
    let picture = app.render_frame();
    let palette = app.terrain_palette().unwrap_or_else(|| {
        app.assets()
            .expect("the frame tests need the loaded game data")
            .terrain
            .palette()
            .clone()
    });

    Frame { picture, palette }
}

/// Differing pixels between `before` and `after`, excluding the visible animated
/// terrain (the palette-cycle water/snow surfaces and the unit shadows over it).
pub fn changed_pixels(app: &App, before: &Frame, after: &Frame) -> usize {
    assert_eq!(
        (before.picture.width(), before.picture.height()),
        (after.picture.width(), after.picture.height()),
        "the compared frames must have the same size"
    );

    let animated = animated_terrain(app, before, after);
    let mut changed = 0;

    for (index, (left, right)) in before
        .picture
        .pixels()
        .chunks_exact(4)
        .zip(after.picture.pixels().chunks_exact(4))
        .enumerate()
    {
        if left != right && !animated[index] {
            changed += 1;
        }
    }

    changed
}

/// Screen area the map is drawn into and the camera that draws it.
fn map_area(app: &App) -> (PixelRect, Viewport) {
    if app.chrome_active() {
        (max_render::layout::MAIN_MAP, app.map_viewport())
    } else {
        let (width, height) = app.viewport().screen();

        (
            PixelRect::new(0, 0, width as i32, height as i32),
            *app.viewport(),
        )
    }
}

/// `true` when `frame` shows the terrain texel itself (optionally darkened by the
/// unit shadow that `SpriteRenderer::draw_shadow` paints over it).
fn shows_terrain(frame: Rgba, terrain: Rgba) -> bool {
    frame == terrain || frame == terrain.darken(SHADOW_BRIGHTNESS_LEVEL)
}

/// Mask of the pixels that are visible animated terrain between the two frames.
fn animated_terrain(app: &App, before: &Frame, after: &Frame) -> Vec<bool> {
    let (width, height) = (before.picture.width(), before.picture.height());
    let mut mask = vec![false; width as usize * height as usize];

    let Some(assets) = app.assets() else {
        return mask;
    };

    if assets.terrain.is_empty() {
        return mask;
    }

    let (area, viewport) = map_area(app);
    let mut left = RgbaBuffer::filled(area.width as u32, area.height as u32, Rgba::TRANSPARENT);
    let mut right = RgbaBuffer::filled(area.width as u32, area.height as u32, Rgba::TRANSPARENT);

    assets
        .terrain
        .render_into_with_palette(&mut left, &viewport, &before.palette);
    assets
        .terrain
        .render_into_with_palette(&mut right, &viewport, &after.palette);

    for local_y in 0..area.height {
        for local_x in 0..area.width {
            let (Some(left_terrain), Some(right_terrain)) =
                (left.get(local_x, local_y), right.get(local_x, local_y))
            else {
                continue;
            };

            if left_terrain == right_terrain {
                continue;
            }

            let x = area.ulx + local_x;
            let y = area.uly + local_y;
            let (Some(left_frame), Some(right_frame)) =
                (before.picture.get(x, y), after.picture.get(x, y))
            else {
                continue;
            };

            if shows_terrain(left_frame, left_terrain)
                && shows_terrain(right_frame, right_terrain)
            {
                mask[y as usize * width as usize + x as usize] = true;
            }
        }
    }

    mask
}
