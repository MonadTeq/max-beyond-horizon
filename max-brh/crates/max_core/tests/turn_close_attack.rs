//! `Access_AreTaskEventsPending` (`access.cpp:2270`): the turn close waits for the
//! attacks the closing team just gave.
//!
//! # Defect
//!
//! The port's predicate ported only the movement clauses of the oracle. An attack
//! order given on the last tick of an AI/driver turn therefore left its shot to the
//! **next** team's turn: the unit stood next to a stationary enemy engineer, the AI
//! closed the turn, and the shot (and the rest of the volley) went off one turn
//! later — the owner's "scouts wait a turn instead of attacking".
//!
//! The oracle's clause list opens with `ORDER_FIRE`/`ORDER_EXPLODE` and ends with the
//! delayed-reaction lists (`access.cpp:2273-2276`, `:2299-2303`); the port now waits
//! for `Fire`, for the scheduled reaction slot (`UnitsManager_Units[team]`) and for a
//! `MoveToAttack` that the next order pass would fire again
//! (`UnitsManager_PursueEnemy`, `units_manager.cpp:3516`).
//!
//! # Scenario
//!
//! A RED tank/scout is given the packet the AI gives — `ORDER_MOVE_TO_ATTACK`/
//! `ORDER_STATE_INIT` at a standing GREEN engineer inside weapon range — and the
//! team ends its turn immediately. The attack must resolve **in that turn**: while
//! `turn_close_pending` is true, before the delay is over, the engineer takes damage.

use max_core::enums::unit_flags::{MOBILE_LAND_UNIT, SELECTABLE};
use max_core::enums::{GameStateType, PlayMode, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;

/// Land, RED (the closing team) player, GREEN the passive target.
fn land_world() -> GameUniverse {
    let mut universe = GameUniverse::default();
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_player_team(TeamId::RED);
    universe.set_active_turn_team(TeamId::RED);
    universe.teams_mut()[TeamId::RED.0 as usize].team_type = TeamKind::Player;
    universe.teams_mut()[TeamId::GREEN.0 as usize].team_type = TeamKind::Player;
    universe.team_units_table_mut()[TeamId::RED.0 as usize] =
        TeamUnits::with_clan(max_core::enums::TeamClan::Random);
    universe.team_units_table_mut()[TeamId::GREEN.0 as usize] =
        TeamUnits::with_clan(max_core::enums::TeamClan::Random);
    universe.set_rng_seed(0x5EED_0A11);
    universe
}

fn spawn(
    universe: &mut GameUniverse,
    unit_type: UnitType,
    team: TeamId,
    cell: Point,
) -> max_core::UnitId {
    universe
        .spawn_unit(unit_type, team, cell, MOBILE_LAND_UNIT | SELECTABLE)
        .unwrap_or_else(|| panic!("spawn {unit_type:?}"))
}

/// Gives `unit` the packet `AiAttack_ProcessAttack` gives: `MOVE_TO_ATTACK`/`INIT`
/// with the enemy pinned and `move_to`/`fire_on` on its cell (`aiattack.cpp:330-419`).
fn order_attack(universe: &mut GameUniverse, unit: max_core::UnitId, target: Point) {
    let enemy = {
        let state = universe.snapshot();
        *state.units_at(target).first().expect("target on the cell")
    };
    let mut info = universe.snapshot().unit(unit).cloned().expect("attacker");
    info.enemy_unit = Some(enemy);
    universe.write_unit(unit, info);

    let mut data = universe.snapshot().order_data(unit);
    data.move_to = target;
    data.fire_on = target;
    universe.set_order_data(unit, data);
    universe.set_order(unit, UnitOrder::MoveToAttack, UnitOrderState::Init);
}

/// A standing enemy engineer in weapon range of a tank and of a scout is attacked in
/// the closing team's **own** turn.
#[test]
fn a_standing_engineer_in_range_is_attacked_in_the_same_turn() {
    for attacker_type in [UnitType::Tank, UnitType::Scout] {
        let mut universe = land_world();
        let attacker = spawn(
            &mut universe,
            attacker_type,
            TeamId::RED,
            Point::new(10, 10),
        );
        let engineer = spawn(
            &mut universe,
            UnitType::Engineer,
            TeamId::GREEN,
            Point::new(13, 10),
        );
        // Both units see each other: the tank scans 4, the scout 9, the engineer is 3
        // cells east (`Access_UpdateVisibilityStatus`).
        universe.update_visibility_status(false);

        let hits_before = universe
            .snapshot()
            .unit(engineer)
            .map(|unit| unit.hits)
            .expect("engineer alive");
        assert!(hits_before > 0);
        assert!(
            universe
                .snapshot()
                .unit(engineer)
                .is_some_and(|unit| unit.is_visible_to_team(TeamId::RED)),
            "{attacker_type:?}: the engineer must be spotted"
        );

        order_attack(&mut universe, attacker, Point::new(13, 10));

        // End the turn immediately: the order is still in `INIT` (no path yet), which is
        // exactly the state the scripted driver leaves behind when it closes its turn.
        universe.end_local_turn(TeamId::RED);
        assert!(
            universe.turn_close_pending(),
            "{attacker_type:?}: the turn close must wait for the attack"
        );

        let mut ticks = 0;
        while universe.turn_close_pending() {
            universe.tick();
            ticks += 1;
            assert!(
                ticks < 400,
                "{attacker_type:?}: the turn close did not settle in 400 ticks"
            );
        }

        // The machine has not advanced to the next team: the shot resolved in RED's own
        // turn, not on GREEN's first tick.
        assert_eq!(
            universe.snapshot().active_turn_team(),
            TeamId::RED,
            "{attacker_type:?}: the next team must not have started"
        );

        let hits_after = universe.snapshot().unit(engineer).map(|unit| unit.hits);
        assert!(
            hits_after.map(|hits| hits < hits_before).unwrap_or(true),
            "{attacker_type:?}: a standing engineer in range must be hit in the same \
             turn (before {hits_before}, after {hits_after:?}, {ticks} ticks)"
        );
    }
}
