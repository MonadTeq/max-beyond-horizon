//! Heat-map accessors and the scan geometry of `GameState`.
//! Split from `threat` under HR-2.2; behaviour-neutral.

use super::*;

impl GameState {
    /// The temporary heat-map removal idiom: `&mut self.ai.heat_maps` and
    /// unit access via `&mut GameState` are borrow-incompatible.
    ///
    /// `None` — the team has no map (C++ `heat_map == nullptr`), the operation
    /// is skipped.
    pub(crate) fn with_heat_map<R>(
        &mut self,
        team: TeamId,
        f: impl FnOnce(&mut HeatMap, &mut GameState) -> R,
    ) -> Option<R> {
        let index = heat_map_index(team)?;
        let mut map = std::mem::replace(&mut self.ai.heat_maps[index], HeatMap::new(team));
        let result = f(&mut map, self);
        self.ai.heat_maps[index] = map;
        Some(result)
    }
    /// `Access_IsWithinScanRange` (`access.cpp:353`).
    pub fn is_within_scan_range(
        unit: &UnitInfo,
        grid_x: i32,
        grid_y: i32,
        scan_range: i32,
    ) -> bool {
        Self::is_within_scan_range_at(unit.grid, grid_x, grid_y, scan_range)
    }
    /// `Access_IsWithinScanRange` for a **detached** anchor cell.
    ///
    /// The presentation needs the coverage of a unit whose scan anchor is the
    /// cell its *sprite* stands in, not the simulation cell (`App::vision`):
    /// `UnitInfo::Move` (`unitinfo.cpp:1790-1816`) advances `grid_x/grid_y` only
    /// when the sprite crosses into the next cell, so the pure geometry is
    /// shared here instead of being duplicated in the client.
    pub fn is_within_scan_range_at(
        anchor: Point,
        grid_x: i32,
        grid_y: i32,
        scan_range: i32,
    ) -> bool {
        access::is_within_scan_range_at(anchor, grid_x, grid_y, scan_range)
    }
    /// The `ATTRIB_SCAN` radius the unit contributes to `Access_UpdateMapStatus`
    /// (`access.cpp:762-796`), or `None` when the unit does not scan at all.
    ///
    /// This is the single "does this unit scan" rule: [`Self::update_map_status_unit`]
    /// uses it for the simulation, and the client uses it to recompute the same
    /// coverage from the frame's visual anchors (`App::vision`). Keeping one
    /// implementation is what prevents the presentation from drifting from the
    /// simulation.
    pub fn scan_radius(&self, unit: &UnitInfo) -> Option<i32> {
        if unit.orders == UnitOrder::Disable {
            return None;
        }

        if self.teams[unit.team.0 as usize].team_type == TeamKind::None {
            return None;
        }

        // C++ `Access_UpdateMapStatus` updates layers only for teams
        // `PLAYER_TEAM_RED..GRAY`; `PLAYER_TEAM_ALIEN` has no heat map.
        heat_map_index(unit.team)?;

        // `GameManager_AllVisible` reveals every unit through `SpotByTeam`
        // instead of the scan coverage.
        if self.ai.all_visible {
            return None;
        }

        // `unit->GetOrder() != ORDER_IDLE`.
        if unit.orders == UnitOrder::Idle {
            return None;
        }

        if unit.flags & unit_flags::SELECTABLE == 0 {
            return None;
        }

        Some(
            unit.base_values
                .get_attribute(crate::unit_values::ATTRIB_SCAN),
        )
    }
    /// `UnitsManager_IsUnitUnderWater` (`units_manager.cpp`).
    pub fn is_unit_under_water(&self, unit: &UnitInfo) -> bool {
        if unit.unit_type == UnitType::Submarine {
            return true;
        }

        if unit.unit_type == UnitType::ArmouredPersonnelCarrier {
            return access::modified_surface_type(self, unit.grid, false)
                == access::SURFACE_TYPE_WATER;
        }

        false
    }
    /// `Access_IsVisibleOnHeatMap` (`access.cpp:538`).
    ///
    /// C++: `heat_map && heat_map->IsVisible(unit)`; `ALIEN` has no map —
    /// `false`.
    pub fn is_visible_on_heat_map(&self, unit: &UnitInfo, team: TeamId) -> bool {
        heat_map_index(team)
            .and_then(|index| self.ai.heat_maps.get(index))
            .is_some_and(|map| map.is_unit_visible(unit))
    }
    /// Cell scanning by a team (`HeatMap::GetComplete`).
    pub fn ai_heat_map_complete(&self, team: TeamId, grid_x: i32, grid_y: i32) -> u32 {
        heat_map_index(team)
            .and_then(|index| self.ai.heat_maps.get(index))
            .map_or(0, |map| map.get_complete(grid_x, grid_y))
    }
    /// Cell sea stealth (`HeatMap::GetStealthSea`).
    pub fn ai_heat_map_stealth_sea(&self, team: TeamId, grid_x: i32, grid_y: i32) -> u32 {
        heat_map_index(team)
            .and_then(|index| self.ai.heat_maps.get(index))
            .map_or(0, |map| map.get_stealth_sea(grid_x, grid_y))
    }
    /// Cell land stealth (`HeatMap::GetStealthLand`).
    pub fn ai_heat_map_stealth_land(&self, team: TeamId, grid_x: i32, grid_y: i32) -> u32 {
        heat_map_index(team)
            .and_then(|index| self.ai.heat_maps.get(index))
            .map_or(0, |map| map.get_stealth_land(grid_x, grid_y))
    }
}
