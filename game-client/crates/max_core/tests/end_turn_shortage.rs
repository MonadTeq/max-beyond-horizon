//! End Turn and a complex shortage — `GameManager_RefreshOrders`
//! (`game_manager.cpp:838-891`).
//!
//! A negative balance of any resource in a team's complex at the end of its turn
//! **interrupts** the transfer (`game_manager.cpp:854-856`):
//!
//! ```cpp
//! Access_UpdateResourcesTotal(it->Get());
//! if (!GameManager_OptimizeProduction(team, it->Get(), is_player, true) && !check_production) {
//!     return false;                       // the turn is NOT transferred
//! }
//! ```
//!
//! The optimizer still runs for the failing complex — its factories are stopped and
//! the WARN is composed (`DrawResourceMessage`, `production_manager.cpp:792-804`) —
//! but `finished_turn` is not set, so the button stays released and the player keeps
//! the turn to reallocate. A repeated End Turn re-runs the pass on the balanced
//! complex and transfers the turn.
//!
//! The forced paths pass through a deficit exactly like the oracle's
//! `check_production = true`: the turn timer (`GameManager_RequestMenuExit` →
//! `RefreshOrders(team, true)`, `game_manager.cpp:5393-5413`) and the AI `> 120`
//! retry (`aiplayer.cpp:2845-2848`).

use max_core::enums::unit_flags::{MOBILE_LAND_UNIT, SELECTABLE};
use max_core::enums::{PlayMode, UnitOrder, UnitOrderState, UnitType};
use max_core::events::command_finished_turn;
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::{GameUniverse, LocalTurnClose};
use max_core::{TeamClan, UnitId};

const TANK_FLAGS: u32 = MOBILE_LAND_UNIT | SELECTABLE;

/// RED (human) vs GREEN (human) in a Turn Based local match, one tank each.
fn match_state() -> GameUniverse {
    let mut universe = GameUniverse::default();
    universe.set_network_game(false);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_turn_counter(1);

    for team in [TeamId::RED, TeamId::GREEN] {
        let index = team.0 as usize;
        universe.teams_mut()[index].team_type = TeamKind::Player;
        universe.team_units_table_mut()[index] = TeamUnits::with_clan(TeamClan::Random);
        universe.team_units_table_mut()[index].set_gold(150);
    }

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), TANK_FLAGS)
        .expect("red tank");
    universe
        .spawn_unit(
            UnitType::Tank,
            TeamId::GREEN,
            Point::new(60, 60),
            TANK_FLAGS,
        )
        .expect("green tank");

    universe
}

/// A mine switched on during RED's own turn, with no power producer in the complex:
/// `Access_UpdateResourcesTotal` credits `power = -1` at the end of the turn.
fn red_mine_without_power(universe: &mut GameUniverse) -> UnitId {
    let mine = universe
        .spawn_unit(UnitType::MiningStation, TeamId::RED, Point::new(20, 20), 0)
        .expect("mining station");
    // `DeployUnit` already puts a mine in `POWER_ON`; write it explicitly so the
    // deficit does not depend on the starting-order table.
    let _ = universe.set_order(mine, UnitOrder::PowerOn, UnitOrderState::Init);

    mine
}

fn complex_of(universe: &GameUniverse, unit: UnitId) -> max_core::team::ComplexId {
    universe
        .snapshot()
        .unit(unit)
        .and_then(|unit| unit.complex)
        .expect("the mine joins a complex")
}

/// A shortage on End Turn interrupts the transfer, stops the factories and shows
/// the WARN; a repeated End Turn passes.
#[test]
fn a_shortage_interrupts_the_end_turn_and_the_repeat_passes() {
    let mut universe = match_state();
    universe.begin_local_round();
    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::RED,
        "a round opens on slot 0"
    );

    let mine = red_mine_without_power(&mut universe);
    let complex = complex_of(&universe, mine);

    let close = universe.end_local_turn_with(TeamId::RED, false, false);

    let LocalTurnClose::Interrupted { message } = close else {
        panic!("the shortage must interrupt the turn transfer: {close:?}");
    };

    let message = message.expect("the optimizer's WARN (`DrawResourceMessage`)");
    assert!(
        message.contains("Adjustments made:"),
        "the oracle's message prefix: {message}"
    );
    assert!(
        message.contains("power"),
        "the deficit is power: the mine consumes 1 with no producer: {message}"
    );

    // The turn is not transferred: `finished_turn` stays unset (the End Turn button
    // is released by `end_turn_turn_passed`), the round did not advance.
    assert!(
        !universe
            .snapshot()
            .team(TeamId::RED)
            .expect("red")
            .finished_turn,
        "an interrupted close must not set `finished_turn`"
    );
    assert_eq!(universe.snapshot().active_turn_team(), TeamId::RED);
    assert_eq!(universe.snapshot().turn_counter(), 1);

    // The factories stopped: `OptimizeMiningIndustry` switched the unpowered mine
    // off. The new order is in `ORDER_STATE_INIT`, so the complex cache still sees
    // the prior `POWER_ON` until the next order pass (the oracle has no such
    // latency; the port's `cargo_get_net_production_for_total` models it).
    assert_eq!(
        universe.snapshot().unit(mine).expect("mine").orders,
        UnitOrder::PowerOff,
        "the unpowered mine is stopped"
    );

    // The frames the player takes to reallocate: the shutdown order executes, so
    // the end-of-turn recomputation no longer credits the mine's consumption.
    universe.tick();
    assert_eq!(
        universe.snapshot().unit(mine).expect("mine").state,
        UnitOrderState::ExecutingOrder,
        "the shutdown order has executed"
    );

    // The repeated End Turn re-runs the pass on the balanced complex and passes.
    let repeat = universe.end_local_turn_with(TeamId::RED, false, false);
    assert!(repeat.is_closed(), "the repeat passes: {repeat:?}");
    let balanced = universe
        .snapshot()
        .complex(TeamId::RED, complex.0 as u16)
        .expect("complex")
        .to_owned();
    assert!(
        !balanced.has_deficit(),
        "the close recomputes the complex without the stopped mine: {balanced:?}"
    );
    assert!(
        universe
            .snapshot()
            .team(TeamId::RED)
            .expect("red")
            .finished_turn
    );
    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::GREEN,
        "the round continues with the next slot"
    );
}

/// The forced close (`check_production = true`) — the turn timer and the AI retry —
/// passes through a deficit: the optimizer still stops the factory, the turn is
/// transferred.
#[test]
fn a_forced_end_turn_passes_through_a_shortage() {
    let mut universe = match_state();
    universe.begin_local_round();
    let mine = red_mine_without_power(&mut universe);

    let close = universe.end_local_turn_with(TeamId::RED, false, true);

    assert!(close.is_closed(), "the forced close passes: {close:?}");
    assert!(
        universe
            .snapshot()
            .team(TeamId::RED)
            .expect("red")
            .finished_turn
    );
    assert_eq!(
        universe.snapshot().unit(mine).expect("mine").orders,
        UnitOrder::PowerOff,
        "the end-of-turn optimizer still stops the unpowered mine"
    );
    assert_eq!(universe.snapshot().active_turn_team(), TeamId::GREEN);
}

/// A received packet 06 is the closing peer's decision and is accepted
/// unconditionally — the oracle's `Remote_ReceiveNetPacket_06` (`remote.cpp:1947`)
/// only sets `finished_turn`; the shortage gate lives in the closing peer's close.
#[test]
fn a_received_finished_turn_is_not_gated_by_a_shortage() {
    let mut universe = match_state();
    universe.begin_local_round();
    let mine = red_mine_without_power(&mut universe);

    universe.apply_now(command_finished_turn(TeamId::RED));

    assert!(
        universe
            .snapshot()
            .team(TeamId::RED)
            .expect("red")
            .finished_turn,
        "a peer's 06 closes the turn"
    );
    assert_eq!(
        universe.snapshot().unit(mine).expect("mine").orders,
        UnitOrder::PowerOff,
        "the end-of-turn optimizer runs on the receiving peer too"
    );
}
