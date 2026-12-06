//! Owner item 2.2(b): the AI closes its turn **in-core** at the `>120` retry
//! counter — the port of `AiPlayer::CheckEndTurn` (`aiplayer.cpp:2845-2848`).
//!
//! # Oracle
//!
//! `CheckEndTurn` increments `end_turn_retry_counter` while nothing is pending and,
//! past 120, calls `GameManager_RefreshOrders(player_team, true)` **inside the
//! tick** for turn-based play (`aiplayer.cpp:2845-2848`): the end-of-turn pass
//! (`Access_UpdateResourcesTotal` → `GameManager_OptimizeProduction` →
//! `Access_RenewAttackOrders`, `game_manager.cpp:838-891`) runs and sets
//! `finished_turn`. The counter is reset to 0 by any order processing
//! (`aiplayer.cpp:2882-2885`), so a close that happens only later — after several
//! further ticks — can be postponed indefinitely by the AI's own fresh orders.
//!
//! # Defect
//!
//! The port's `check_end_turn` returned `false` at `> 120` and left the close to the
//! application watcher (`max_app/local/clock.rs`). Between crossing 120 and that
//! close extra ticks ran; a reminder/order there re-armed the counter, extending the
//! AI turn — the owner's "a spent unit gets charges and attacks in the opponent's
//! turn" window.

use max_core::enums::{GameStateType, PlayMode, TeamClan, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use max_core::UnitId;

/// Turn-based match: RED is the active computer, GREEN the human whose turn follows.
fn ai_turn_world() -> GameUniverse {
    let mut universe = GameUniverse::default();
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_game_state(GameStateType::InGame);
    universe.set_player_team(TeamId::GREEN);
    universe.set_active_turn_team(TeamId::RED);
    universe.teams_mut()[TeamId::RED.0 as usize].team_type = TeamKind::Computer;
    universe.teams_mut()[TeamId::GREEN.0 as usize].team_type = TeamKind::Player;
    universe.team_units_table_mut()[TeamId::RED.0 as usize] =
        TeamUnits::with_clan(TeamClan::Random);
    universe.team_units_table_mut()[TeamId::GREEN.0 as usize] =
        TeamUnits::with_clan(TeamClan::Random);
    universe.ai_init();
    universe.ai_begin_turn(TeamId::RED);
    universe
}

fn spawn(universe: &mut GameUniverse, unit_type: UnitType, team: TeamId) -> UnitId {
    universe
        .spawn_unit(unit_type, team, Point::new(10, 10), 0)
        .expect("unit spawned")
}

/// `end_turn_retry_counter > 120` runs `GameManager_RefreshOrders` and sets
/// `finished_turn` on the **same** tick; the close grants no shots.
#[test]
fn end_turn_retry_counter_over_120_closes_the_ai_turn_in_the_same_tick() {
    let mut universe = ai_turn_world();
    let tank = spawn(&mut universe, UnitType::Tank, TeamId::RED);

    // A move that stopped mid-order: the end-of-turn pass
    // (`Access_RenewAttackOrders`, `access.cpp:1174-1193`) re-enters it at `INIT`.
    {
        let mut unit = universe.snapshot().unit(tank).expect("tank").clone();
        unit.orders = UnitOrder::Move;
        unit.state = UnitOrderState::ExecutingOrder;
        unit.speed = 4;
        unit.engine = 2;
        unit.shots = 0;
        unit.ammo = 0;
        universe.write_unit(tank, unit);
    }

    {
        let player = &mut universe.ai_mut().players[TeamId::RED.0 as usize];
        player.tasks_pending = false;
        player.end_turn_retry_counter = 121;
    }

    universe.tick();

    assert!(
        universe.snapshot().teams()[TeamId::RED.0 as usize].finished_turn,
        "the AI turn is closed inside the tick (finished_turn, game_manager.cpp:873)"
    );
    assert!(
        universe.snapshot().ai().players[TeamId::RED.0 as usize].end_turn_retry_counter > 120,
        "the counter stays past the threshold"
    );

    let unit = universe.snapshot().unit(tank).expect("tank").clone();
    assert_eq!(
        unit.state,
        UnitOrderState::Init,
        "Access_RenewAttackOrders ran in-core on the same tick"
    );
    assert_eq!(unit.shots, 0, "the end-of-turn close grants no shots");
    assert_eq!(unit.ammo, 0, "the end-of-turn close grants no ammo");
}
