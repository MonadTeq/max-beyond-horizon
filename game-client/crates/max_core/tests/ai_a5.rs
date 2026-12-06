//! Property rows: PR-E-002 (docs/qa/property-registry.md).
//! Phase A.5 integration tests: `BeginTurn` drives research topics and
//! purchased upgrades.
//!
//! Oracle: `aiplayer.cpp:2503-2525` — `ChooseUpgrade`, the purchase loop and
//! `DetermineResearchProjects` run inside `AiPlayer::BeginTurn`. The tests call
//! `ai_begin_turn` directly (no ticks): only the planning part of the turn is
//! under test.

use max_core::deploy::DEFAULT_START_GOLD;
use max_core::enums::{
    Opponent, ResearchTopic, Surface, TeamClan, UnitOrder, UnitOrderState, UnitType,
};
use max_core::geo::Point;
use max_core::map::Map;
use max_core::setup::TeamStart;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::unit_values::ATTRIB_ATTACK;
use max_core::universe::GameUniverse;

/// Land 24×24 in the top-left corner, water elsewhere.
fn small_land_map() -> Map {
    let mut map = Map::new();

    for y in 0..max_core::geo::MAP_HEIGHT {
        for x in 0..max_core::geo::MAP_WIDTH {
            let surface = if x < 24 && y < 24 {
                Surface::LAND
            } else {
                Surface::WATER
            };
            map.surface.set(x, y, surface);
        }
    }

    map
}

fn computer_state() -> GameUniverse {
    let mut state = GameUniverse::with_setup(
        small_land_map(),
        [
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    state.teams_mut()[TeamId::RED.0 as usize].team_type = TeamKind::Computer;
    state.teams_mut()[TeamId::RED.0 as usize].team_clan = TeamClan::Musashi;
    state.team_units_table_mut()[TeamId::RED.0 as usize] = TeamUnits::with_clan(TeamClan::Musashi);
    state.ai_mut().settings.opponent = Opponent::Average as u8;
    state.ai_init();
    state.ai_mut().players[TeamId::RED.0 as usize].strategy =
        max_core::enums::AiStrategy::TankHorde;

    state
}

#[test]
fn begin_turn_moves_powered_research_centres_to_the_fastest_topic() {
    let mut state = computer_state();

    // The attack topic is the initial best; shots is five times faster.
    for topic in ResearchTopic::ALL.iter().copied() {
        state.teams_mut()[TeamId::RED.0 as usize].research_topics[topic as usize]
            .turns_to_complete = 12;
    }
    state.teams_mut()[TeamId::RED.0 as usize].research_topics[ResearchTopic::Shots as usize]
        .turns_to_complete = 1;

    let centre = state
        .spawn_unit(UnitType::ResearchCentre, TeamId::RED, Point::new(10, 10), 0)
        .expect("research centre");
    {
        let unit = state.unit_mut(centre).expect("centre");
        unit.orders = UnitOrder::PowerOn;
        unit.state = UnitOrderState::UnitReady;
        unit.research_topic = ResearchTopic::Speed;
    }

    state.ai_begin_turn(TeamId::RED);

    assert_eq!(
        state
            .snapshot()
            .unit(centre)
            .map(|unit| unit.research_topic),
        Some(ResearchTopic::Shots),
        "DetermineResearchProjects must reassign the powered centre"
    );

    let allocation = state.snapshot().research_allocation(TeamId::RED);
    assert_eq!(allocation[ResearchTopic::Shots as usize], 1);
    assert_eq!(allocation[ResearchTopic::Speed as usize], 0);
}

#[test]
fn begin_turn_buys_upgrades_for_types_under_construction() {
    let mut state = computer_state();
    state.team_units_table_mut()[TeamId::RED.0 as usize].set_gold(1000);

    // A builder constructing a tank keeps the tank orders in
    // `ProcessBuildOrders`, so `ChooseUpgrade` sees them.
    let constructor = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(10, 10), 0)
        .expect("constructor");
    {
        let unit = state.unit_mut(constructor).expect("constructor");
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::BuildInProgress;
        unit.build_list = vec![UnitType::Tank];
    }

    let index = TeamId::RED.0 as usize;
    let base_attack = state.snapshot().team_units()[index].base_values[UnitType::Tank as usize]
        .get_attribute(ATTRIB_ATTACK);

    state.ai_begin_turn(TeamId::RED);

    assert!(
        state.snapshot().teams()[index].stats_gold_spent_on_upgrades > 0,
        "BeginTurn must spend gold on upgrades"
    );
    assert!(
        state.snapshot().team_units()[index].gold < 1000,
        "the team treasury must be charged"
    );
    assert!(
        state.snapshot().team_units()[index].current_values[UnitType::Tank as usize]
            .get_attribute(ATTRIB_ATTACK)
            > base_attack,
        "the chosen tank attack upgrade must land in the current values"
    );
    // The pending order is kept on the player, as in C++.
    assert!(state.snapshot().ai().players[index].upgrade_cost > 0);
}

#[test]
fn begin_turn_without_gold_and_orders_changes_nothing() {
    let mut state = computer_state();
    state.team_units_table_mut()[TeamId::RED.0 as usize].set_gold(0);

    let index = TeamId::RED.0 as usize;
    let before = state.snapshot().team_units()[index].current_values;

    state.ai_begin_turn(TeamId::RED);

    assert_eq!(
        state.snapshot().team_units()[index].current_values,
        before,
        "no build orders and no gold: no purchased upgrades"
    );
    assert_eq!(
        state.snapshot().teams()[index].stats_gold_spent_on_upgrades,
        0
    );
}

/// Owner decision 2026-12-02: the starting deposit is spendable only in the
/// start phases (`CargoMenu`, `cargomenu.cpp:546-566`) and the unspent remainder
/// burns at landing — the Klei oracle copies it into `TeamUnits::gold`
/// (`game_manager.cpp:4983`), which is explicitly rejected. Therefore a landed
/// computer team starts with an empty treasury and `AiPlayer::BeginTurn`
/// (`aiplayer.cpp:2508-2522`) cannot buy upgrades until income is earned
/// (a gold refinery, `unitinfo.cpp:2918-2922`).
///
/// The AI's own start phase is `RollTeamMissionSupplies` (`aiplayer.cpp:1305`): it
/// spends the deposit **before** the landing (`deploy::deploy_starting_units_with`)
/// on the strategy's loadout and upgrades, so `stats_gold_spent_on_upgrades` is
/// already non-zero when the first turn starts — that is the mobilization ledger,
/// not an in-match purchase.
#[test]
fn begin_turn_cannot_spend_the_burned_starting_deposit() {
    let mut state = GameUniverse::with_setup(
        small_land_map(),
        [
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
            TeamKind::None,
        ],
    );
    let index = TeamId::RED.0 as usize;
    state.teams_mut()[index].team_type = TeamKind::Computer;
    state.teams_mut()[index].team_clan = TeamClan::Musashi;
    state.team_units_table_mut()[index] = TeamUnits::with_clan(TeamClan::Musashi);
    state.ai_mut().settings.opponent = Opponent::Average as u8;

    let landed = state.deploy_starting_units(
        DEFAULT_START_GOLD,
        20,
        &[TeamStart::new(TeamId::RED, Point::new(10, 10))],
    );
    assert!(landed > 0, "the default loadout must land");
    assert_eq!(
        state.snapshot().team_units()[index].gold,
        0,
        "the starting deposit is burned at landing, it is not match gold"
    );
    let spent_at_landing = state.snapshot().teams()[index].stats_gold_spent_on_upgrades;
    assert!(
        spent_at_landing > 0,
        "RollTeamMissionSupplies buys the strategy's upgrades from the deposit"
    );

    state.ai_init();
    state.ai_mut().players[index].strategy = max_core::enums::AiStrategy::TankHorde;

    // The AI would buy an upgrade for the type under construction if it had gold.
    let constructor = state
        .snapshot()
        .unit_ids_in_order()
        .into_iter()
        .find(|id| {
            state.snapshot().unit(*id).is_some_and(|unit| {
                unit.team == TeamId::RED && unit.unit_type == UnitType::Constructor
            })
        })
        .expect("the default loadout lands a Constructor");
    {
        let unit = state.unit_mut(constructor).expect("constructor");
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::BuildInProgress;
        unit.build_list = vec![UnitType::Tank];
    }

    state.ai_begin_turn(TeamId::RED);

    assert_eq!(
        state.snapshot().teams()[index].stats_gold_spent_on_upgrades,
        spent_at_landing,
        "no upgrade may be paid from the burned starting deposit"
    );
    assert_eq!(state.snapshot().team_units()[index].gold, 0);

    // Earned gold — the gold refinery adds `Cargo_GetGoldConsumptionRate` per
    // turn (`unitinfo.cpp:2918-2922`) — is spendable as before.
    state.team_units_table_mut()[index].set_gold(DEFAULT_START_GOLD);
    state.ai_begin_turn(TeamId::RED);

    assert!(
        state.snapshot().teams()[index].stats_gold_spent_on_upgrades > spent_at_landing,
        "upgrades must be paid from earned gold"
    );
    assert!(
        state.snapshot().team_units()[index].gold < DEFAULT_START_GOLD,
        "earned gold must be charged"
    );
}
