//! Spotted units, information and mine maps, military rosters.
//! Split from `strategy` under HR-2.2; behaviour-neutral.

use super::*;

/// A spotted unit — C++ `class SpottedUnit` (`spottedunit.cpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpottedUnit {
    /// Unit.
    pub unit: Option<UnitId>,
    /// The task working on this unit (`GetTask`).
    pub task: Option<u32>,
    /// Observer team.
    pub team: TeamId,
    /// Last known position.
    pub last_position: Point,
    /// Whether it is currently visible (`visible_to_team`).
    pub visible_to_team: bool,
}

impl SpottedUnit {
    /// `SpottedUnit::SpottedUnit(unit, team)`.
    pub fn new(unit: &UnitInfo, team: TeamId) -> Self {
        Self {
            unit: Some(unit.id),
            task: None,
            team,
            visible_to_team: unit.is_visible_to_team(team),
            last_position: unit.grid,
        }
    }
    /// `SpottedUnit::GetLastPosition` — visible → current cell, otherwise the last one.
    pub(crate) fn last_position_of(&self, world: &GameState) -> Point {
        let Some(unit_id) = self.unit else {
            return self.last_position;
        };

        match world.unit(unit_id) {
            Some(unit) if unit.is_visible_to_team(self.team) => unit.grid,
            _ => self.last_position,
        }
    }
    /// `SpottedUnit::UpdatePosition`.
    pub(crate) fn update_position(&mut self, world: &GameState) {
        if let Some(unit) = self.unit.and_then(|unit_id| world.unit(unit_id)) {
            self.last_position = unit.grid;
        }
    }
    /// `SpottedUnit::SetVisible`.
    pub(crate) fn set_visible(&mut self, visible: bool, world: &GameState) {
        self.visible_to_team = visible;
        self.update_position(world);
    }
}

impl AiPlayer {
    // -----------------------------------------------------------------------
    // Information and mine maps
    // -----------------------------------------------------------------------

    pub(crate) fn map_index(site: Point) -> Option<usize> {
        if site.x < 0 || site.y < 0 || site.x >= MAP_WIDTH || site.y >= MAP_HEIGHT {
            return None;
        }

        Some(site.y as usize * MAP_WIDTH as usize + site.x as usize)
    }
    /// `AiPlayer::SetInfoMapPoint` (`aiplayer.cpp:3411`).
    pub fn set_info_map_point(&mut self, site: Point) {
        if let Some(index) = Self::map_index(site) {
            if self.info_map[index] == INFO_MAP_NO_INFO {
                self.info_map[index] = INFO_MAP_EXPLORED;
            }
        }
    }
    /// `AiPlayer::MarkMineMapPoint` (`aiplayer.cpp:3423`).
    pub fn mark_mine_map_point(&mut self, site: Point) {
        if let Some(index) = Self::map_index(site) {
            if self.info_map[index] != INFO_MAP_MINE_FIELD {
                self.info_map[index] |= INFO_MAP_MINE_FIELD;
            }
        }
    }
    /// `AiPlayer::UpdateMineMap` (`aiplayer.cpp:3417`).
    pub fn update_mine_map(&mut self, site: Point) {
        if let Some(index) = Self::map_index(site) {
            if self.mine_map[index] > 0 {
                if self.info_map[index] & INFO_MAP_MINE_FIELD == 0 {
                    self.info_map[index] |= INFO_MAP_MINE_FIELD;
                }
            } else {
                self.info_map[index] &= !INFO_MAP_MINE_FIELD;
            }
        }
    }
    /// `AiPlayer::GetMineMapEntry` (`aiplayer.cpp:3429`).
    pub fn get_mine_map_entry(&self, site: Point) -> i8 {
        Self::map_index(site)
            .map(|index| self.mine_map[index])
            .unwrap_or(0)
    }
    /// `AiPlayer::ClearZone` (`aiplayer.cpp:3367`) — zone clearing task.
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub(crate) fn clear_zone(&mut self, world: &mut GameState, unit: UnitId) {
        let Some(info) = world.unit(unit).cloned() else {
            return;
        };

        let air = info.is_air();
        let slot = if air {
            &mut self.task_clear_air_zone
        } else {
            &mut self.task_clear_ground_zone
        };

        if slot.is_none() {
            let kind = TaskKind::ClearZone {
                state: 0,
                zones: vec![info.grid],
                moving_unit: None,
            };

            let task_id = world.ai_append_task(
                self.player_team,
                None,
                crate::ai::task::TASK_PRIORITY_EMERGENCY,
                kind,
            );

            *slot = Some(task_id);
        }
    }
    // -----------------------------------------------------------------------
    // Observations
    // -----------------------------------------------------------------------

    /// `AiPlayer::UnitSpotted` (`aiplayer.cpp:3606`).
    pub(crate) fn unit_spotted(&mut self, world: &mut GameState, unit: UnitId) {
        let Some(info) = world.unit(unit).cloned() else {
            return;
        };

        if info.team == self.player_team {
            return;
        }

        if info.flags & unit_flags::GROUND_COVER != 0
            && info.unit_type != UnitType::LandMine
            && info.unit_type != UnitType::SeaMine
        {
            return;
        }

        self.invalidate_threat_maps();

        // Update the existing record (no duplicates).
        if let Some(spot) = self
            .spotted_units
            .iter_mut()
            .find(|spotted| spotted.unit == Some(unit))
        {
            spot.set_visible(true, world);
            return;
        }

        let spotted = SpottedUnit::new(&info, self.player_team);
        self.spotted_units.push(spotted);

        if info.unit_type == UnitType::LandMine || info.unit_type == UnitType::SeaMine {
            self.mine_spotted(world, &info);
        }

        let has_key_facility = self.spotted_units.iter().any(|spotted| {
            spotted
                .unit
                .and_then(|unit_id| world.unit(unit_id))
                .map(|unit| Self::is_key_facility(unit.unit_type))
                .unwrap_or(false)
        });

        if (Self::is_key_facility(info.unit_type)
            || (!has_key_facility && info.unit_type == UnitType::Constructor))
            && self.is_enemy_team(world, info.team)
        {
            let index = (self.spotted_units.len() - 1) as u32;
            self.determine_attack(world, index, TASK_PRIORITY_ATTACK_DEFAULT);
        }
    }
    /// `AiPlayer::UnitHidden` (`aiplayer.cpp:3648`).
    #[allow(dead_code)] // Oracle trace: called by the Ai_UnitHidden port only.
    pub(crate) fn unit_hidden(&mut self, world: &GameState, unit: UnitId) {
        if let Some(spot) = self
            .spotted_units
            .iter_mut()
            .find(|spotted| spotted.unit == Some(unit))
        {
            spot.set_visible(false, world);
        }
    }
    /// `AiPlayer::RemoveUnit` (`aiplayer.cpp:3592`).
    pub fn remove_unit(&mut self, unit: UnitId) {
        self.air_force.retain(|id| *id != unit);
        self.ground_forces.retain(|id| *id != unit);
        self.spotted_units
            .retain(|spotted| spotted.unit != Some(unit));
    }
    /// `AiPlayer::AddMilitaryUnit` (`aiplayer.cpp:2195`).
    pub(crate) fn add_military_unit(&mut self, world: &GameState, unit: UnitId) {
        let Some(info) = world.unit(unit) else {
            return;
        };

        if info.team != self.player_team {
            return;
        }

        let list = if info.is_air() {
            &mut self.air_force
        } else {
            &mut self.ground_forces
        };

        if !list.contains(&unit) {
            list.push(unit);
        }
    }
    /// `AiPlayer::IsKeyFacility` (`aiplayer.cpp:326`).
    pub fn is_key_facility(unit_type: UnitType) -> bool {
        matches!(
            unit_type,
            UnitType::MiningStation
                | UnitType::EcoSphere
                | UnitType::GoldRefinery
                | UnitType::ResearchCentre
                | UnitType::LightVehiclePlant
                | UnitType::HeavyVehiclePlant
                | UnitType::Shipyard
                | UnitType::AirUnitsPlant
                | UnitType::TrainingHall
                | UnitType::PowerGenerator
                | UnitType::PowerStation
        )
    }
    /// `AiPlayer::MineSpotted` (`aiplayer.cpp:1078`) — mine density.
    pub(crate) fn mine_spotted(&mut self, world: &GameState, unit: &UnitInfo) {
        let mut walker = crate::ai::threat::ZoneWalker::new(unit.grid, 1);
        let density = self.minefield_density.max(0) as i32;

        loop {
            let site = walker.current_location();

            if let Some(index) = Self::map_index(site) {
                let value = self.mine_map[index] as i32 + density.max(1);
                self.mine_map[index] = value.min(i8::MAX as i32) as i8;
            }

            if !walker.find_next() {
                break;
            }
        }

        let _ = world;
    }
    /// `AiPlayer::FindMines` (`aiplayer.cpp:3442`) — create `TaskFindMines`.
    pub(crate) fn find_mines(&mut self, world: &mut GameState, unit: UnitId) {
        let Some(info) = world.unit(unit).cloned() else {
            return;
        };

        let has_mines = self.mine_map.iter().any(|value| *value > 0);

        if !has_mines {
            return;
        }

        if self.find_mines_task.is_none() {
            let kind = TaskKind::find_mines(info.grid);
            let task_id =
                world.ai_append_task(self.player_team, None, TASK_PRIORITY_FIND_MINES, kind);

            self.find_mines_task = Some(task_id);
        }
    }
}
