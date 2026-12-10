//! The visual route of a unit between simulation ticks.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

/// Frame target of a unit in fractional cells — where the sprite has to be drawn.
///
/// * Ground/sea and air units: the **simulation pixel** `UnitInfo::x/y` divided by
///   `GFX_MAP_TILE_SIZE` — the simulation walks routed units pixel by pixel
///   (`unit_order::unit_move`, `unit_order::air_path_execute`) at the movement-budget
///   pace (`max_core::MOVEMENT_CELLS_PER_SECOND`), so `x/y` is smooth in every
///   frame and the sprite simply follows it.
/// * Missiles: their `x/y` is the projectile pixel, but the oracle draws them
///   through the frame route (they are not paced — `Paths_DrawMissile` batches four
///   air steps per tick); the frame interpolates the projectile cell
///   (`unit.grid`) through the presentation route queue (`PresentationState`).
pub(crate) fn visual_target(unit: &UnitInfo) -> (f32, f32) {
    if unit.flags & unit_flags::MISSILE_UNIT != 0 {
        return (f32::from(unit.grid.x), f32::from(unit.grid.y));
    }

    let tile = max_core::unit_order::GFX_MAP_TILE_SIZE as f32;

    (f32::from(unit.x) / tile, f32::from(unit.y) / tile)
}

/// Whether the frame draws this unit on the simulation position — the port of the
/// oracle's single sprite state.
///
/// The simulation itself walks every routed unit **pixel by pixel** at the
/// movement-budget pace (`max_core::MOVEMENT_CELLS_PER_SECOND`), so the sprite
/// **is** the simulation: [`UnitInfo::route_pending`] selects those units, of every
/// team and in every phase. Projectiles are excluded: the oracle flies them by
/// `max_velocity` pixel steps — far faster than the budget — and they carry no
/// route sprite, so the frame keeps their pixel route in the presentation state.
pub(crate) fn draws_on_simulation_position(unit: &UnitInfo) -> bool {
    unit.route_pending() && unit.flags & unit_flags::MISSILE_UNIT == 0
}

/// Walks a unit's visual route by no more than `budget` cells — the per-frame
/// budget of the **fallback** frame route in [`App::update_visual_units`]
/// ([`VISUAL_CELLS_PER_SECOND`] × the frame time). A routed unit is drawn on the
/// simulation position and never reaches this walk.
///
/// The remaining budget is carried over to the next waypoint, so the speed is
/// constant; a waypoint closer than the budget is reached exactly, so the sprite
/// never overshoots the halt pixel. Used for the units of the simulation and for
/// the presentation corpses ([`CorpseVisual`]) that finish their walk after the
/// simulation removed them.
pub(crate) fn advance_visual_route(
    current: &mut (f32, f32),
    queue: &mut std::collections::VecDeque<VisualStep>,
    budget: f32,
) {
    let mut left = budget;

    while left > 0.0 {
        let Some(&waypoint) = queue.front() else {
            break;
        };
        let dx = waypoint.x - current.0;
        let dy = waypoint.y - current.1;
        let distance = dx.abs().max(dy.abs());

        if distance <= left {
            *current = (waypoint.x, waypoint.y);
            queue.pop_front();
            left -= distance;
        } else {
            let factor = left / distance;
            current.0 += dx * factor;
            current.1 += dy * factor;
            left = 0.0;
        }
    }
}

/// Pixel point the frame draws a unit's sprite at — the C++ `UnitInfo::x/y` of the
/// sprite ([`render::unit_anchor_world`]/[`render::air_pixel_anchor`] without the
/// hover bob and the construction-tape shift).
///
/// Ground/sea and air: the simulation pixel `x/y` (the movement budget walks it,
/// and `UnitInfo::SetPosition` keeps a standing unit on the cell center; a 2×2
/// building on `+31`). Missiles: their frame route is cell-based, so the anchor is
/// the center of the interpolated cell.
///
/// Used by the frame to align effects with the sprite without touching the
/// simulation: `UnitsManager_StartExplosion` aligns the blast with `unit->x/y`
/// (`units_manager.cpp:3991-3994`), which in the port is this frame point.
pub(crate) fn frame_pixel_anchor(unit: &UnitInfo, visual: (f32, f32)) -> (f32, f32) {
    let tile = max_core::unit_order::GFX_MAP_TILE_SIZE as f32;

    if unit.flags & unit_flags::MISSILE_UNIT != 0 {
        // A missile's visual position is its interpolated cell (`visual_target`).
        return (
            (visual.0 * tile + tile / 2.0).round(),
            (visual.1 * tile + tile / 2.0).round(),
        );
    }

    ((visual.0 * tile).round(), (visual.1 * tile).round())
}
