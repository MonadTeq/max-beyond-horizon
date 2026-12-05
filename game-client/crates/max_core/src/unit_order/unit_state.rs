//! Unit state transitions: grid update, death, landing and air shadow.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

/// `UnitInfo::SetPosition` (`unitinfo.cpp:1301-1311`) for a grid change: the
/// pixel position is the **center of the cell** (`+31` for a `BUILDING`, the
/// 2×2 layout goes to the center of the footprint).
///
/// The pixel position is not presentation: the oracle spawns the explosion effect
/// at the dying unit's `grid` and then aligns it with the unit's `x/y`
/// (`UnitsManager_StartExplosion`, `units_manager.cpp:3991-3994`), and an air
/// unit's `x/y` is its route position in the air path (`AirPath::Execute`,
/// `airpath.cpp:219-242`). A grid change that leaves `x/y` at the previous cell
/// would put a later explosion on the wrong cell — the defect "the explosion is
/// shown at the destination, not where the unit stopped".
pub fn update_grid_position(unit: &mut UnitInfo) {
    let mut x = i32::from(unit.grid.x) * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2;
    let mut y = i32::from(unit.grid.y) * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2;

    if unit.is_quad() {
        x += GFX_MAP_TILE_SIZE / 2 - 1;
        y += GFX_MAP_TILE_SIZE / 2 - 1;
    }

    // The C++ fields are `int16_t`; the port stores `u16` with the same bits.
    unit.x = x.clamp(0, i32::from(u16::MAX)) as u16;
    unit.y = y.clamp(0, i32::from(u16::MAX)) as u16;
}

/// `UnitInfo::CheckIfDestroyed` (`unitinfo.cpp:4988`).
pub fn check_if_destroyed(unit: &mut UnitInfo) {
    if unit.hits == 0 {
        unit.engine = 0;
        unit.weapon = 0;
    }
}

/// `UnitInfo::Land` (`unitinfo.cpp:3829`) — landing animation, `moved` grows
/// by 1 per call; `true` on the 9th call.
pub fn land(unit: &mut UnitInfo) -> bool {
    refresh_screen(unit);
    unit.moved = unit.moved.wrapping_add(1) & 0x3F;

    if unit.moved > 8 {
        unit.flags &= !HOVERING;
        true
    } else {
        false
    }
}

/// `UnitInfo::Take` (`unitinfo.cpp:3862`) — takeoff animation, `true` on the 5th
/// call.
pub fn take(unit: &mut UnitInfo) -> bool {
    refresh_screen(unit);
    unit.moved = unit.moved.wrapping_add(1) & 0x3F;

    if unit.moved > 4 {
        unit.flags |= HOVERING;
        true
    } else {
        false
    }
}

/// `UnitInfo::Redraw` (`unitinfo.cpp:1452-1459`) — the shadow shift of the unit.
///
/// In C++ the shadow is drawn at `point - shadow_offset` (`RenderShadow`,
/// `unitinfo.cpp:3067`), so a **hovering aircraft** (`MOBILE_AIR_UNIT` +
/// `HOVERING`) gets `shadow_offset = (-64, -64)` — the shadow one cell
/// down-right of the hull, which is what makes a flying aircraft look airborne;
/// every other unit has `(0, 0)` (the shadow under the hull). The value is stored
/// in [`max_types::unit::UnitPresentation::shadow_offset`] (the C++ `UnitInfo`
/// field, also in the V70 save) and is **not** part of the snapshot/CRC.
pub fn air_shadow_offset(flags: u32) -> Point {
    if flags & MOBILE_AIR_UNIT != 0 && flags & HOVERING != 0 {
        Point::new(-(GFX_MAP_TILE_SIZE as i16), -(GFX_MAP_TILE_SIZE as i16))
    } else {
        Point::ZERO
    }
}
