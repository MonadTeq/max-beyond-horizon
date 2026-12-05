//! Unit visibility by scanning and stealth coverage (`Access_DrawUnit`, `UnitInfo::DrawStealth`).
//! Split from `threat` under HR-2.2; behaviour-neutral.

use super::*;

impl GameState {
    /// `Access_GetAttackTargetGroup` for one unit (`access.cpp:474`).
    pub fn attack_target_group(unit: &UnitInfo) -> u32 {
        if unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_ATTACK)
            == 0
            || unit.orders == UnitOrder::Disable
        {
            return access::TARGET_CLASS_NONE;
        }

        use crate::access::{TARGET_CLASS_NONE, TARGET_CLASS_SEA_STEALTH, TARGET_CLASS_WATER};

        match unit.unit_type {
            UnitType::Infiltrator | UnitType::Infantry => {
                TARGET_CLASS_LAND_STEALTH | TARGET_CLASS_LAND | TARGET_CLASS_WATER
            }
            UnitType::Corvette => TARGET_CLASS_SEA_STEALTH | TARGET_CLASS_WATER,
            UnitType::GunTurret
            | UnitType::Artillery
            | UnitType::MissileLauncher
            | UnitType::Scout
            | UnitType::Tank
            | UnitType::AssaultGun
            | UnitType::RocketLauncher
            | UnitType::MissileCrawler
            | UnitType::Escort
            | UnitType::Gunboat
            | UnitType::MissileCruiser
            | UnitType::Bomber
            | UnitType::Juggernaut
            | UnitType::AlienTank
            | UnitType::AlienAssaultGun => TARGET_CLASS_LAND | TARGET_CLASS_WATER,
            UnitType::Submarine => TARGET_CLASS_WATER,
            UnitType::AntiAir | UnitType::MobileAntiAir | UnitType::Fighter => TARGET_CLASS_AIR,
            UnitType::AlienPlane => TARGET_CLASS_LAND | TARGET_CLASS_WATER | TARGET_CLASS_AIR,
            UnitType::LandMine | UnitType::SeaMine => TARGET_CLASS_NONE,
            _ => TARGET_CLASS_NONE,
        }
    }
    /// `UnitInfo::DrawStealth(team)` (`unitinfo.cpp:2872`) — updating
    /// unit visibility by scanning and the stealth layers.
    ///
    /// Two outcomes of the oracle:
    /// * the unit is (or becomes) visible — `SpotByTeam`;
    /// * a stealth unit sits in a cell the team has already scanned but the
    ///   matching stealth coverage is gone (`Submarine` without sea-stealth,
    ///   `COMMANDO` without land-stealth) — `Draw(team)`, i.e. the unit is hidden
    ///   again. Without this branch a submarine that lost its corvette coverage
    ///   (the corvette died or drove off while some other scan kept the cell
    ///   covered) stayed visible to every team for the rest of the game.
    pub(crate) fn draw_stealth(world: &mut GameState, id: UnitId, team: TeamId) {
        let Some(unit) = world.unit(id).cloned() else {
            return;
        };

        let underwater = world.is_unit_under_water(&unit);

        if unit.is_detected_by_team(team)
            || (!underwater
                && unit.unit_type != UnitType::Infiltrator
                && unit.unit_type != UnitType::LandMine
                && unit.unit_type != UnitType::SeaMine)
        {
            world.spot_by_team(id, team);
            return;
        }

        // C++ guards both stealth checks with `heat_map != nullptr` (the
        // `ALIEN` slot has no map).
        if heat_map_index(team).is_none() {
            return;
        }

        let grid_x = i32::from(unit.grid.x);
        let grid_y = i32::from(unit.grid.y);

        // `(IsUnitUnderWater && heat_map && !GetStealthSea)` —
        // `(COMMANDO && heat_map && !GetStealthLand)`.
        let lost_cover = (underwater && world.ai_heat_map_stealth_sea(team, grid_x, grid_y) == 0)
            || (unit.unit_type == UnitType::Infiltrator
                && world.ai_heat_map_stealth_land(team, grid_x, grid_y) == 0);

        if lost_cover {
            Self::hide_unit_from_team(world, id, team);
        }
    }
    /// `UnitInfo::Draw(team)` (`unitinfo.cpp:2842`), the simulation part: a unit
    /// that has left the team's scan coverage loses its visibility.
    ///
    /// `UnitInfo::Draw(team)` (`unitinfo.cpp:2842-2872`) also does the sprite
    /// bookkeeping of a stealth unit that leaves the scan: when the unit is under
    /// water (`SUBMARNE`, `CLNTRANS` on water) and **no** enemy team sees it any
    /// more, it dives again — `image_base = 0`. `SpotByTeam` had surfaced it with
    /// `8`; without this reset a spotted submarine stayed surfaced forever and
    /// "diving" did not exist in the port.
    pub(crate) fn hide_unit_from_team(world: &mut GameState, id: UnitId, team: TeamId) {
        let Some(unit) = world.unit(id).cloned() else {
            return;
        };

        if unit.team == team || !unit.is_visible_to_team(team) {
            return;
        }

        let mut unit = unit;
        unit.set_visible_to_team(team, false);

        if world.is_unit_under_water(&unit) {
            let still_seen = (0..crate::game::PLAYER_TEAM_COUNT).any(|index| {
                let other = TeamId(index as u8);
                other != unit.team && unit.is_visible_to_team(other)
            });

            if !still_seen {
                unit.image_base = 0;
                unit.image_index = i16::from(unit.angle);
            }
        }

        world.write_unit(id, unit);
    }
    /// `Access_DrawUnit` (`access.cpp:691`) — the per-team visibility pass run by
    /// `Access_UpdateMapStatus(unit, true)` for the unit being updated.
    ///
    /// Heat-map callouts (`Access_OnCellRevealed`) only fire when a cell becomes
    /// covered for the first time. A unit that **moves into an already scanned
    /// cell** therefore has to be spotted by this pass; without it the mover
    /// stays invisible to the scanning team, and its sentry units never react
    /// (`UnitsManager_ShouldAttack` requires `IsVisibleToTeam`).
    pub(crate) fn access_draw_unit(&mut self, unit: &UnitInfo) {
        let grid_x = i32::from(unit.grid.x);
        let grid_y = i32::from(unit.grid.y);

        for team_index in 0..crate::game::PLAYER_TEAM_COUNT {
            let team = TeamId(team_index as u8);

            // C++ `Access_DrawUnit`: `PLAYER_TEAM_RED .. PLAYER_TEAM_MAX - 1`
            // (`PLAYER_TEAM_ALIEN` has no heat map).
            if self.teams[team_index].team_type == TeamKind::None {
                continue;
            }
            if heat_map_index(team).is_none() {
                continue;
            }

            // `heat_map->GetStealthSea(grid)` — a submerged unit inside the
            // team's sea-stealth coverage is spotted.
            if self.ai_heat_map_stealth_sea(team, grid_x, grid_y) != 0
                && self.is_unit_under_water(unit)
            {
                self.spot_by_team(unit.id, team);
            }

            // `heat_map->GetStealthLand(grid)` — the same for commandos.
            if unit.unit_type == UnitType::Infiltrator
                && self.ai_heat_map_stealth_land(team, grid_x, grid_y) != 0
            {
                self.spot_by_team(unit.id, team);
            }

            if self.is_visible_on_heat_map(unit, team) {
                Self::draw_stealth(self, unit.id, team);
            } else {
                Self::hide_unit_from_team(self, unit.id, team);
            }
        }
    }
    /// Counting "new targets" when a cell is revealed (`Access_OnCellRevealed`).
    pub(crate) fn reveal_cell(&mut self, team: TeamId, grid_x: i32, grid_y: i32) -> u32 {
        let grid = Point::new(grid_x as i16, grid_y as i16);

        self.ai_set_info_map_point(team, grid);

        let ids: Vec<UnitId> = self.units_at(grid).to_vec();
        let mut revealed_target_class = access::TARGET_CLASS_NONE;

        for id in ids {
            let Some(unit) = self.unit(id) else { continue };
            if unit.is_visible_to_team(team) {
                continue;
            }

            Self::draw_stealth(self, id, team);

            if let Some(unit) = self.unit(id) {
                if unit.is_visible_to_team(team) && unit.team != team {
                    revealed_target_class |= Self::attack_target_group(unit);
                }
            }
        }

        revealed_target_class
    }
    /// `Access_OnCellHidden` (in the simulation part — only the mine map).
    pub(crate) fn hide_cell(&mut self, team: TeamId, grid_x: i32, grid_y: i32) {
        self.ai_update_mine_map(team, Point::new(grid_x as i16, grid_y as i16));
    }
    /// `Access_OnSeaStealthRevealed` — detecting underwater units in a cell.
    pub(crate) fn reveal_sea_stealth(&mut self, team: TeamId, grid_x: i32, grid_y: i32) {
        let ids: Vec<UnitId> = self
            .units_at(Point::new(grid_x as i16, grid_y as i16))
            .to_vec();

        for id in ids {
            let under_water = self
                .unit(id)
                .map(|unit| self.is_unit_under_water(unit))
                .unwrap_or(false);

            if under_water {
                self.spot_by_team(id, team);
            }
        }
    }
    /// `Access_OnLandStealthRevealed` — detecting commandos in a cell.
    pub(crate) fn reveal_land_stealth(&mut self, team: TeamId, grid_x: i32, grid_y: i32) {
        let ids: Vec<UnitId> = self
            .units_at(Point::new(grid_x as i16, grid_y as i16))
            .to_vec();

        for id in ids {
            let is_commando = self
                .unit(id)
                .map(|unit| unit.unit_type == UnitType::Infiltrator)
                .unwrap_or(false);

            if is_commando {
                self.spot_by_team(id, team);
            }
        }
    }
}
