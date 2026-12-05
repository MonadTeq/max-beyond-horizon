//! Turn order of a local match, the turn-close drain and the frozen foreign teams.
//!
//! Oracle:
//!
//! * `GameManager_TeamTurnTurnBased` starts its loop at `PLAYER_TEAM_RED`
//!   (`game_manager.cpp:451-458`) and `PLAYER_TEAM_RED = 0` (`enums.hpp:155`), so
//!   **slot 0 (RED) always opens a round**; a loaded match is the only entry that
//!   resumes at `GameManager_ActiveTurnTeam` (`:458`, `saveload.cpp:905-910`). The
//!   loop increments the slot (`for (team = RED; team < MAX - 1; ++team)`), so a
//!   Turn Based round visits `RED -> GREEN -> BLUE -> GRAY -> RED`;
//! * a closed team turn waits for `while (Access_AreTaskEventsPending())
//!   GameManager_ProgressTurn();` (`game_manager.cpp:488-490`, `:549-558`);
//! * in Turn Based only the acting team's orders run: a foreign team's units
//!   keep their orders until their own turn (`UnitsManager_ProcessOrders` is
//!   entered by that team's turn; the oracle's predicate is the boundary of the
//!   turn that just ended).
//!
//! # Owner's defect (2026-12-04, second report)
//!
//! A GREEN unit walked during RED's turn. The turn-close predicate had been made
//! global (`68427f6e`) reading the oracle's `Access_AreTaskEventsPending` scope as
//! "every team's tasks hold the boundary". Since that drain keeps the ordinary
//! order pass running, a foreign team's pending route / construction work was
//! executed inside the closing team's turn. The oracle's Turn Based invariant is
//! the opposite: the tasks of a team are its **own** turn's work (they were
//! executed when that team's turn closed), so the boundary of the closing team
//! waits only for that team, and every other team is frozen until its own turn.

use max_core::enums::unit_flags::{MOBILE_LAND_UNIT, SELECTABLE};
use max_core::enums::{PlayMode, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use max_core::{TeamClan, UnitId};

const TANK_FLAGS: u32 = MOBILE_LAND_UNIT | SELECTABLE;

fn player_teams(universe: &mut GameUniverse, teams: &[TeamId]) {
    universe.set_network_game(false);
    universe.set_play_mode(PlayMode::TurnBased);
    // `start_local_game` opens a match at turn 1 (`set_turn_counter(1)`); the raw
    // universe starts at 0.
    universe.set_turn_counter(1);

    for team in teams {
        let index = team.0 as usize;
        universe.teams_mut()[index].team_type = TeamKind::Player;
        universe.team_units_table_mut()[index] = TeamUnits::with_clan(TeamClan::Random);
        universe.team_units_table_mut()[index].set_gold(150);
    }
}

fn match_state() -> GameUniverse {
    let mut state = GameUniverse::default();
    player_teams(&mut state, &[TeamId::RED, TeamId::GREEN]);

    state
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), TANK_FLAGS)
        .expect("red tank");
    state
        .spawn_unit(
            UnitType::Tank,
            TeamId::GREEN,
            Point::new(60, 60),
            TANK_FLAGS,
        )
        .expect("green tank");

    state
}

fn four_team_state() -> GameUniverse {
    let mut state = GameUniverse::default();
    player_teams(
        &mut state,
        &[TeamId::RED, TeamId::GREEN, TeamId::BLUE, TeamId::GRAY],
    );

    // One unit per team, far apart: the round has to be closable without combat.
    for (team, cell) in [
        (TeamId::RED, Point::new(10, 10)),
        (TeamId::GREEN, Point::new(60, 10)),
        (TeamId::BLUE, Point::new(10, 60)),
        (TeamId::GRAY, Point::new(60, 60)),
    ] {
        state
            .spawn_unit(UnitType::Tank, team, cell, TANK_FLAGS)
            .expect("team tank");
    }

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

    // The tape is prepared in GREEN's own turn
    // (`ProcessOrderBuild`/INIT -> `StartBuilding` ->
    // `ORDER_AWAIT_TAPE_POSITIONING`); the test then hands the turn to RED with the
    // builder still on the tape — the stale state of the owner's live repro.
    universe.set_active_turn_team(TeamId::GREEN);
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

/// The Turn Based cycle is `RED(0) -> GREEN(1) -> BLUE(2) -> GRAY(3) -> RED(0)`:
/// `GameManager_TeamTurnTurnBased` walks the slots in ascending order
/// (`game_manager.cpp:458-459`), so after RED always GREEN, never BLUE and never
/// RED again inside the same round. Pinned over twelve turns (three rounds).
#[test]
fn the_round_visits_the_slots_in_oracle_order_for_twelve_turns() {
    let mut universe = four_team_state();
    universe.begin_local_round();

    let mut visited = Vec::new();

    for turn in 0..12 {
        let active = universe.snapshot().active_turn_team();
        visited.push(active.0);
        assert_eq!(
            universe.snapshot().turn_counter(),
            1 + turn / 4,
            "turn_counter advances once per full round"
        );
        assert!(
            !universe.end_local_turn(active),
            "the match must not end inside the order test"
        );
    }

    assert_eq!(
        visited,
        [0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3],
        "the oracle loop visits READ -> GREEN -> BLUE -> GRAY and opens every round with RED"
    );
}

/// The reported defect: a foreign team's pending move order must not walk during the
/// active team's turn. The order is GREEN's own turn work; RED's tick pass freezes it.
#[test]
fn a_foreign_move_order_is_frozen_during_the_active_turn() {
    let mut universe = match_state();
    universe.begin_local_round();
    assert_eq!(universe.snapshot().active_turn_team(), TeamId::RED);

    let green = {
        let state = universe.snapshot();
        state
            .unit_ids_in_order()
            .into_iter()
            .find(|id| {
                state
                    .unit(*id)
                    .is_some_and(|unit| unit.team == TeamId::GREEN)
            })
            .expect("green tank")
    };
    let start = universe.snapshot().unit(green).expect("green").grid;
    assert_eq!(start, Point::new(60, 60));

    // The packet a map click / the AI gives: `ORDER_MOVE`/`INIT`, no path yet.
    universe.set_order_data(
        green,
        max_core::game::OrderData {
            move_to: Point::new(start.x + 4, start.y),
            fire_on: Point::ZERO,
        },
    );
    universe.set_order(green, UnitOrder::Move, UnitOrderState::Init);

    // RED's whole turn: many ticks, far more than the 15-tick budget of one cell.
    for _ in 0..120 {
        universe.tick();
    }

    let unit = universe.snapshot().unit(green).expect("green").grid;
    assert_eq!(
        unit, start,
        "a foreign team's move order must not be executed during RED's turn"
    );

    // RED's close does not wait for the foreign task either.
    assert!(!universe.end_local_turn(TeamId::RED));
    assert!(
        !universe.turn_close_pending(),
        "a foreign team's pending order must not hold RED's turn boundary"
    );
    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::GREEN,
        "the round continues with the next slot immediately"
    );

    // GREEN's own turn: the same order walks.
    for _ in 0..120 {
        universe.tick();
    }

    let unit = universe.snapshot().unit(green).expect("green").grid;
    assert_ne!(
        unit, start,
        "the order belongs to GREEN's turn and must execute there"
    );
}

/// A foreign constructor that is still preparing its construction site
/// (`ORDER_AWAIT_TAPE_POSITIONING`) neither holds RED's turn boundary nor works
/// during RED's turn: the site is GREEN's own turn work
/// (`Access_AreTaskEventsPending` is the predicate of the team whose turn closes).
#[test]
fn a_foreign_site_being_prepared_neither_holds_nor_runs_in_the_foreign_turn() {
    let mut universe = match_state();
    let builder = green_constructor_preparing_site(&mut universe);

    let unit = universe.snapshot().unit(builder).expect("builder alive");
    assert_eq!(
        unit.orders,
        UnitOrder::AwaitTapePositioning,
        "the green constructor stands in its tape"
    );
    let tape_cell = unit.grid;

    universe.begin_local_round();
    assert_eq!(universe.snapshot().active_turn_team(), TeamId::RED);

    // RED's turn: the green site work is frozen.
    for _ in 0..60 {
        universe.tick();
    }

    let unit = universe.snapshot().unit(builder).expect("builder alive");
    assert_eq!(
        unit.orders,
        UnitOrder::AwaitTapePositioning,
        "a foreign constructor must not work on its site during RED's turn"
    );
    assert_eq!(
        unit.grid, tape_cell,
        "and must not move towards the site either"
    );

    // RED closes: the foreign site does not hold the boundary.
    universe.end_local_turn(TeamId::RED);
    assert!(
        !universe.turn_close_pending(),
        "a foreign task must not hold the turn boundary"
    );
    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::GREEN,
        "GREEN's turn starts right after RED closed"
    );

    // GREEN's own turn: the site work runs there.
    let mut ticks = 0;
    while universe
        .snapshot()
        .unit(builder)
        .is_some_and(|unit| unit.orders == UnitOrder::AwaitTapePositioning)
    {
        universe.tick();
        ticks += 1;
        assert!(ticks < 4000, "the site work must finish, not hang");
    }

    let unit = universe.snapshot().unit(builder).expect("builder alive");
    assert_ne!(
        unit.orders,
        UnitOrder::AwaitTapePositioning,
        "the constructor left the tape in its own turn"
    );
}
