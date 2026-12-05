//! Terrain-aware sprite frames and bridge elevation.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Pure operations on UnitInfo (port of UnitInfo methods)
// ---------------------------------------------------------------------------

/// `UnitInfo::IsBridgeElevated` (`unitinfo.cpp:3030`).
pub fn is_bridge_elevated(unit: &UnitInfo) -> bool {
    unit.unit_type == UnitType::Bridge && unit.image_index != unit.image_base
}

/// `UnitInfo::SetSpriteFrameForTerrain` (`unitinfo.cpp:5025`).
///
/// Amphibious units have two sprite blocks: the submerged/water pose and the
/// surface pose. For `CLNTRANS` (the personnel carrier) water is the hidden pose
/// (`image_base = 0`) and land the surfaced one (`8`); for every other amphibious
/// type water is `8` and land `0`. `COMMANDO` always returns to `0` — it is the
/// sprites' ambush pose, not terrain.
pub(crate) fn set_sprite_frame_for_terrain(state: &GameState, unit: &mut UnitInfo, grid: Point) {
    let amphibious =
        unit.flags & (MOBILE_SEA_UNIT | MOBILE_LAND_UNIT) == (MOBILE_SEA_UNIT | MOBILE_LAND_UNIT);

    if amphibious {
        let surface = access::modified_surface_type(state, grid, false);
        let water = surface == access::SURFACE_TYPE_WATER;

        unit.image_base = if unit.unit_type == UnitType::ArmouredPersonnelCarrier {
            if water {
                0
            } else {
                8
            }
        } else if water {
            8
        } else {
            0
        };

        unit.image_index = unit.image_base.wrapping_add(i16::from(unit.angle));
    } else if unit.unit_type == UnitType::Infiltrator {
        unit.image_base = 0;
        unit.image_index = i16::from(unit.angle);
    }
}

/// `CLNTRANS` sprite block on the terrain (`GroundPath::Execute`,
/// `groundpath.cpp:327-360`).
///
/// On water the carrier is drawn submerged (`0`) while no enemy's sea-stealth
/// coverage reveals it; once a sea heat map has stealth coverage on the cell, or
/// the unit is detected and the cell is covered (`GetComplete`), the surfaced
/// block `8` is used. On land the surface block is `8` as well.
pub(crate) fn terrain_image_base(state: &GameState, unit: &UnitInfo, grid: Point) -> i16 {
    let surface = access::modified_surface_type(state, grid, false);
    let water = surface == access::SURFACE_TYPE_WATER;

    if unit.unit_type != UnitType::ArmouredPersonnelCarrier {
        return if water { 8 } else { 0 };
    }

    if !water {
        return 8;
    }

    let grid_x = i32::from(grid.x);
    let grid_y = i32::from(grid.y);

    for (index, team_info) in state.teams.iter().enumerate() {
        if team_info.team_type == crate::team::TeamKind::None {
            continue;
        }

        let team = crate::team::TeamId(index as u8);

        if team == unit.team {
            continue;
        }

        if state.ai_heat_map_stealth_sea(team, grid_x, grid_y) != 0
            || (unit.is_detected_by_team(team)
                && state.ai_heat_map_complete(team, grid_x, grid_y) != 0)
        {
            return 8;
        }
    }

    0
}
