//! Threat maps: damage potential, defenses and threats.
//! Split from `strategy` under HR-2.2; behaviour-neutral.

use super::*;

/// `AIPLAYER_THREAT_MAP_CACHE_ENTRIES` (`aiplayer.cpp:62`).
pub const THREAT_MAP_CACHE_ENTRIES: usize = 10;

/// `AiPlayer::GetThreatMap` (`aiplayer.cpp:761`) — building the threat map.
///
/// C++ caches up to 10 maps by `(risk_level, caution_level)`; here the map
/// is built immediately, the traversal order — `spotted_units` (detection order) and
/// the five unit lists, as in C++.
pub(crate) fn build_threat_map(
    world: &GameState,
    team: TeamId,
    risk_level: i32,
    caution_level: CautionLevel,
) -> ThreatMap {
    let mut map = ThreatMap::new();
    map.team = team.0 as i16;
    map.risk_level = risk_level as u8;
    map.caution_level = caution_level as u8;

    let mut air_map = ThreatMap::new();

    if caution_level as u8 > CautionLevel::AvoidReactionFire as u8 {
        determine_defenses(
            world,
            team,
            UnitListKind::MobileAir,
            &mut air_map.damage_potential_map,
        );
        determine_defenses(
            world,
            team,
            UnitListKind::MobileLandSea,
            &mut map.damage_potential_map,
        );
    }

    let risk_group = match risk_level {
        2 => Some(UnitType::Surveyor),
        3 => Some(UnitType::Fighter),
        4 | 5 => Some(UnitType::Infiltrator),
        6 => Some(UnitType::Submarine),
        7 => Some(UnitType::ArmouredPersonnelCarrier),
        _ => Some(UnitType::Tank),
    };

    let player = &world.ai.players[team.0 as usize];

    for spotted in &player.spotted_units {
        let Some(unit_id) = spotted.unit else {
            continue;
        };
        let Some(unit) = world.unit(unit_id) else {
            continue;
        };

        if is_able_to_attack(world, unit, risk_group, team) {
            let position = spotted.last_position_of(world);
            determine_threats(
                world,
                team,
                unit,
                position,
                caution_level,
                &mut air_map,
                &mut map,
            );
        }
    }

    if caution_level as u8 > CautionLevel::AvoidReactionFire as u8 {
        normalize_threat_map(&mut map);
        normalize_threat_map(&mut air_map);
        sum_up_maps(&mut map.damage_potential_map, &air_map.damage_potential_map);
        sum_up_maps(&mut map.shots_map, &air_map.shots_map);
    }

    // Visibility mask over team heat maps.
    let mut visible = [false; MAP_TILES];

    for other_team in 0..PLAYER_TEAM_COUNT {
        let team_id = TeamId(other_team as u8);
        if team_id == team || world.teams[other_team].team_type == TeamKind::None {
            continue;
        }

        let heat = &world.ai.heat_maps[other_team];

        for y in 0..MAP_HEIGHT {
            for x in 0..MAP_WIDTH {
                let index = y as usize * MAP_WIDTH as usize + x as usize;

                let is_visible = match risk_level {
                    6 => heat.get_stealth_sea(i32::from(x), i32::from(y)) > 0,
                    4 | 5 => heat.get_stealth_land(i32::from(x), i32::from(y)) > 0,
                    7 => {
                        crate::access::surface_type(world, Point::new(x, y))
                            == crate::access::SURFACE_TYPE_WATER
                            && heat.get_stealth_sea(i32::from(x), i32::from(y)) == 0
                    }
                    _ => heat.get_complete(i32::from(x), i32::from(y)) > 0,
                };

                if is_visible {
                    visible[index] = true;
                }
            }
        }
    }

    for index in 0..MAP_TILES {
        if !visible[index] {
            map.damage_potential_map[index] = 0;
        }
    }

    // Team mines.
    if !matches!(risk_level, 2 | 3) {
        let player = &world.ai.players[team.0 as usize];

        for index in 0..MAP_TILES {
            let density = i16::from(player.mine_map[index]);
            map.damage_potential_map[index] = map.damage_potential_map[index].wrapping_add(density);

            if density > 0 {
                map.shots_map[index] = map.shots_map[index].wrapping_add(1);
            }
        }
    }

    if risk_level != 3 {
        let player = &world.ai.players[team.0 as usize];
        for spotted in &player.spotted_units {
            let Some(unit_id) = spotted.unit else {
                continue;
            };
            let Some(unit) = world.unit(unit_id) else {
                continue;
            };

            if matches!(unit.unit_type, UnitType::LandMine | UnitType::SeaMine) {
                let index = unit.grid.y as usize * MAP_WIDTH as usize + unit.grid.x as usize;
                let attack = unit
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_ATTACK)
                    as i16;
                map.damage_potential_map[index] =
                    map.damage_potential_map[index].wrapping_add(attack);
                map.shots_map[index] = map.shots_map[index].wrapping_add(1);
            }
        }
    }

    map
}

/// `AiPlayer::DetermineDefenses` (`aiplayer.cpp:626`).
pub(crate) fn determine_defenses(
    world: &GameState,
    team: TeamId,
    kind: UnitListKind,
    map: &mut [i16],
) {
    for id in world.unit_list(kind) {
        let Some(unit) = world.unit(*id) else {
            continue;
        };
        if unit.team != team || unit.shots == 0 {
            continue;
        }

        if unit.orders == UnitOrder::Idle || unit.orders == UnitOrder::Disable {
            continue;
        }

        let mut range = unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_RANGE);

        if unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE)
            == 0
        {
            range -= 3;
        }

        if range > 0 {
            let attack = -unit
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_ATTACK)
                * i32::from(unit.shots);
            update_map(map, unit.grid, range, attack as i16, false);
        }
    }
}

/// `AiPlayer::DetermineThreats` (`aiplayer.cpp:644`).
pub(crate) fn determine_threats(
    world: &GameState,
    team: TeamId,
    unit: &UnitInfo,
    position: Point,
    caution_level: CautionLevel,
    air_map: &mut ThreatMap,
    ground_map: &mut ThreatMap,
) {
    let is_air = unit.is_air();
    let _ = team;

    let base = unit.base_values;
    let unit_range = base.get_attribute(crate::unit_values::ATTRIB_RANGE);
    let attack_range = unit_range + base.get_attribute(crate::unit_values::ATTRIB_ATTACK_RADIUS);
    let unit_attack = base.get_attribute(crate::unit_values::ATTRIB_ATTACK);
    let unit_shots = base.get_attribute(crate::unit_values::ATTRIB_ROUNDS);
    let mut ammo = i32::from(unit.ammo);
    let speed = base.get_attribute(crate::unit_values::ATTRIB_SPEED);
    let move_and_fire = base.get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE);

    let target_map = if is_air { air_map } else { ground_map };

    match caution_level {
        CautionLevel::AvoidNextTurnsFire => {
            if move_and_fire != 0 {
                update_threat_maps(
                    target_map,
                    world,
                    unit,
                    position,
                    unit_range,
                    unit_attack,
                    i32::from(unit.shots),
                    &mut ammo,
                    true,
                );

                let movement_range = speed / 2;

                update_threat_maps(
                    target_map,
                    world,
                    unit,
                    position,
                    attack_range + movement_range,
                    unit_attack,
                    unit_shots,
                    &mut ammo,
                    false,
                );
            } else {
                update_threat_maps(
                    target_map,
                    world,
                    unit,
                    position,
                    unit_range,
                    unit_attack,
                    i32::from(unit.shots) + 1,
                    &mut ammo,
                    true,
                );

                let mut remaining = unit_shots;
                loop {
                    remaining -= 1;

                    if remaining <= 0 {
                        break;
                    }

                    let movement_range = ((speed + 1) * remaining) / (remaining + 1);

                    update_threat_maps(
                        target_map,
                        world,
                        unit,
                        position,
                        movement_range + attack_range,
                        unit_attack,
                        1,
                        &mut ammo,
                        false,
                    );
                }
            }
        }
        CautionLevel::AvoidAllDamage => {
            update_threat_maps(
                target_map,
                world,
                unit,
                position,
                attack_range,
                unit_attack,
                unit_shots,
                &mut ammo,
                true,
            );

            let movement_range = if move_and_fire != 0 {
                speed / 2
            } else {
                if unit_shots == 0 {
                    0
                } else {
                    ((speed + 1) * (unit_shots - 1)) / unit_shots
                }
            };

            if movement_range > 0 {
                update_threat_maps(
                    target_map,
                    world,
                    unit,
                    position,
                    movement_range + attack_range,
                    unit_attack,
                    unit_shots,
                    &mut ammo,
                    false,
                );
            }
        }
        CautionLevel::AvoidReactionFire => {
            update_threat_maps(
                target_map,
                world,
                unit,
                position,
                unit_range,
                unit_attack,
                i32::from(unit.shots),
                &mut ammo,
                false,
            );
        }
        CautionLevel::None => {}
    }
}

/// `AiPlayer::UpdateThreatMaps` (`aiplayer.cpp:590`).
pub(crate) fn update_threat_maps(
    map: &mut ThreatMap,
    world: &GameState,
    unit: &UnitInfo,
    position: Point,
    range: i32,
    attack: i32,
    shots: i32,
    ammo: &mut i32,
    normalize: bool,
) {
    let shots = if shots > *ammo { *ammo } else { shots };
    *ammo -= shots;

    let damage_potential = attack * shots;

    if damage_potential <= 0 {
        return;
    }

    if unit.unit_type == UnitType::Submarine || unit.unit_type == UnitType::Corvette {
        let mut walker = crate::ai::threat::ZoneWalker::new(position, range);

        loop {
            let site = walker.current_location();
            let surface = crate::access::surface_type(world, site);

            if surface & crate::ai::threat::SURFACE_WATER_OR_COAST != 0 {
                let index = site.y as usize * MAP_WIDTH as usize + site.x as usize;
                map.damage_potential_map[index] =
                    map.damage_potential_map[index].wrapping_add(damage_potential as i16);
                map.shots_map[index] = map.shots_map[index].wrapping_add(shots as i16);
            }

            if !walker.find_next() {
                break;
            }
        }
    } else {
        update_map(
            &mut map.damage_potential_map,
            position,
            range,
            damage_potential as i16,
            normalize,
        );
        update_map(&mut map.shots_map, position, range, shots as i16, false);
    }
}

/// `AiPlayer::UpdateMap` (`aiplayer.cpp:544`) — overlaying the damage square.
pub(crate) fn update_map(
    map: &mut [i16],
    position: Point,
    range: i32,
    damage_potential: i16,
    normalize: bool,
) {
    let mut walker = crate::ai::threat::ZoneWalker::new(position, range);

    loop {
        let site = walker.current_location();
        let index = site.y as usize * MAP_WIDTH as usize + site.x as usize;

        if normalize && map[index] < 0 {
            map[index] = 0;
        }

        map[index] = map[index].wrapping_add(damage_potential);

        if !walker.find_next() {
            break;
        }
    }
}

/// `AiPlayer::SumUpMaps` (`aiplayer.cpp:717`).
pub(crate) fn sum_up_maps(map1: &mut [i16], map2: &[i16]) {
    for index in 0..map1.len().min(map2.len()) {
        map1[index] = map1[index].wrapping_add(map2[index]);
    }
}

/// `AiPlayer::NormalizeThreatMap` (`aiplayer.cpp:725`).
pub(crate) fn normalize_threat_map(map: &mut ThreatMap) {
    for index in 0..map.damage_potential_map.len() {
        if map.damage_potential_map[index] < 0 {
            map.damage_potential_map[index] = 0;
            map.shots_map[index] = 0;
        }
    }
}

/// `AiPlayer::IsAbleToAttack` (`aiplayer.cpp:736`).
pub(crate) fn is_able_to_attack(
    world: &GameState,
    attacker: &UnitInfo,
    target_type: Option<UnitType>,
    team: TeamId,
) -> bool {
    let Some(target_type) = target_type else {
        return false;
    };

    if attacker.ammo == 0
        || attacker.orders == UnitOrder::Disable
        || attacker.orders == UnitOrder::Idle
        || attacker.hits == 0
        || !crate::access::is_valid_attack_target_type(attacker.unit_type, target_type)
    {
        return false;
    }

    if matches!(attacker.unit_type, UnitType::LandMine | UnitType::SeaMine) {
        return false;
    }

    if matches!(
        attacker.unit_type,
        UnitType::Infiltrator | UnitType::Submarine
    ) && !attacker.is_visible_to_team(team)
    {
        return false;
    }

    let _ = world;
    true
}
