//! Turn order of a local match and the turn-close drain.
//!
//! Oracle:
//!
//! * `GameManager_TeamTurnTurnBased` starts its loop at `PLAYER_TEAM_RED`
//!   (`game_manager.cpp:451-458`) and `PLAYER_TEAM_RED = 0` (`enums.hpp:155`), so
//!   **slot 0 (RED) always opens a round**; a loaded match is the only entry that
//!   resumes at `GameManager_ActiveTurnTeam` (`:458`, `saveload.cpp:905-910`);
//! * a closed team turn waits for `while (Access_AreTaskEventsPending())
//!   GameManager_ProgressTurn();` (`game_manager.cpp:488-490`, `:549-558`), and the
//!   predicate walks **all five unit lists of every team** plus the delayed-attack
//!   targets (`access.cpp:2270-2315`).
//!
//! Regression of the owner's live defect on The Cooler ("GREEN moved before RED"):
//! a foreign constructor was still preparing its construction site
//! (`ORDER_AWAIT_TAPE_POSITIONING`) when the human closed his turn. The port's
//! team-filtered predicate dropped the oracle's tape/scaling/activation clauses, the
//! turn closed anyway and the green site work continued - by the global order pass -
//! during RED's turn.

use max_core::enums::unit_flags::{MOBILE_LAND_UNIT, SELECTABLE};
use max_core::enums::{PlayMode, UnitOrder, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use max_core::{TeamClan, UnitId};

const TANK_FLAGS: u32 = MOBILE_LAND_UNIT | SELECTABLE;

fn match_state() -> GameUniverse {
    let mut state = GameUniverse::default();
    state.set_network_game(false);
    state.set_play_mode(PlayMode::TurnBased);
    // `start_local_game` opens a match at turn 1 (`set_turn_counter(1)`); the raw
    // universe starts at 0.
    state.set_turn_counter(1);

    for team in [TeamId::RED, TeamId::GREEN] {
        let index = team.0 as usize;
        state.teams_mut()[index].team_type = TeamKind::Player;
        state.team_units_table_mut()[index] = TeamUnits::with_clan(TeamClan::Random);
        state.team_units_table_mut()[index].set_gold(150);
    }

    state
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), TANK_FLAGS)
        .expect("red tank");
    state
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(60, 60), TANK_FLAGS)
        .expect("green tank");

    state
}

fn green_constructor_preparing_site(universe: &mut GameUniverse) -> UnitId {
    let builder = universe
        .spawn_unit(UnitType::Constructor, TeamId::GREEN, Point::new(50, 50), 0)
        .expect("green constructor");
    universe.unit_mut(builder).expect("constructor").storage = 40;

    let mut manager = universe.production_manager(TeamId::GREEN);
    manager
        .enqueue(builder, UnitType::TrainingHall)
        .expect("constructor builds training halls");
    manager.commit(builder).expect("site found");
    drop(manager);

    // `ProcessOrderBuild`/INIT -> `StartBuilding` -> `ORDER_AWAIT_TAPE_POSITIONING`.
    universe.tick();

    builder
}

/// Round 1 of a fresh match belongs to slot 0 (RED), the team the oracle's loop
/// starts with.
#[test]
fn the_first_turn_of_a_local_match_is_slot_zero_red() {
    let mut universe = match_state();
    universe.begin_local_round();

    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::RED,
        "GameManager_TeamTurnTurnBased starts at PLAYER_TEAM_RED = slot 0"
    );
    assert_eq!(universe.snapshot().turn_counter(), 1);
    assert_eq!(universe.snapshot().player_team(), TeamId::RED);
    assert_eq!(
        universe.snapshot().upcoming_team(),
        Some(TeamId::GREEN),
        "the next step of the round is slot 1, not the other way around"
    );
}

/// Every round opens with slot 0 again: the counter advances once per full round and
/// the cursor is reset to RED, never to the team that closed it.
#[test]
fn every_round_opens_with_slot_zero() {
    let mut universe = match_state();
    universe.begin_local_round();
    assert_eq!(universe.snapshot().active_turn_team(), TeamId::RED);

    // RED closes; GREEN is next in the same round.
    universe.end_local_turn(TeamId::RED);
    assert_eq!(universe.snapshot().active_turn_team(), TeamId::GREEN);

    // GREEN closes: the round ends, the counter advances and the next round starts
    // with RED again.
    assert!(
        !universe.end_local_turn(TeamId::GREEN),
        "the match is not over"
    );
    assert_eq!(universe.snapshot().turn_counter(), 2);
    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::RED,
        "a new round always starts at slot 0"
    );
}

/// A foreign constructor that is still preparing its construction site holds the
/// turn boundary (`Access_AreTaskEventsPending` is not team-filtered): the team turn
/// does not advance while it works, so no green site work spills into the human's
/// turn.
#[test]
fn a_foreign_site_being_prepared_holds_the_turn_close() {
    let mut universe = match_state();
    let builder = green_constructor_preparing_site(&mut universe);

    let unit = universe.snapshot().unit(builder).expect("builder alive");
    assert_eq!(
        unit.orders,
        UnitOrder::AwaitTapePositioning,
        "the green constructor stands in its tape (owner's repro state)"
    );

    universe.begin_local_round();
    assert_eq!(universe.snapshot().active_turn_team(), TeamId::RED);

    universe.end_local_turn(TeamId::RED);
    assert!(
        universe.turn_close_pending(),
        "a foreign unit's tape positioning is a pending task event (access.cpp:2274)"
    );
    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::RED,
        "the machine must not advance into GREEN's turn while GREEN still works"
    );

    // The drain finishes the positioning, then the turn advances.
    let mut ticks = 0;
    while universe.turn_close_pending() {
        universe.tick();
        ticks += 1;
        assert!(ticks < 600, "the turn-close drain must finish, not hang");
    }

    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::GREEN,
        "after the drain the next team of the round starts"
    );
    let unit = universe.snapshot().unit(builder).expect("builder alive");
    assert_ne!(
        unit.orders,
        UnitOrder::AwaitTapePositioning,
        "the builder left the tape-positioning state inside its own turn boundary"
    );
}
