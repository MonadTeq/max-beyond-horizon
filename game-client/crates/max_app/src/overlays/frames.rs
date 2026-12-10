//! Selection and team frames, the circle primitive and the color indices.
//!
//! Split from `overlays` under HR-2.2; behaviour-neutral.

use super::*;

/// Screen rectangle of a unit — as in `DrawMap_RenderUnitDisplays`
/// (`drawmap.cpp:543-577`).
///
/// C++ computes from `unit->x/y` (sprite center in world pixels) and
/// `unit_size` 64/32 world px, then converts to screen:
/// `screen = (world * 65536) / scaling = world * zoom / 64`.
pub(crate) fn unit_screen_rect(
    unit: &UnitInfo,
    visual: (f32, f32),
    viewport: &Viewport,
) -> (PixelRect, i32) {
    let building = unit.is_quad();
    let world_size = if building { 64i32 } else { 32i32 };
    let (world_x, world_y) = crate::render::unit_anchor_world(unit, visual);
    let zoom = viewport.zoom() as i32;
    let (ulx, uly) = viewport.world_to_screen(world_x - world_size, world_y - world_size);
    // `unit_size = (unit_size * 2 * DEN) / scaling - 2`.
    let size = (2 * world_size) * zoom / MAP_TILE_PIXELS - 2;

    (PixelRect::new(ulx, uly, size, size), size)
}

/// `DrawMap_RenderColorsDisplay` (`drawmap.cpp:511`): a 1 px frame of four
/// lines along the unit bounds.
pub(crate) fn draw_color_frame(frame: &mut RgbaBuffer, rect: PixelRect, color: Rgba) -> u32 {
    let mut painted = 0u32;

    for x in rect.ulx..=rect.lrx() {
        painted += u32::from(frame.set(x, rect.uly, color));
        painted += u32::from(frame.set(x, rect.lry(), color));
    }

    for y in rect.uly..=rect.lry() {
        painted += u32::from(frame.set(rect.ulx, y, color));
        painted += u32::from(frame.set(rect.lrx(), y, color));
    }

    painted
}

/// The `COLOR_YELLOW` multi-selection frame around one group member —
/// `DrawMap_RenderUnit` (`drawmap.cpp:802-806`) →
/// `DrawMap_RenderColorsDisplay(unit)` (`drawmap.cpp:674-690`).
///
/// The oracle frame is anchored on `unit->x - 32` (the sprite center minus half a
/// cell) with `size = Gfx_ZoomLevel - 2`, i.e. a full 1-px rectangle around the
/// unit — **not** four corner brackets. A member of the selected unit's group gets
/// it while the group list is shared with `GameManager_SelectedUnit`.
pub fn draw_group_member_frame(
    frame: &mut RgbaBuffer,
    viewport: &Viewport,
    unit: &UnitInfo,
    visual: (f32, f32),
    color: Rgba,
) -> u32 {
    let (world_x, world_y) = crate::render::unit_anchor_world(unit, visual);
    let (screen_x, screen_y) = viewport.world_to_screen(world_x - 32, world_y - 32);
    let ulx = screen_x + 1;
    let uly = screen_y + 1;
    let size = viewport.zoom() as i32 - 2;

    if ulx + size < 0 || uly + size < 0 {
        return 0;
    }
    if ulx >= frame.width() as i32 || uly >= frame.height() as i32 {
        return 0;
    }

    draw_color_frame(
        frame,
        PixelRect::new(ulx, uly, size.max(0), size.max(0)),
        color,
    )
}

/// `GameManager_RenderMultiSelectIndicator` (`game_manager.cpp:997-1035`): the
/// yellow frame of the rectangle selection.
///
/// The bounds are in map pixels (`GameManager_MultiSelectBounds`); the oracle draws
/// each of the four lines only when that edge falls inside the map window and clips
/// the line itself to the window (`map_ulx2..map_lrx2`, `:1013-1016`), which the
/// buffer write does here.
pub fn draw_multi_select_frame(
    frame: &mut RgbaBuffer,
    viewport: &Viewport,
    upper: (i32, i32),
    lower: (i32, i32),
    color: Rgba,
) -> u32 {
    let (ulx, uly) = viewport.world_to_screen(upper.0, upper.1);
    let (lrx, lry) = viewport.world_to_screen(lower.0, lower.1);
    let width = frame.width() as i32;
    let height = frame.height() as i32;
    let mut painted = 0u32;

    let clamp_x = |x: i32| x.clamp(0, width - 1);
    let clamp_y = |y: i32| y.clamp(0, height - 1);

    // The oracle enters the drawing only when the selection rectangle intersects
    // the map window at all (`:1009-1012`).
    if ulx > width - 1 || lrx < 0 || uly > height - 1 || lry < 0 {
        return 0;
    }

    // Top edge (`:1018-1021`) — only when its own row is inside the window.
    if uly >= 0 && uly < height {
        for x in clamp_x(ulx)..=clamp_x(lrx) {
            painted += u32::from(frame.set(x, uly, color));
        }
    }

    // Right edge (`:1022-1025`).
    if lrx >= 0 && lrx < width {
        for y in clamp_y(uly)..=clamp_y(lry) {
            painted += u32::from(frame.set(lrx, y, color));
        }
    }

    // Bottom edge (`:1026-1029`).
    if lry >= 0 && lry < height {
        for x in clamp_x(ulx)..=clamp_x(lrx) {
            painted += u32::from(frame.set(x, lry, color));
        }
    }

    // Left edge (`:1030-1033`).
    if ulx >= 0 && ulx < width {
        for y in clamp_y(uly)..=clamp_y(lry) {
            painted += u32::from(frame.set(ulx, y, color));
        }
    }

    painted
}

/// Palette index of the team color by its slot — `TeamUnits::hash_team_id`
/// (`resource_manager.cpp:969-981`).
///
/// C++ stores the team color as a bit in `unit->flags` (`UnitInfo::UnitInfo`,
/// `unitinfo.cpp:179`), and `DrawMap_RenderUnitDisplays` (`drawmap.cpp:581-598`)
/// picks `COLOR_RED/GREEN/BLUE/0xFF` from it. The port does not write the same bits at
/// spawn (the flag set is part of the reference digest) and restores the color with the
/// same slot→color mapping from `unit.team`
/// ([`max_core::team::hash_team_id`]); bits from saves are honoured directly.
pub const fn team_color_index(team: max_core::team::TeamId) -> u8 {
    let hash = max_core::team::hash_team_id(team);

    if hash == unit_flags::HASH_TEAM_RED as u16 {
        COLOR_RED
    } else if hash == unit_flags::HASH_TEAM_GREEN as u16 {
        COLOR_GREEN
    } else if hash == unit_flags::HASH_TEAM_BLUE as u16 {
        COLOR_BLUE
    } else if hash == unit_flags::HASH_TEAM_GRAY as u16 {
        COLOR_GRAY
    } else {
        COLOR_DERELICT
    }
}

/// `COLORS` frame color by the team flags (`drawmap.cpp:581-598`), as in C++.
///
/// `HASH_TEAM_*` bits are the **team** color (RED/GREEN/BLUE/GRAY slot), not
/// `team_clan`: in C++ `team_clan` defines only the mine clan frames
/// (`unitinfo.cpp:282`) and trade modifiers, it has nothing to do with the frame
/// color. If there are no bits in `flags` (new port units, synthetic tests) —
/// the same `unit.team → color` mapping is taken ([`team_color_index`]); a unit
/// without a team (ALIEN/derelict) is drawn with `COLOR_DERELICT`.
pub fn team_frame_color(palette: &UiPalette, unit: &UnitInfo) -> Rgba {
    let index = if unit.flags & unit_flags::HASH_TEAM_RED != 0 {
        COLOR_RED
    } else if unit.flags & unit_flags::HASH_TEAM_GREEN != 0 {
        COLOR_GREEN
    } else if unit.flags & unit_flags::HASH_TEAM_BLUE != 0 {
        COLOR_BLUE
    } else if unit.flags & unit_flags::HASH_TEAM_GRAY != 0 {
        COLOR_GRAY
    } else if unit.flags & unit_flags::HASH_TEAM_DERELICT != 0 {
        COLOR_DERELICT
    } else {
        team_color_index(unit.team)
    };

    palette.rgba(index)
}

/// `Gfx_RenderCircle` (`gfx.cpp:536`): a circle outline over eight octants.
pub(crate) fn draw_circle(
    frame: &mut RgbaBuffer,
    xc: i32,
    yc: i32,
    radius: i32,
    color: Rgba,
) -> u32 {
    let full = PixelRect::new(0, 0, frame.width() as i32, frame.height() as i32);

    draw_circle_in(frame, xc, yc, radius, color, full)
}

/// [`draw_circle`] clipped to `clip` — the oracle's `Gfx_RenderCircle` plots only
/// inside the main-map window (`width`/`height` of `Gfx_RenderCircle`), while the
/// port draws the same circle over the full frame buffer.
pub(crate) fn draw_circle_in(
    frame: &mut RgbaBuffer,
    xc: i32,
    yc: i32,
    radius: i32,
    color: Rgba,
    clip: PixelRect,
) -> u32 {
    if radius <= 0 {
        return 0;
    }

    let mut painted = 0u32;

    let plot = |frame: &mut RgbaBuffer, x: i32, y: i32, color: Rgba, painted: &mut u32| {
        if clip.contains(x, y) && frame.set(x, y, color) {
            *painted += 1;
        }
    };

    let mut x = 0;
    let mut y = radius;
    let mut d = 3 + radius * -2;

    plot(frame, x + xc, y + yc, color, &mut painted);
    plot(frame, x + xc, -y + yc, color, &mut painted);
    plot(frame, -x + xc, -y + yc, color, &mut painted);
    plot(frame, -x + xc, y + yc, color, &mut painted);
    plot(frame, y + xc, x + yc, color, &mut painted);
    plot(frame, y + xc, -x + yc, color, &mut painted);
    plot(frame, -y + xc, -x + yc, color, &mut painted);
    plot(frame, -y + xc, x + yc, color, &mut painted);

    while x <= y {
        if d <= 0 {
            d += 4 * x + 6;
        } else {
            d += 4 * (x - y) + 10;
            y -= 1;
        }

        x += 1;

        plot(frame, x + xc, y + yc, color, &mut painted);
        plot(frame, x + xc, -y + yc, color, &mut painted);
        plot(frame, -x + xc, -y + yc, color, &mut painted);
        plot(frame, -x + xc, y + yc, color, &mut painted);
        plot(frame, y + xc, x + yc, color, &mut painted);
        plot(frame, y + xc, -x + yc, color, &mut painted);
        plot(frame, -y + xc, -x + yc, color, &mut painted);
        plot(frame, -y + xc, x + yc, color, &mut painted);
    }

    painted
}
