//! Threat maps — C++ `class ThreatMap` (`threatmap.cpp`).
//! Split from `threat` under HR-2.2; behaviour-neutral.

use super::*;

/// `AIPLAYER_THREAT_MAP_CACHE_ENTRIES` (`aiplayer.cpp:62`).
pub const THREAT_MAP_CACHE_ENTRIES: usize = 10;

// ---------------------------------------------------------------------------
// ThreatMap
// ---------------------------------------------------------------------------

/// Threat map — C++ `class ThreatMap`.
///
/// Two layers: `damage_potential` (damage an enemy in the cell can deal) and
/// `shots` (the number of shots). Both are `i16` as in C++, so normalization and
/// overflow are reproduced by the same operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreatMap {
    /// Owning team of the map (`team`).
    pub team: i16,
    /// Cache use counter (`id`).
    pub id: u16,
    /// Risk level (`risk_level`, 0 — the map is free).
    pub risk_level: u8,
    /// The caution level the map was built for.
    pub caution_level: u8,
    /// The armor the damage was computed for (`armor`).
    pub armor: i16,
    /// Damage per cell (`damage_potential_map`), index `y * width + x`.
    pub damage_potential_map: Vec<i16>,
    /// Shots per cell (`shots_map`).
    pub shots_map: Vec<i16>,
}

impl Default for ThreatMap {
    fn default() -> Self {
        Self::new()
    }
}

impl ThreatMap {
    /// `ThreatMap::ThreatMap` — an empty map.
    pub fn new() -> Self {
        Self {
            team: 0,
            id: 0,
            risk_level: 0,
            caution_level: 0,
            armor: 0,
            damage_potential_map: vec![0; MAP_TILES],
            shots_map: vec![0; MAP_TILES],
        }
    }
    /// `ThreatMap::Init` — clearing the maps.
    pub fn init(&mut self) {
        for value in &mut self.damage_potential_map {
            *value = 0;
        }
        for value in &mut self.shots_map {
            *value = 0;
        }
    }
    /// `ThreatMap::Deinit` — release (in Rust — clear + risk reset).
    pub fn deinit(&mut self) {
        self.risk_level = 0;
        self.init();
    }
    /// `ThreatMap::SetRiskLevel`.
    pub fn set_risk_level(&mut self, risk_level: u8) {
        self.risk_level = risk_level;
    }
    /// `ThreatMap::GetRiskLevel(ResourceID)` (`threatmap.cpp:96`).
    pub fn get_risk_level_for_type(unit_type: UnitType) -> i32 {
        match unit_type {
            UnitType::ArmouredPersonnelCarrier => 7,
            UnitType::Submarine => 6,
            UnitType::Infiltrator => 5,
            UnitType::Surveyor => 2,
            _ => {
                if unit_type.is_air() {
                    3
                } else {
                    1
                }
            }
        }
    }
    /// `ThreatMap::GetRiskLevel(UnitInfo*)` — lowering risk for
    /// spotted/disarmed units.
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub(crate) fn get_risk_level_for_unit(world: &GameState, unit: &UnitInfo) -> i32 {
        let mut result = Self::get_risk_level_for_type(unit.unit_type);

        if result >= 4 {
            let mut team_index = 0;
            while team_index < crate::game::PLAYER_TEAM_COUNT {
                let team = TeamId(team_index as u8);
                if unit.team != team && unit.is_detected_by_team(team) {
                    break;
                }
                team_index += 1;
            }

            if team_index < crate::game::PLAYER_TEAM_COUNT {
                result = 1;
            } else if result == 5 && unit.shots == 0 {
                result = 4;
            }
        }

        let _ = world;
        result
    }
    /// `ThreatMap::Update(armor)` — recomputing damage on an armor change.
    pub fn update(&mut self, armor: i32) {
        if i32::from(self.armor) != armor {
            let difference = i32::from(self.armor) - armor;
            self.armor = armor as i16;

            for index in 0..self.damage_potential_map.len() {
                let shots = i32::from(self.shots_map[index]);
                let current = i32::from(self.damage_potential_map[index]);
                self.damage_potential_map[index] = (current + shots * difference) as i16;
            }
        }
    }
    /// Damage value in a cell (`damage_potential_map[x][y]`).
    pub fn damage_at(&self, grid_x: i32, grid_y: i32) -> i32 {
        if grid_x < 0
            || grid_y < 0
            || grid_x >= i32::from(MAP_WIDTH)
            || grid_y >= i32::from(MAP_HEIGHT)
        {
            return 0;
        }

        i32::from(
            self.damage_potential_map[(grid_y as usize) * MAP_WIDTH as usize + grid_x as usize],
        )
    }
    /// Shots value in a cell.
    pub fn shots_at(&self, grid_x: i32, grid_y: i32) -> i32 {
        if grid_x < 0
            || grid_y < 0
            || grid_x >= i32::from(MAP_WIDTH)
            || grid_y >= i32::from(MAP_HEIGHT)
        {
            return 0;
        }

        i32::from(self.shots_map[(grid_y as usize) * MAP_WIDTH as usize + grid_x as usize])
    }
}
