//! Unit path markers in the world and on the HUD.
//!
//! Split from `render` under HR-2.2; behaviour-neutral.

use super::*;

/// Draws the route preview arrows of the selected unit — `Paths_DrawMarker`
/// (`paths.cpp:376-395`) for every marker of `GroundPath::Draw`/`AirPath::Draw`.
///
/// Each marker is a triangle of three Bresenham lines through the direction table
/// [`max_core::unit_order::PATH_MARKER_POINTS`]; the vertices are scaled with the zoom
/// exactly like C++ (`(offset << 16) / Gfx_MapScalingFactor`, i.e. `offset * zoom / 64`).
/// Green — the unit reaches the cell this turn, blue — in a later turn.
///
/// Returns the number of drawn markers (diagnostics).
pub fn draw_path_markers(
    buffer: &mut RgbaBuffer,
    viewport: &Viewport,
    markers: &[max_core::unit_order::PathMarker],
    palette: &PaletteRgba,
) -> usize {
    let green = Rgba::from_rgb([
        palette[usize::from(PATH_MARKER_GREEN_INDEX)][0],
        palette[usize::from(PATH_MARKER_GREEN_INDEX)][1],
        palette[usize::from(PATH_MARKER_GREEN_INDEX)][2],
    ]);
    let blue = Rgba::from_rgb([
        palette[usize::from(PATH_MARKER_BLUE_INDEX)][0],
        palette[usize::from(PATH_MARKER_BLUE_INDEX)][1],
        palette[usize::from(PATH_MARKER_BLUE_INDEX)][2],
    ]);

    let mut drawn = 0;

    for marker in markers {
        let Some(points) = max_core::unit_order::PATH_MARKER_POINTS.get(usize::from(marker.angle))
        else {
            continue;
        };

        let color = if marker.this_turn { green } else { blue };
        let mut screen = [(0i32, 0i32); 3];

        for (slot, offset) in screen.iter_mut().zip(points) {
            *slot = viewport.world_to_screen(marker.x + offset.0, marker.y + offset.1);
        }

        // `draw_line(a, b)`, `draw_line(b, c)`, `draw_line(c, a)`.
        crate::hud::draw_line(buffer, screen[0], screen[1], color);
        crate::hud::draw_line(buffer, screen[1], screen[2], color);
        crate::hud::draw_line(buffer, screen[2], screen[0], color);
        drawn += 1;
    }

    drawn
}

/// [`draw_path_markers`] for the procedural HUD frame, which has no game palette in
/// scope: the same triangles, colored with the fixed HUD preview colors.
pub fn draw_path_markers_hud(
    buffer: &mut RgbaBuffer,
    viewport: &Viewport,
    markers: &[max_core::unit_order::PathMarker],
) -> usize {
    let mut drawn = 0;

    for marker in markers {
        let Some(points) = max_core::unit_order::PATH_MARKER_POINTS.get(usize::from(marker.angle))
        else {
            continue;
        };

        let color = if marker.this_turn {
            crate::hud::PREVIEW_COLOR
        } else {
            crate::hud::PREVIEW_COLOR_BLUE
        };
        let mut screen = [(0i32, 0i32); 3];

        for (slot, offset) in screen.iter_mut().zip(points) {
            *slot = viewport.world_to_screen(marker.x + offset.0, marker.y + offset.1);
        }

        crate::hud::draw_line(buffer, screen[0], screen[1], color);
        crate::hud::draw_line(buffer, screen[1], screen[2], color);
        crate::hud::draw_line(buffer, screen[2], screen[0], color);
        drawn += 1;
    }

    drawn
}

/// Whether `GameManager_RenderScanRangeIndicators` (`game_manager.cpp:936-951`)
/// draws the route of this unit: the selected unit is visible to the local team,
/// belongs to it, and is executing a move (or a build) with a path.
pub fn draws_unit_path(unit: &max_core::unit::UnitInfo, team: max_core::team::TeamId) -> bool {
    if unit.path.is_none() || unit.team != team || !unit.is_visible_to_team(team) {
        return false;
    }

    matches!(
        unit.state,
        UnitOrderState::ExecutingOrder
            | UnitOrderState::MoveGettingPath
            | UnitOrderState::ReadyToExecuteOrder
    ) || unit.orders == UnitOrder::Build
}
