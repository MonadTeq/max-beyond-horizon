//! Unit tests of the pre-deployment purchases (`ai/supplies.rs`).

use super::*;
use crate::deploy::{TeamSupply, DEFAULT_MISSION_LOADOUT};
use crate::enums::{AiStrategy, Opponent, Surface, UnitType, VictoryType};
use crate::geo::Point;
use crate::team::{TeamId, TeamKind, TeamUnits};

fn world_with_ai(team: TeamId) -> GameState {
    let mut state = GameState::new();

    state.teams[team.0 as usize].team_type = TeamKind::Computer;
    state.teams[team.0 as usize].team_clan = TeamClan::Musashi;
    state.team_units[team.0 as usize] = TeamUnits::with_clan(TeamClan::Musashi);
    state.ai.settings.opponent = Opponent::Average as u8;

    state
}

fn player(strategy: AiStrategy) -> AiPlayer {
    let mut player = AiPlayer::new(TeamId::RED);
    player.strategy = strategy;
    player
}

fn types(supplies: &AiMissionSupplies) -> Vec<UnitType> {
    supplies.units.iter().map(|unit| unit.unit_type).collect()
}

/// `TeamMissionSupplies::units` starts with the free mission loadout and the
/// strategy's list is appended (`aiplayer.cpp:1320-1345`).
#[test]
fn the_roll_appends_the_strategy_list_to_the_mission_loadout() {
    let mut world = world_with_ai(TeamId::RED);
    let mut player = player(AiStrategy::TankHorde);

    let supplies = player.roll_team_mission_supplies(&mut world, TeamClan::Musashi, 150);

    let list = types(&supplies);
    assert_eq!(
        &list[..DEFAULT_MISSION_LOADOUT.len()],
        &[
            UnitType::Constructor,
            UnitType::Engineer,
            UnitType::Surveyor
        ],
        "the free SC_L0001 loadout is landed first"
    );
    assert_eq!(list[3], UnitType::Scanner, "TANK_HORDE: scanner first");
    assert!(list.contains(&UnitType::Tank), "TANK_HORDE buys tanks");
    assert!(
        supplies.units.len() > DEFAULT_MISSION_LOADOUT.len(),
        "the deposit bought units: {:?}",
        list
    );
}

/// `AddUnitToTeamMissionSupplies` charges `build_cost + cargo / 5`
/// (`aiplayer.cpp:1262-1272`) and the roll never overspends the deposit.
#[test]
fn the_purchases_never_overspend_the_deposit() {
    let start_gold = 150;

    for strategy in [
        AiStrategy::Defensive,
        AiStrategy::Missiles,
        AiStrategy::Air,
        AiStrategy::Sea,
        AiStrategy::ScoutHorde,
        AiStrategy::TankHorde,
        AiStrategy::FastAttack,
        AiStrategy::CombinedArms,
        AiStrategy::Espionage,
    ] {
        let mut world = world_with_ai(TeamId::RED);
        let mut player = player(strategy);
        let supplies = player.roll_team_mission_supplies(&mut world, TeamClan::Musashi, start_gold);
        let spent = start_gold - supplies.team_gold;

        assert!(
            supplies.team_gold <= start_gold,
            "{strategy:?} overspent the deposit: {start_gold} -> {}",
            supplies.team_gold
        );

        // Independent ledger: bare build cost plus the cargo rate of every item.
        let mut ledger = 0i32;
        for supply in supplies.units.iter().skip(DEFAULT_MISSION_LOADOUT.len()) {
            let cost = normal_rate_build_cost(&world, TeamId::RED, supply.unit_type);
            ledger += cost + i32::from(supply.cargo) / SUPPLY_CARGO_COST_DIVISOR;
        }
        // Upgrades are bought after the units: whatever the ledger misses went into
        // `stats_gold_spent_on_upgrades`.
        let upgrades = world.teams[TeamId::RED.0 as usize].stats_gold_spent_on_upgrades as i32;
        assert_eq!(
            ledger + upgrades,
            spent as i32,
            "{strategy:?}: units {ledger} + upgrades {upgrades} != spent {spent}"
        );
    }
}

/// The deposit is a separate wallet: the match treasury still starts at zero and
/// the spend lands in `stats_gold_spent_on_upgrades` (the `CargoMenu` ledger,
/// `cargomenu.cpp:430-459`).
#[test]
fn upgrades_are_paid_from_the_deposit_not_the_treasury() {
    let mut world = world_with_ai(TeamId::RED);
    world.team_units[TeamId::RED.0 as usize].set_gold(0);

    let mut player = player(AiStrategy::TankHorde);
    let supplies = player.roll_team_mission_supplies(&mut world, TeamClan::Musashi, 500);

    assert!(
        world.teams[TeamId::RED.0 as usize].stats_gold_spent_on_upgrades > 0,
        "the roll must buy at least one upgrade"
    );
    assert_eq!(
        world.team_units[TeamId::RED.0 as usize].gold,
        0,
        "the match treasury is not the mobilization wallet"
    );
    assert!(
        supplies.team_gold < 500,
        "the unspent remainder is the burnable deposit: {}",
        supplies.team_gold
    );
}

/// A zero deposit buys nothing: the loadout is the free mission list.
#[test]
fn a_zero_deposit_keeps_the_free_loadout() {
    let mut world = world_with_ai(TeamId::RED);
    let mut player = player(AiStrategy::TankHorde);

    let supplies = player.roll_team_mission_supplies(&mut world, TeamClan::Musashi, 0);

    assert_eq!(supplies.units, DEFAULT_MISSION_LOADOUT.to_vec());
    assert_eq!(supplies.team_gold, 0);
}

/// `TEAM_CLAN_AXIS_INC` fields no engineers (`if (clan != TEAM_CLAN_AXIS_INC)`,
/// `aiplayer.cpp:1334-1349`).
#[test]
fn the_axis_clan_skips_the_support_units() {
    let mut world = world_with_ai(TeamId::RED);
    let mut axis = player(AiStrategy::Defensive);
    let axis_supplies = axis.roll_team_mission_supplies(&mut world, TeamClan::AxisInc, 150);

    let mut world = world_with_ai(TeamId::RED);
    let mut knights = player(AiStrategy::Defensive);
    let knights_supplies =
        knights.roll_team_mission_supplies(&mut world, TeamClan::SevenKnights, 150);

    // The free `SC_L0001` loadout already carries an engineer (and a constructor):
    // the clan branch only decides on the *purchased* support units.
    let bought = |supplies: &AiMissionSupplies| -> Vec<UnitType> {
        supplies
            .units
            .iter()
            .skip(DEFAULT_MISSION_LOADOUT.len())
            .map(|unit| unit.unit_type)
            .collect()
    };

    let axis_bought = bought(&axis_supplies);
    let knights_bought = bought(&knights_supplies);

    assert!(
        !axis_bought.contains(&UnitType::Engineer),
        "AXIS_INC buys no engineers: {axis_bought:?}"
    );
    assert!(
        knights_bought.contains(&UnitType::Engineer),
        "the other clans buy engineers: {knights_bought:?}"
    );
}

/// `GetVictoryConditionsFactor` (`aiplayer.cpp:1286-1303`): the surveyor and the
/// extra builders appear only in long duration matches.
#[test]
fn the_victory_factor_gates_surveyors_and_extra_builders() {
    let player = player(AiStrategy::Missiles);

    let mut short = world_with_ai(TeamId::RED);
    short.victory_type = VictoryType::Duration;
    short.victory_limit = 50;
    assert_eq!(player.victory_conditions_factor(&short), 0);

    let mut medium = world_with_ai(TeamId::RED);
    medium.victory_type = VictoryType::Duration;
    medium.victory_limit = 120;
    assert_eq!(player.victory_conditions_factor(&medium), 1);

    let mut long = world_with_ai(TeamId::RED);
    long.victory_type = VictoryType::Duration;
    long.victory_limit = 250;
    assert_eq!(player.victory_conditions_factor(&long), 2);

    let mut other = world_with_ai(TeamId::RED);
    other.victory_type = VictoryType::Score;
    assert_eq!(player.victory_conditions_factor(&other), 2);
}

/// The `while (AddUnitToTeamMissionSupplies(...))` loops stop at the loadout cap
/// (`units.GetCount() < 20`).
#[test]
fn the_roll_respects_the_loadout_cap() {
    let mut world = world_with_ai(TeamId::RED);
    let mut player = player(AiStrategy::TankHorde);

    // A huge deposit: the tank loop would run forever without the cap.
    let supplies = player.roll_team_mission_supplies(&mut world, TeamClan::Musashi, 100_000);

    assert!(
        supplies.units.len() <= MAX_MISSION_SUPPLY_UNITS,
        "the loadout cap is {MAX_MISSION_SUPPLY_UNITS}, got {}",
        supplies.units.len()
    );
}

/// `RollTeamMissionSupplies` is deterministic for the same seed and settings.
#[test]
fn the_roll_is_deterministic() {
    let mut first = world_with_ai(TeamId::RED);
    let mut second = world_with_ai(TeamId::RED);

    let first_result =
        player(AiStrategy::Air).roll_team_mission_supplies(&mut first, TeamClan::TheChosen, 200);
    let second_result =
        player(AiStrategy::Air).roll_team_mission_supplies(&mut second, TeamClan::TheChosen, 200);

    assert_eq!(first_result, second_result);
    assert_eq!(
        first.teams[TeamId::RED.0 as usize].stats_gold_spent_on_upgrades,
        second.teams[TeamId::RED.0 as usize].stats_gold_spent_on_upgrades
    );
}

/// The cargo rate of a purchased unit costs a fifth of a credit
/// (`supplies / 5 + build_cost`, `aiplayer.cpp:1271`).
#[test]
fn cargo_is_charged_at_a_fifth_of_a_credit() {
    let world = world_with_ai(TeamId::RED);
    let player = player(AiStrategy::TankHorde);

    let mut out = AiMissionSupplies {
        units: Vec::new(),
        team_gold: 100,
    };
    assert!(player.add_unit_to_team_mission_supplies(&world, UnitType::MineLayer, 16, &mut out));

    let cost = normal_rate_build_cost(&world, TeamId::RED, UnitType::MineLayer);
    assert_eq!(out.team_gold, 100 - (cost as u32 + 16 / 5));
    assert_eq!(
        out.units,
        vec![TeamSupply {
            unit_type: UnitType::MineLayer,
            cargo: 16
        }]
    );

    // The cargo is clamped to what the deposit can carry after the build cost.
    let mut out = AiMissionSupplies {
        units: Vec::new(),
        team_gold: 100,
    };
    let _ = player.add_unit_to_team_mission_supplies(&world, UnitType::MineLayer, 10_000, &mut out);
    assert_eq!(
        out.units[0].cargo,
        ((100 - cost) * SUPPLY_CARGO_COST_DIVISOR) as u16,
        "the deposit carries at most build_cost + cargo / 5"
    );
    assert_eq!(out.team_gold, 0);
}

/// The roll reaches the landing: a computer slot lands the purchased list plus the
/// free loadout, and the deposit remainder is burned
/// (`deploy::deploy_starting_units_with`).
#[test]
fn a_computer_slot_lands_the_purchased_loadout() {
    let mut world = world_with_ai(TeamId::RED);
    for y in 0..crate::geo::MAP_HEIGHT {
        for x in 0..crate::geo::MAP_WIDTH {
            world.map.surface.set(x, y, Surface::LAND);
        }
    }
    world.ai.players[TeamId::RED.0 as usize].strategy = AiStrategy::TankHorde;
    world.ai.players[TeamId::RED.0 as usize].strategy_selected = true;
    world.team_units[TeamId::RED.0 as usize].set_gold(0);

    let deployment =
        crate::deploy::TeamDeployment::default_loadout(TeamId::RED, Point::new(40, 40), 150);

    let landed = crate::deploy::deploy_starting_units_with(&mut world, 20, &[deployment]);

    // The base itself: mine, generator, two slabs and the loadout with purchases.
    assert!(
        landed > crate::deploy::DEFAULT_MISSION_LOADOUT.len() + 4,
        "the computer slot must land more than the free loadout, got {landed}"
    );
    assert_eq!(
        world.team_units[TeamId::RED.0 as usize].gold,
        0,
        "the unspent deposit burns at landing"
    );
    assert!(
        world.teams[TeamId::RED.0 as usize].stats_gold_spent_on_upgrades > 0,
        "the upgrades were bought before the landing"
    );
}
