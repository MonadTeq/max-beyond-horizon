//! Scanning coverage updates (`Access_UpdateMapStatus` family and `Survey_SurveyArea`).
//! Split from `threat` under HR-2.2; behaviour-neutral.

use super::*;

impl GameState {
    /// `Survey_SurveyArea` (`survey.cpp:84-121`) — the team's resource knowledge.
    ///
    /// Called from [`GameState::update_map_status_unit`] exactly as C++
    /// (`access.cpp:762-768`: `Access_UpdateMapStatus` → `Survey_SurveyArea`).
    ///
    /// * only for `SURVEYOR`/`MINELAYR`/`SEAMNLYR`/`COMMANDO` and only when
    ///   coverage is added (`mode = true`);
    /// * walking the square `grid ± 1` (radius **1**, i.e. 3×3);
    /// * cells with modified surface `AIR` are skipped;
    /// * **marks** cells only `SURVEYOR` (`survey.cpp:108-117`):
    ///   `ResourceManager_CargoMap` stores the team's `hash_team_id` — in the port
    ///   the [`crate::map::team_visibility_bit`] bit in
    ///   [`crate::map::ResourceMapEntry::visibility`]. Knowledge is **cumulative**
    ///   (`|=`): a scout leaving does not remove it, so `mode = false` rolls back
    ///   nothing — as in C++.
    ///
    /// Mine cells (`Access_GetEnemyMineOnSentry`/`Ai_MarkMineMapPoint`) are
    /// handled separately in the port (`SpotByTeam` on mine detection).
    pub fn survey_area(&mut self, unit: &UnitInfo) {
        if !matches!(
            unit.unit_type,
            UnitType::Surveyor
                | UnitType::MineLayer
                | UnitType::SeaMineLayer
                | UnitType::Infiltrator
        ) {
            return;
        }

        let radius = 1;
        let grid_x = i32::from(unit.grid.x);
        let grid_y = i32::from(unit.grid.y);
        let ulx = (grid_x - radius).max(0);
        let uly = (grid_y - radius).max(0);
        let lrx = (grid_x + radius).min(i32::from(MAP_WIDTH) - 1);
        let lry = (grid_y + radius).min(i32::from(MAP_HEIGHT) - 1);

        for y in uly..=lry {
            for x in ulx..=lrx {
                let point = Point::new(x as i16, y as i16);

                if access::modified_surface_type(self, point, false) == access::SURFACE_TYPE_AIR {
                    continue;
                }

                if unit.unit_type == UnitType::Surveyor {
                    let entry = self.map.resources.get(point.x, point.y);
                    let known = entry.with_team_visible(unit.team.0);

                    if known != entry {
                        self.map.resources.set(point.x, point.y, known);
                    }
                }
            }
        }
    }
    /// `Access_UpdateMapStatusAddUnit` (`access.cpp:637`).
    ///
    /// Adds the scanning unit's contribution to all three map layers and calls
    /// transition callouts. Returns the bitmask of newly revealed target classes
    /// (`TARGET_CLASS_*`).
    pub(crate) fn update_map_status_add_unit(
        &mut self,
        id: UnitId,
        grid_x: i32,
        grid_y: i32,
    ) -> u32 {
        let Some(unit) = self.unit(id).cloned() else {
            return access::TARGET_CLASS_NONE;
        };

        let team = unit.team;
        if heat_map_index(team).is_none() {
            // C++ `Access_UpdateMapStatusAddUnit`: `heat_map` for `ALIEN` is null.
            return access::TARGET_CLASS_NONE;
        }

        let Some((complete_was_hidden, sea_transition, land_transition)) =
            self.with_heat_map(team, |map, _world| map.add_raw(&unit, grid_x, grid_y))
        else {
            return access::TARGET_CLASS_NONE;
        };

        let mut result = access::TARGET_CLASS_NONE;

        // `Access_UpdateMapStatusAddUnit` (`access.cpp:652-663`): the sea-stealth
        // callout fires only when a **corvette** starts covering the cell
        // (`HeatMap::Add`'s `m_sea_qualifier` + `stealth_sea == 0`). Gating on the
        // raw layer value instead let *any* scanning unit announce the cell and
        // spot every submerged unit in it, so submarines were visible to every
        // team whose ordinary scan touched their cell.
        if sea_transition {
            self.reveal_sea_stealth(team, grid_x, grid_y);

            let ids: Vec<UnitId> = self
                .units_at(Point::new(grid_x as i16, grid_y as i16))
                .to_vec();
            for other in ids {
                if let Some(other_unit) = self.unit(other) {
                    if self.is_unit_under_water(other_unit) && unit.team != other_unit.team {
                        result |= Self::attack_target_group(other_unit);
                    }
                }
            }
        }

        // The same for the land-stealth layer: `COMMANDO`/`INFANTRY` only.
        if land_transition {
            self.reveal_land_stealth(team, grid_x, grid_y);

            let ids: Vec<UnitId> = self
                .units_at(Point::new(grid_x as i16, grid_y as i16))
                .to_vec();
            for other in ids {
                if let Some(other_unit) = self.unit(other) {
                    if other_unit.unit_type == UnitType::Infiltrator && unit.team != other_unit.team
                    {
                        result |= Self::attack_target_group(other_unit);
                    }
                }
            }
        }

        if complete_was_hidden {
            result |= self.reveal_cell(team, grid_x, grid_y);
            let _ = complete_was_hidden;
        }

        result
    }
    /// `Access_UpdateMapStatusRemoveUnit` (`access.cpp:684`).
    pub(crate) fn update_map_status_remove_unit(&mut self, id: UnitId, grid_x: i32, grid_y: i32) {
        let Some(unit) = self.unit(id).cloned() else {
            return;
        };

        let team = unit.team;
        if heat_map_index(team).is_none() {
            // C++ `Access_UpdateMapStatusRemoveUnit`: `ALIEN` has no map.
            return;
        }

        let Some(became_hidden) =
            self.with_heat_map(team, |map, _world| map.remove_raw(&unit, grid_x, grid_y))
        else {
            return;
        };

        if became_hidden {
            self.hide_cell(team, grid_x, grid_y);
        }
    }
    /// `Access_UpdateMapStatus` (`access.cpp:762`) — recomputing the unit's
    /// scanning coverage (`mode = true` — add, `false` — remove).
    ///
    /// In C++ `zone` is the square `grid ± scan`, within which
    /// `Access_IsWithinScanRange` is checked; traversal order — `y`, then `x`.
    pub fn update_map_status(&mut self, id: UnitId, mode: bool) {
        let Some(unit) = self.unit(id).cloned() else {
            return;
        };

        self.update_map_status_unit(&unit, mode);
    }
    /// `Access_UpdateMapStatus` for a unit copy (needed on cell change:
    /// removing coverage at the old position before writing the new one).
    pub fn update_map_status_unit(&mut self, unit: &UnitInfo, mode: bool) {
        let id = unit.id;

        if unit.orders == UnitOrder::Disable {
            return;
        }

        // `Access_UpdateMapStatus` (`access.cpp:762-768`): resource knowledge
        // is updated **before** all coverage checks (`heat_map`, `ORDER_IDLE`,
        // `SELECTABLE`) and only on addition (`mode`). The surveyor marks
        // cells even when in `ORDER_IDLE`.
        if mode {
            self.survey_area(unit);
        }

        let visible_team = unit.team;
        if self.teams[visible_team.0 as usize].team_type == TeamKind::None {
            return;
        }

        // C++ `Access_UpdateMapStatus` updates layers only for teams
        // `PLAYER_TEAM_RED..GRAY`; `PLAYER_TEAM_ALIEN` has no heat map
        // (`ResourceManager_InitHeatMaps`), so alien units do not participate in team
        // heat-map/statistics. The explicit index check is needed
        // because in max_core the `ALIEN` slot is marked `Computer` (see
        // `GameState::with_setup`), unlike `TEAM_TYPE_NONE` in C++.
        if heat_map_index(visible_team).is_none() {
            return;
        }

        if self.ai.all_visible {
            if mode {
                for team in 0..crate::game::PLAYER_TEAM_COUNT {
                    self.spot_by_team(id, TeamId(team as u8));
                }
            }
            return;
        }

        // `Access_UpdateMapStatus` (`access.cpp:762-816`): for a unit that is not
        // `ORDER_IDLE` the update also refreshes the unit's **own** visibility
        // flags (`Access_DrawUnit`). The scan loop below only records coverage: a
        // unit that moves into a cell the team has already scanned produces no
        // heat-map callout, so without this pass the mover stays invisible to
        // that team — and its sentry units never receive a reaction
        // (`UnitsManager_ShouldAttack` requires `IsVisibleToTeam`).
        //
        // The removal pass (`mode = false`) is not repeated here: C++ calls it on
        // a `MakeCopy()` of the unit on a cell change (`unitinfo.cpp:1814-1815`),
        // so the `UnitInfo::Draw` there only repaints the temporary copy; the
        // visibility of a moving unit is decided by the following add pass.
        if mode && unit.orders != UnitOrder::Idle {
            self.access_draw_unit(unit);
        }

        // `ORDER_IDLE`, the `SELECTABLE` bit and the `ATTRIB_SCAN` radius: the one
        // rule shared with the presentation (`GameState::scan_radius`).
        let Some(scan) = self.scan_radius(unit) else {
            return;
        };

        let mut ulx = i32::from(unit.grid.x) - scan;
        let mut uly = i32::from(unit.grid.y) - scan;
        let mut lrx = i32::from(unit.grid.x) + scan;
        let mut lry = i32::from(unit.grid.y) + scan;

        if ulx < 0 {
            ulx = 0;
        }
        if uly < 0 {
            uly = 0;
        }
        if lrx > i32::from(MAP_WIDTH) - 1 {
            lrx = i32::from(MAP_WIDTH) - 1;
        }
        if lry > i32::from(MAP_HEIGHT) - 1 {
            lry = i32::from(MAP_HEIGHT) - 1;
        }

        let mut grid_y = uly;
        let mut enemy_target_class = access::TARGET_CLASS_NONE;

        while grid_y <= lry {
            let mut grid_x = ulx;
            while grid_x <= lrx {
                if Self::is_within_scan_range(unit, grid_x, grid_y, scan) {
                    if mode {
                        enemy_target_class |= self.update_map_status_add_unit(id, grid_x, grid_y);
                    } else {
                        self.update_map_status_remove_unit(id, grid_x, grid_y);
                    }
                }
                grid_x += 1;
            }
            grid_y += 1;
        }

        // `enemy_halt` (`access.cpp:827-868`): an enemy is detected that this
        // unit (or its group) can attack, and the unit has an active
        // order — queue `UnitEventEmergencyStop`, which will be processed in
        // `UnitsManager_ProcessOrders` (`GameState::process_orders`).
        if !mode || enemy_target_class == access::TARGET_CLASS_NONE || !self.enemy_halt {
            return;
        }

        let team_type = self.teams[visible_team.0 as usize].team_type;
        if !matches!(team_type, TeamKind::Player | TeamKind::Computer) {
            return;
        }

        // `unit->GetOrder() != ORDER_AWAIT`.
        if unit.orders == UnitOrder::Await {
            return;
        }

        let mut friendly_target_class = access::target_class(self, unit);

        if let Some(members) = self.group_members(id) {
            for member in members {
                if let Some(member_unit) = self.unit(member) {
                    friendly_target_class |= access::target_class(self, member_unit);
                }
            }
        }

        if friendly_target_class & enemy_target_class == 0 {
            return;
        }

        let stops: Vec<UnitId> = match self.group_members(id) {
            Some(members) => members,
            None => vec![id],
        };

        for stopped in stops {
            self.unit_events
                .push(crate::events::UnitEvent::EmergencyStop { unit: stopped });
        }
    }
    /// `Access_UpdateVisibilityStatus` (`access.cpp:880`) — a full visibility
    /// recomputation: (optionally) `InitStealthStatus` of all units, clearing
    /// heat maps and re-covering by scanning of each unit.
    ///
    /// Called after army landing — exactly as C++ after
    /// `GameManager_ProcessTeamMissionSupplyUnits` (`game_manager.cpp:1965`):
    /// otherwise units landed earlier "do not see" units landed later (their scan
    /// was computed before the neighbors appeared).
    pub fn update_visibility_status(&mut self, reset_visibility: bool) {
        let ids: Vec<UnitId> = self.unit_ids_in_order();
        let all_visible = self.ai.all_visible;

        if reset_visibility {
            for id in &ids {
                if let Some(mut unit) = self.unit(*id).cloned() {
                    crate::combat::init_stealth_status(&mut unit, all_visible);
                    self.write_unit(*id, unit);
                }
            }
        }

        // `Access_InitStealthMaps`: heat maps are always cleared.
        for map in &mut self.ai.heat_maps {
            map.clear();
        }

        if !all_visible {
            for id in ids {
                self.update_map_status(id, true);
            }
        }
    }
}
