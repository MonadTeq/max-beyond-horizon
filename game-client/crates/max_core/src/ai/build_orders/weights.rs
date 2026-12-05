//! Weight-table construction and adaptation (`aiplayer.cpp`).
//! Split from `build_orders` under HR-2.2; behaviour-neutral.

use super::*;

/// `GetWeightTable` (`aiplayer.cpp:945`).
///
/// `unit_type == None` — C++ `INVALID_ID`: the composed table (air defense +
/// bomber + submarine, the commando table for expert opponents, and the table of
/// every spotted enemy type). Unknown types fall through to the generic table.
pub(crate) fn get_weight_table(
    player: &AiPlayer,
    world: &crate::game::GameState,
    unit_type: Option<UnitType>,
) -> WeightTable {
    let Some(unit_type) = unit_type else {
        let mut table = WeightTable::new(0);

        table.merge(&player.weight_table_air_defense);
        table.merge(&player.weight_table_bomber);
        table.merge(&player.weight_table_submarine);

        if world.ai.settings.opponent >= Opponent::Expert as u8 {
            let buildable = is_buildable(UnitType::Infiltrator);
            table.add_buildable(UnitType::Infiltrator, 1, buildable);
        }

        for spotted in &player.spotted_units {
            let Some(spotted_type) = spotted
                .unit
                .and_then(|unit_id| world.unit(unit_id))
                .map(|unit| unit.unit_type)
            else {
                // C++ dereferences `SpottedUnit::GetUnit()` without a null check;
                // a spotted unit that no longer exists is simply skipped here.
                continue;
            };

            let table_for_type = get_weight_table(player, world, Some(spotted_type));
            table.merge(&table_for_type);
        }

        return table;
    };

    match unit_type {
        UnitType::Escort => player.weight_table_fastboat.clone(),
        UnitType::Fighter | UnitType::AlienPlane | UnitType::AirTransport | UnitType::Awac => {
            player.weight_table_aircrafts.clone()
        }
        UnitType::Corvette => player.weight_table_corvette.clone(),
        UnitType::Juggernaut | UnitType::Gunboat => player.weight_table_battleships.clone(),
        UnitType::Submarine => player.weight_table_submarine.clone(),
        UnitType::MissileCruiser => player.weight_table_missileboat.clone(),
        UnitType::SeaTransport | UnitType::CargoShip => player.weight_table_support_ships.clone(),
        UnitType::AlienTank | UnitType::Tank => player.weight_table_tanks.clone(),
        UnitType::AlienAssaultGun | UnitType::AssaultGun | UnitType::RocketLauncher => {
            player.weight_table_assault_guns.clone()
        }
        UnitType::Bomber => player.weight_table_bomber.clone(),
        UnitType::MissileCrawler => player.weight_table_missile_launcher.clone(),
        UnitType::Infiltrator => player.weight_table_commando.clone(),
        UnitType::Infantry => player.weight_table_infantry.clone(),
        UnitType::Scout => player.weight_table_scout.clone(),
        UnitType::MobileAntiAir | UnitType::AntiAir => player.weight_table_air_defense.clone(),
        UnitType::LandMine | UnitType::SeaMine => player.weight_table_generic.clone(),
        UnitType::GunTurret | UnitType::Artillery | UnitType::MissileLauncher => {
            player.weight_table_ground_defense.clone()
        }
        _ => player.weight_table_generic.clone(),
    }
}

/// `GetFilteredWeightTable` (`aiplayer.cpp:3387`).
///
/// `flags`:
/// * `0x01` — zero the weights of stationary types (`STATIONARY`);
/// * `0x02` — zero the weights of regenerating alien types (`REGENERATING_UNIT`).
pub(crate) fn get_filtered_weight_table(
    player: &AiPlayer,
    world: &crate::game::GameState,
    unit_type: Option<UnitType>,
    flags: u8,
) -> WeightTable {
    let mut table = get_weight_table(player, world, unit_type);

    for entry in table.entries_mut() {
        let Some(entry_type) = entry.unit_type else {
            continue;
        };

        let type_flags = unit_type_flags(entry_type);

        if flags & 0x01 != 0 && type_flags & unit_flags::STATIONARY != 0 {
            entry.weight = 0;
        }

        if flags & 0x02 != 0 && type_flags & unit_flags::REGENERATING_UNIT != 0 {
            entry.weight = 0;
        }
    }

    table
}

/// `AiPlayer::IsSurfaceTypePresent` (`aiplayer.cpp:3481`): whether a cell of
/// `surface_type` is within `range` of `site`.
pub(crate) fn is_surface_type_present(
    world: &crate::game::GameState,
    site: Point,
    range: i32,
    surface_type: u8,
) -> bool {
    let mut walker = ZoneWalker::new(site, range);

    loop {
        let grid = Point::new(walker.grid_x() as i16, walker.grid_y() as i16);

        if modified_surface_type(world, grid, true) == surface_type {
            return true;
        }

        if !walker.find_next() {
            return false;
        }
    }
}

/// `GetExtendedWeightTable` (`aiplayer.cpp:3459`).
///
/// Adapts the filtered table to the target: alien targets against expert
/// opponents get commandos; other alien targets get the `ADUMP` table; a
/// stationary target that touches water adds a corvette (and a submarine for
/// average opponents and above); finally, land/water attack types whose weapon
/// range does not reach the target's surface are disabled.
pub(crate) fn get_extended_weight_table(
    player: &AiPlayer,
    world: &crate::game::GameState,
    target: &UnitInfo,
    flags: u8,
) -> WeightTable {
    let opponent = world.ai.settings.opponent;
    let team_units = &world.team_units[player.player_team.0 as usize];
    let position = target.grid;

    let mut table = get_filtered_weight_table(player, world, Some(target.unit_type), flags);

    if target.team == crate::team::TeamId::ALIEN && opponent >= Opponent::Expert as u8 {
        table.clear();
        let buildable = is_buildable(UnitType::Infiltrator);
        table.add_buildable(UnitType::Infiltrator, 1, buildable);
    } else {
        if target.team == crate::team::TeamId::ALIEN {
            table =
                get_filtered_weight_table(player, world, Some(UnitType::MaterialStorage), flags);
        }

        if target.flags & unit_flags::STATIONARY != 0 {
            let mut is_water_present = false;
            let (ulx, uly, lrx, lry) = unit_bounds(target);

            for x in ulx..lrx {
                for y in uly..lry {
                    if surface_type(world, Point::new(x as i16, y as i16)) == SURFACE_TYPE_WATER {
                        is_water_present = true;
                    }
                }
            }

            if is_water_present {
                let buildable = is_buildable(UnitType::Corvette);
                table.add_buildable(UnitType::Corvette, 1, buildable);
            }

            if opponent >= Opponent::Average as u8 {
                let buildable = is_buildable(UnitType::Submarine);
                table.add_buildable(UnitType::Submarine, 1, buildable);
            }
        }

        for entry in table.entries_mut() {
            let Some(entry_type) = entry.unit_type else {
                continue;
            };

            let surface_type = unit_type_land_type(entry_type);
            let unit_range = team_units
                .current_unit_values(entry_type as u16)
                .get_attribute(ATTRIB_RANGE);

            if surface_type == SURFACE_TYPE_LAND
                && !is_surface_type_present(world, position, unit_range, SURFACE_TYPE_LAND)
            {
                entry.weight = 0;
            }

            if surface_type == SURFACE_TYPE_WATER
                && !is_surface_type_present(world, position, unit_range, SURFACE_TYPE_WATER)
            {
                entry.weight = 0;
            }
        }
    }

    table
}

/// `UnitInfo::GetBounds` (`unitinfo.cpp`) — the grid rectangle of a unit
/// (`lrx`/`lry` are exclusive, as in the C++ loops).
pub(crate) fn unit_bounds(unit: &UnitInfo) -> (i32, i32, i32, i32) {
    let ulx = i32::from(unit.grid.x);
    let uly = i32::from(unit.grid.y);
    let mut lrx = ulx + 1;
    let mut lry = uly + 1;

    if unit.flags & unit_flags::BUILDING != 0 {
        lrx += 1;
        lry += 1;
    }

    (ulx, uly, lrx, lry)
}

impl AiPlayer {
    /// `AiPlayer::GetWeightTable` (`aiplayer.cpp:945`).
    #[cfg(test)]
    pub(crate) fn get_weight_table(
        &self,
        world: &crate::game::GameState,
        unit_type: Option<UnitType>,
    ) -> WeightTable {
        get_weight_table(self, world, unit_type)
    }

    /// `AiPlayer::GetFilteredWeightTable` (`aiplayer.cpp:3387`).
    pub(crate) fn get_filtered_weight_table(
        &self,
        world: &crate::game::GameState,
        unit_type: Option<UnitType>,
        flags: u8,
    ) -> WeightTable {
        get_filtered_weight_table(self, world, unit_type, flags)
    }

    /// `AiPlayer::GetExtendedWeightTable` (`aiplayer.cpp:3459`).
    pub(crate) fn get_extended_weight_table(
        &self,
        world: &crate::game::GameState,
        target: &UnitInfo,
        flags: u8,
    ) -> WeightTable {
        get_extended_weight_table(self, world, target, flags)
    }
}
