//! Scanning heat map layers — C++ `struct HeatMapCell` and `class HeatMap` (`heatmap.cpp`).
//! Split from `threat` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// HeatMap
// ---------------------------------------------------------------------------

/// A heat-map cell — C++ `struct HeatMapCell`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HeatMapCell {
    /// Scanning (all units).
    pub complete: u32,
    /// Submarine detection (corvettes).
    pub stealth_sea: u32,
    /// Commando/infantry detection.
    pub stealth_land: u32,
}

/// Team scanning heat map — C++ `class HeatMap`.
///
/// `complete` is always updated; stealth layers — only for units that pass
/// the qualifier (`CORVETTE` → sea, `COMMANDO`/`INFANTRY` → land), as in
/// `resource_manager.cpp:1309-1310`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeatMap {
    /// Owning team (`m_team`).
    pub team: TeamId,
    /// Cells in `y * width + x` order.
    cells: Vec<HeatMapCell>,
}

impl HeatMap {
    /// `HeatMap::HeatMap(width, height, team, …)` — a standard-size map.
    pub fn new(team: TeamId) -> Self {
        Self {
            team,
            cells: vec![HeatMapCell::default(); MAP_TILES],
        }
    }
    /// `HeatMap::GetWidth`/`GetHeight` (standard map).
    pub const fn width(&self) -> i32 {
        MAP_WIDTH as i32
    }
    /// Map height.
    pub const fn height(&self) -> i32 {
        MAP_HEIGHT as i32
    }
    /// `HeatMap::GetCells`.
    pub fn cells(&self) -> &[HeatMapCell] {
        &self.cells
    }
    /// `HeatMap::LoadV70` (`heatmap.cpp:197`) — loading the three layers from a save.
    ///
    /// C++ reads `int8_t[112*112]` and **clamps negative values to 0**
    /// (`legacy < 0 ? 0 : legacy`): in DOS saves uninitialized cells
    /// could be negative. The analog of `complete_clamped` in `save.rs`, but
    /// here — directly into the live `AiState::heat_maps` structure.
    pub fn load_v70(
        &mut self,
        complete: &[i8; MAP_TILES],
        stealth_sea: &[i8; MAP_TILES],
        stealth_land: &[i8; MAP_TILES],
    ) {
        let clamp = |value: i8| -> u32 {
            if value < 0 {
                0
            } else {
                value as u32
            }
        };

        for (index, cell) in self.cells.iter_mut().enumerate() {
            *cell = HeatMapCell {
                complete: clamp(complete[index]),
                stealth_sea: clamp(stealth_sea[index]),
                stealth_land: clamp(stealth_land[index]),
            };
        }
    }
    /// `HeatMap::GetIndex` — `y * width + x`.
    pub(crate) fn index(x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= i32::from(MAP_WIDTH) || y >= i32::from(MAP_HEIGHT) {
            return None;
        }

        Some((y as usize) * MAP_WIDTH as usize + x as usize)
    }
    /// `HeatMap::GetComplete` (0 off the map).
    pub fn get_complete(&self, grid_x: i32, grid_y: i32) -> u32 {
        Self::index(grid_x, grid_y)
            .map(|index| self.cells[index].complete)
            .unwrap_or(0)
    }
    /// `HeatMap::GetStealthSea`.
    pub fn get_stealth_sea(&self, grid_x: i32, grid_y: i32) -> u32 {
        Self::index(grid_x, grid_y)
            .map(|index| self.cells[index].stealth_sea)
            .unwrap_or(0)
    }
    /// `HeatMap::GetStealthLand`.
    pub fn get_stealth_land(&self, grid_x: i32, grid_y: i32) -> u32 {
        Self::index(grid_x, grid_y)
            .map(|index| self.cells[index].stealth_land)
            .unwrap_or(0)
    }
    /// `HeatMap::IsVisible(x, y)`.
    pub fn is_visible(&self, grid_x: i32, grid_y: i32) -> bool {
        self.get_complete(grid_x, grid_y) > 0
    }
    /// `HeatMap::IsVisible(unit)` — for 2×2 structures four cells are checked.
    pub fn is_unit_visible(&self, unit: &UnitInfo) -> bool {
        if unit.is_quad() {
            return self.get_complete(i32::from(unit.grid.x), i32::from(unit.grid.y)) > 0
                || self.get_complete(i32::from(unit.grid.x) + 1, i32::from(unit.grid.y)) > 0
                || self.get_complete(i32::from(unit.grid.x), i32::from(unit.grid.y) + 1) > 0
                || self.get_complete(i32::from(unit.grid.x) + 1, i32::from(unit.grid.y) + 1) > 0;
        }

        self.get_complete(i32::from(unit.grid.x), i32::from(unit.grid.y)) > 0
    }
    /// `HeatMap::Clear`.
    pub fn clear(&mut self) {
        for cell in &mut self.cells {
            *cell = HeatMapCell::default();
        }
    }
    /// `HeatMap::Add` without callout calls: returns `(complete_was_hidden,
    /// sea_transition, land_transition)`.
    ///
    /// A **stealth transition** is a layer that passed its qualifier and was zero
    /// before this contribution (`heatmap.cpp:67-85`): only a `CORVETTE` raises
    /// `stealth_sea`, only `COMMANDO`/`INFANTRY` raise `stealth_land`, and the
    /// `on_sea_revealed`/`on_land_revealed` callouts fire exactly on those
    /// transitions. A layer that is merely still zero (every cell no corvette
    /// covers) is *not* a transition.
    pub(crate) fn add_raw(
        &mut self,
        unit: &UnitInfo,
        grid_x: i32,
        grid_y: i32,
    ) -> (bool, bool, bool) {
        let Some(index) = Self::index(grid_x, grid_y) else {
            return (false, false, false);
        };

        let cell = &mut self.cells[index];

        let mut sea_transition = false;
        let mut land_transition = false;

        if unit.unit_type == UnitType::Corvette {
            sea_transition = cell.stealth_sea == 0;
            cell.stealth_sea = cell.stealth_sea.wrapping_add(1);
        }

        if matches!(unit.unit_type, UnitType::Infiltrator | UnitType::Infantry) {
            land_transition = cell.stealth_land == 0;
            cell.stealth_land = cell.stealth_land.wrapping_add(1);
        }

        let was_hidden = cell.complete == 0;
        cell.complete = cell.complete.wrapping_add(1);

        (was_hidden, sea_transition, land_transition)
    }
    /// `HeatMap::Remove` without callout calls: returns `complete_was_hidden`.
    pub(crate) fn remove_raw(&mut self, unit: &UnitInfo, grid_x: i32, grid_y: i32) -> bool {
        let Some(index) = Self::index(grid_x, grid_y) else {
            return false;
        };

        let cell = &mut self.cells[index];

        if unit.unit_type == UnitType::Corvette && cell.stealth_sea > 0 {
            cell.stealth_sea -= 1;
        }

        if matches!(unit.unit_type, UnitType::Infiltrator | UnitType::Infantry)
            && cell.stealth_land > 0
        {
            cell.stealth_land -= 1;
        }

        if cell.complete > 0 {
            cell.complete -= 1;
        }

        cell.complete == 0
    }
}

// ---------------------------------------------------------------------------
// Integration with GameState: Access_UpdateMapStatus and callouts
// ---------------------------------------------------------------------------

/// Heat-map index of a team or `None` for `ALIEN`.
///
/// In C++ the heat map is a `std::unique_ptr` of the `TeamInfo` slot, and
/// `ResourceManager_InitHeatMaps` creates it only for teams with
/// `team_type != TEAM_TYPE_NONE`; `PLAYER_TEAM_ALIEN` has `team_type` `NONE`, and
/// `heat_map == nullptr`. Therefore all layer accesses for `ALIEN` (and any
/// index outside `0..PLAYER_TEAM_COUNT`) are ignored, like the
/// `if (team_info.heat_map)` checks in `access.cpp`/`unitinfo.cpp`.
#[inline]
pub(crate) fn heat_map_index(team: TeamId) -> Option<usize> {
    let index = team.0 as usize;
    (index < crate::game::PLAYER_TEAM_COUNT).then_some(index)
}
