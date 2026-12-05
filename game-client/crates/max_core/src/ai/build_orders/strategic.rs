//! Strategic and generic build-order selection (`aiplayer.cpp`).
//! Split from `build_orders` under HR-2.2; behaviour-neutral.

use super::*;

/// `AiPlayer::GetMaxSpottedScan` (`aiplayer.cpp:1686`) — the best scan of the
/// spotted enemy units of a type (0 if none).
pub(crate) fn get_max_spotted_scan(
    player: &AiPlayer,
    world: &crate::game::GameState,
    unit_type: UnitType,
) -> i32 {
    let mut result = 0;

    for spotted in &player.spotted_units {
        let Some(unit) = spotted.unit.and_then(|unit_id| world.unit(unit_id)) else {
            continue;
        };

        if unit.unit_type == unit_type && player.is_enemy_team(world, unit.team) {
            result = result.max(unit.base_values.get_attribute(ATTRIB_SCAN));
        }
    }

    result
}

/// `AiPlayer::ChooseStrategicBuildOrders` (`aiplayer.cpp:1700`).
///
/// `mode == true` — only the reconnaissance needs and the strategy's first
/// combat orders (used by `ChooseInitialUpgrades`); `mode == false` — the full
/// list, including the generic recon needs and the low-priority extras (used by
/// `BeginTurn`).
pub(crate) fn choose_strategic_build_orders(
    player: &AiPlayer,
    world: &crate::game::GameState,
    mode: bool,
) -> Vec<BuildOrder> {
    let mut build_orders = Vec::new();

    if mode {
        match player.strategy {
            AiStrategy::Missiles | AiStrategy::CombinedArms => {
                check_reconnaissance_needs(
                    player,
                    world,
                    &mut build_orders,
                    UnitType::Scanner,
                    false,
                );
            }
            AiStrategy::Air => {
                check_reconnaissance_needs(player, world, &mut build_orders, UnitType::Awac, true);
            }
            AiStrategy::Sea => {
                check_reconnaissance_needs(
                    player,
                    world,
                    &mut build_orders,
                    UnitType::Escort,
                    true,
                );
            }
            _ => {}
        }
    } else {
        check_reconnaissance_needs(player, world, &mut build_orders, UnitType::Scanner, true);
        check_reconnaissance_needs(player, world, &mut build_orders, UnitType::Awac, true);
        check_reconnaissance_needs(player, world, &mut build_orders, UnitType::Escort, true);
        check_reconnaissance_needs(player, world, &mut build_orders, UnitType::Scout, true);

        let commando_scan = world.team_units[player.player_team.0 as usize]
            .current_unit_values(UnitType::Infiltrator as u16)
            .get_attribute(ATTRIB_SCAN);

        if get_max_spotted_scan(player, world, UnitType::Infantry) >= commando_scan {
            add_build_order(&mut build_orders, UnitType::Infiltrator, ATTRIB_SCAN);
        }

        let submarine_scan = world.team_units[player.player_team.0 as usize]
            .current_unit_values(UnitType::Submarine as u16)
            .get_attribute(ATTRIB_SCAN);

        if get_max_spotted_scan(player, world, UnitType::Corvette) >= submarine_scan {
            add_build_order(&mut build_orders, UnitType::Submarine, ATTRIB_SCAN);
        }

        process_build_orders(player, world, &mut build_orders);
    }

    if build_orders.is_empty() {
        strategic_build_orders_for_strategy(player, &mut build_orders, mode);
    }

    if !mode {
        process_build_orders(player, world, &mut build_orders);
    }

    build_orders
}

/// The `switch (strategy)` body of `ChooseStrategicBuildOrders`.
pub(crate) fn strategic_build_orders_for_strategy(
    player: &AiPlayer,
    build_orders: &mut Vec<BuildOrder>,
    mode: bool,
) {
    let mut add = |unit_type: UnitType, attribute: u8| {
        add_build_order(build_orders, unit_type, attribute);
    };

    match player.strategy {
        AiStrategy::Defensive => {
            add(UnitType::MissileLauncher, ATTRIB_RANGE);
            add(UnitType::MissileLauncher, ATTRIB_ATTACK);

            if !mode {
                add(UnitType::Radar, ATTRIB_SCAN);

                add(UnitType::GunTurret, ATTRIB_ATTACK);
                add(UnitType::GunTurret, ATTRIB_ROUNDS);
                add(UnitType::GunTurret, ATTRIB_ARMOR);
                add(UnitType::GunTurret, ATTRIB_HITS);
                add(UnitType::GunTurret, ATTRIB_RANGE);

                add(UnitType::AntiAir, ATTRIB_ROUNDS);
                add(UnitType::AntiAir, ATTRIB_RANGE);
                add(UnitType::AntiAir, ATTRIB_ATTACK);
            }
        }

        AiStrategy::Missiles => {
            add(UnitType::MissileCrawler, ATTRIB_RANGE);

            if !mode {
                add(UnitType::Scanner, ATTRIB_SCAN);

                add(UnitType::MissileCrawler, ATTRIB_ATTACK);

                add(UnitType::Scanner, ATTRIB_SPEED);

                add(UnitType::MissileCrawler, ATTRIB_SPEED);

                add(UnitType::MissileCruiser, ATTRIB_RANGE);
                add(UnitType::MissileCruiser, ATTRIB_ATTACK);
                add(UnitType::MissileCruiser, ATTRIB_SPEED);

                add(UnitType::Escort, ATTRIB_SCAN);
                add(UnitType::Escort, ATTRIB_SPEED);
            }
        }

        AiStrategy::Air => {
            add(UnitType::Fighter, ATTRIB_ATTACK);
            add(UnitType::Fighter, ATTRIB_RANGE);

            add(UnitType::Bomber, ATTRIB_ATTACK);

            if !mode {
                add(UnitType::Fighter, ATTRIB_ROUNDS);
                add(UnitType::Fighter, ATTRIB_HITS);
                add(UnitType::Fighter, ATTRIB_ARMOR);

                add(UnitType::Awac, ATTRIB_SCAN);

                add(UnitType::Bomber, ATTRIB_ROUNDS);
                add(UnitType::Bomber, ATTRIB_HITS);
                add(UnitType::Bomber, ATTRIB_ARMOR);
            }
        }

        AiStrategy::Sea => {
            add(UnitType::Gunboat, ATTRIB_ATTACK);
            add(UnitType::Gunboat, ATTRIB_ARMOR);
            add(UnitType::Gunboat, ATTRIB_HITS);

            add(UnitType::MissileCruiser, ATTRIB_RANGE);

            if !mode {
                add(UnitType::Submarine, ATTRIB_ATTACK);
                add(UnitType::Submarine, ATTRIB_SCAN);

                add(UnitType::Gunboat, ATTRIB_ROUNDS);

                add(UnitType::MissileCruiser, ATTRIB_ATTACK);

                add(UnitType::Escort, ATTRIB_ATTACK);
                add(UnitType::Escort, ATTRIB_ROUNDS);
                add(UnitType::Escort, ATTRIB_RANGE);
                add(UnitType::Escort, ATTRIB_SPEED);
                add(UnitType::Escort, ATTRIB_SCAN);

                add(UnitType::Corvette, ATTRIB_ATTACK);
                add(UnitType::Corvette, ATTRIB_ROUNDS);
                add(UnitType::Corvette, ATTRIB_SPEED);
                add(UnitType::Corvette, ATTRIB_SCAN);
            }
        }

        AiStrategy::ScoutHorde => {
            add(UnitType::Scout, ATTRIB_ATTACK);
            add(UnitType::Scout, ATTRIB_ARMOR);
            add(UnitType::Scout, ATTRIB_HITS);
            add(UnitType::Scout, ATTRIB_SPEED);
        }

        AiStrategy::TankHorde => {
            add(UnitType::Scout, ATTRIB_SPEED);

            add(UnitType::Tank, ATTRIB_ATTACK);
            add(UnitType::Tank, ATTRIB_ROUNDS);
            add(UnitType::Tank, ATTRIB_HITS);
            add(UnitType::Tank, ATTRIB_ARMOR);
            add(UnitType::Tank, ATTRIB_SPEED);

            if !mode {
                add(UnitType::Tank, ATTRIB_RANGE);
            }
        }

        AiStrategy::FastAttack => {
            add(UnitType::Scout, ATTRIB_SCAN);

            add(UnitType::AssaultGun, ATTRIB_ATTACK);
            add(UnitType::AssaultGun, ATTRIB_ROUNDS);
            add(UnitType::AssaultGun, ATTRIB_RANGE);

            if !mode {
                add(UnitType::AssaultGun, ATTRIB_SPEED);

                add(UnitType::Scout, ATTRIB_ATTACK);
                add(UnitType::Scout, ATTRIB_SPEED);

                add(UnitType::MobileAntiAir, ATTRIB_ATTACK);
                add(UnitType::MobileAntiAir, ATTRIB_ROUNDS);
                add(UnitType::MobileAntiAir, ATTRIB_RANGE);
                add(UnitType::MobileAntiAir, ATTRIB_SPEED);

                add(UnitType::Bomber, ATTRIB_ATTACK);

                add(UnitType::Escort, ATTRIB_ATTACK);
                add(UnitType::Escort, ATTRIB_ROUNDS);
                add(UnitType::Escort, ATTRIB_RANGE);
                add(UnitType::Escort, ATTRIB_SPEED);
                add(UnitType::Escort, ATTRIB_SCAN);

                add(UnitType::Corvette, ATTRIB_RANGE);
                add(UnitType::Corvette, ATTRIB_ROUNDS);
                add(UnitType::Corvette, ATTRIB_ATTACK);
                add(UnitType::Corvette, ATTRIB_SPEED);
                add(UnitType::Corvette, ATTRIB_SCAN);
            }
        }

        AiStrategy::CombinedArms => {
            add(UnitType::MissileCrawler, ATTRIB_RANGE);

            add(UnitType::Tank, ATTRIB_ATTACK);
            add(UnitType::Tank, ATTRIB_ARMOR);
            add(UnitType::Tank, ATTRIB_HITS);

            if !mode {
                add(UnitType::Scanner, ATTRIB_SCAN);
                add(UnitType::Scanner, ATTRIB_SPEED);

                add(UnitType::MissileCrawler, ATTRIB_ATTACK);
                add(UnitType::MissileCrawler, ATTRIB_SPEED);

                add(UnitType::Tank, ATTRIB_ROUNDS);
                add(UnitType::Tank, ATTRIB_SPEED);
            }
        }

        AiStrategy::Espionage => {
            add(UnitType::Infiltrator, ATTRIB_SCAN);
            add(UnitType::Infiltrator, ATTRIB_SPEED);

            add(UnitType::MissileCrawler, ATTRIB_RANGE);

            if !mode {
                add(UnitType::Submarine, ATTRIB_ATTACK);
                add(UnitType::Submarine, ATTRIB_SCAN);

                add(UnitType::Scanner, ATTRIB_SCAN);

                add(UnitType::Awac, ATTRIB_SCAN);

                add(UnitType::MissileCruiser, ATTRIB_RANGE);

                add(UnitType::ArmouredPersonnelCarrier, ATTRIB_SPEED);
            }
        }

        AiStrategy::Random => {}
    }
}

/// `AiPlayer::ChooseGenericBuildOrders` (`aiplayer.cpp:1969`) — the fallback
/// order list shared by every strategy.
pub(crate) fn choose_generic_build_orders(
    player: &AiPlayer,
    world: &crate::game::GameState,
) -> Vec<BuildOrder> {
    let mut result = Vec::new();

    let mut add = |unit_type: UnitType, attribute: u8| {
        add_build_order(&mut result, unit_type, attribute);
    };

    add(UnitType::MissileLauncher, ATTRIB_RANGE);
    add(UnitType::MissileLauncher, ATTRIB_ATTACK);
    add(UnitType::MissileLauncher, ATTRIB_ROUNDS);

    add(UnitType::Radar, ATTRIB_SCAN);

    add(UnitType::GunTurret, ATTRIB_ATTACK);
    add(UnitType::GunTurret, ATTRIB_ROUNDS);
    add(UnitType::GunTurret, ATTRIB_ARMOR);
    add(UnitType::GunTurret, ATTRIB_HITS);
    add(UnitType::GunTurret, ATTRIB_RANGE);

    add(UnitType::AntiAir, ATTRIB_ROUNDS);
    add(UnitType::AntiAir, ATTRIB_RANGE);
    add(UnitType::AntiAir, ATTRIB_ATTACK);

    add(UnitType::MissileCrawler, ATTRIB_RANGE);
    add(UnitType::MissileCrawler, ATTRIB_ATTACK);
    add(UnitType::MissileCrawler, ATTRIB_ROUNDS);

    add(UnitType::Scanner, ATTRIB_SCAN);

    add(UnitType::MissileCruiser, ATTRIB_RANGE);
    add(UnitType::MissileCruiser, ATTRIB_ATTACK);
    add(UnitType::MissileCruiser, ATTRIB_ROUNDS);

    add(UnitType::Escort, ATTRIB_SCAN);
    add(UnitType::Escort, ATTRIB_ATTACK);
    add(UnitType::Escort, ATTRIB_ROUNDS);
    add(UnitType::Escort, ATTRIB_RANGE);

    add(UnitType::Fighter, ATTRIB_ATTACK);
    add(UnitType::Fighter, ATTRIB_ROUNDS);
    add(UnitType::Fighter, ATTRIB_RANGE);
    add(UnitType::Fighter, ATTRIB_HITS);
    add(UnitType::Fighter, ATTRIB_ARMOR);

    add(UnitType::Bomber, ATTRIB_ATTACK);
    add(UnitType::Bomber, ATTRIB_ROUNDS);
    add(UnitType::Bomber, ATTRIB_HITS);
    add(UnitType::Bomber, ATTRIB_ARMOR);

    add(UnitType::Awac, ATTRIB_SCAN);

    add(UnitType::Gunboat, ATTRIB_ATTACK);
    add(UnitType::Gunboat, ATTRIB_ARMOR);
    add(UnitType::Gunboat, ATTRIB_RANGE);
    add(UnitType::Gunboat, ATTRIB_HITS);
    add(UnitType::Gunboat, ATTRIB_ROUNDS);

    add(UnitType::Submarine, ATTRIB_ATTACK);
    add(UnitType::Submarine, ATTRIB_SCAN);
    add(UnitType::Submarine, ATTRIB_ROUNDS);

    add(UnitType::Corvette, ATTRIB_ATTACK);
    add(UnitType::Corvette, ATTRIB_ROUNDS);
    add(UnitType::Corvette, ATTRIB_SCAN);
    add(UnitType::Corvette, ATTRIB_RANGE);

    add(UnitType::Scout, ATTRIB_SPEED);
    add(UnitType::Scout, ATTRIB_SCAN);

    add(UnitType::Tank, ATTRIB_ATTACK);
    add(UnitType::Tank, ATTRIB_ROUNDS);
    add(UnitType::Tank, ATTRIB_HITS);
    add(UnitType::Tank, ATTRIB_ARMOR);

    add(UnitType::AssaultGun, ATTRIB_ATTACK);
    add(UnitType::AssaultGun, ATTRIB_ROUNDS);
    add(UnitType::AssaultGun, ATTRIB_RANGE);
    add(UnitType::AssaultGun, ATTRIB_SPEED);

    add(UnitType::MobileAntiAir, ATTRIB_ATTACK);
    add(UnitType::MobileAntiAir, ATTRIB_ROUNDS);
    add(UnitType::MobileAntiAir, ATTRIB_RANGE);

    add(UnitType::Infiltrator, ATTRIB_SCAN);
    add(UnitType::Infiltrator, ATTRIB_SPEED);

    process_build_orders(player, world, &mut result);

    result
}

impl AiPlayer {
    /// `AiPlayer::ChooseStrategicBuildOrders` (`aiplayer.cpp:1700`).
    pub(crate) fn choose_strategic_build_orders(
        &self,
        world: &crate::game::GameState,
        mode: bool,
    ) -> Vec<BuildOrder> {
        choose_strategic_build_orders(self, world, mode)
    }

    /// `AiPlayer::ChooseGenericBuildOrders` (`aiplayer.cpp:1969`).
    pub(crate) fn choose_generic_build_orders(
        &self,
        world: &crate::game::GameState,
    ) -> Vec<BuildOrder> {
        choose_generic_build_orders(self, world)
    }
}
