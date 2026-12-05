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
use max_core::input::{Command, Packet41MoveFinished};
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use max_core::UnitListKind;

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

/// A **foreign** team's missile sentry answers the closing team's mover with a
/// projectile: the close must still finish, and both volleys land in this turn.
///
/// # Defect
///
/// `order_pass_frozen` (the Turn Based law "only the acting team's orders run",
/// `44b7d8e5`) froze every foreign unit whose order was not `Fire`/`Explode`/
/// `Destroy` — including the projectile a foreign sentry spawns
/// (`combat::prepare_fire` → particle with `ORDER_MOVE`, `unitinfo.cpp:4788-4803`).
/// The frozen projectile never reached its cell, so the global particle gate of
/// `UnitsManager_PursueEnemy` (`units_manager.cpp:3566-3569`, port
/// `unit_order.rs`'s `pursue_enemy`) stayed closed for every attacker of the
/// closing team. The close, however, waits for exactly such an attacker
/// (`unit_attack_ready_to_fire`, `game.rs`), which cannot fire while the gate is
/// closed: `while (Access_AreTaskEventsPending())` (`game_manager.cpp:488-490`)
/// never ended — the owner's "on turn 24 the turns stopped passing".
///
/// The oracle has no per-team freeze: `UnitsManager_ProcessOrders` runs every list
/// (`units_manager.cpp:1860-1878`), so the projectile always lands and the gate
/// reopens. A projectile is an engine-driven combat object, not a team order, so
/// the port keeps it live for foreign teams as well.
#[test]
fn a_foreign_missile_sentry_does_not_hold_the_turn_close() {
    let mut universe = land_world();
    // GREEN closes the turn; RED is the foreign sentry that reacts to GREEN's mover.
    universe.set_active_turn_team(TeamId::GREEN);
    let sentry = spawn(
        &mut universe,
        UnitType::MissileCrawler,
        TeamId::RED,
        Point::new(5, 5),
    );
    let mover = spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(20, 5),
    );
    universe.set_order(sentry, UnitOrder::Sentry, UnitOrderState::ExecutingOrder);
    universe.update_visibility_status(false);

    // The mover arrives at distance 3: inside the missile crawler's range (10) and
    // inside RED's scan (4), so `UnitsManager_ShouldAttack` lets the sentry react.
    {
        let mut unit = universe.snapshot().unit(mover).expect("mover").clone();
        unit.grid = Point::new(8, 5);
        universe.write_unit(mover, unit);
    }
    universe.submit(Command::MoveFinished(Packet41MoveFinished::port_form(
        mover, true,
    )));

    // The reaction shot spawns the projectile; the missile is RED's, the turn is GREEN's.
    let mut ticks = 0;
    while universe
        .snapshot()
        .unit_list(UnitListKind::Particle)
        .is_empty()
    {
        universe.tick();
        ticks += 1;
        assert!(
            ticks < 120,
            "the missile sentry must answer the mover with a projectile"
        );
    }
    let particle = universe.snapshot().unit_list(UnitListKind::Particle)[0];
    assert_eq!(
        universe.snapshot().unit(particle).map(|unit| unit.team),
        Some(TeamId::RED),
        "the projectile belongs to the foreign team"
    );

    // A GREEN attacker that has arrived and is in range of a RED building.
    let attacker = spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(10, 10),
    );
    let target = spawn(
        &mut universe,
        UnitType::GoldRefinery,
        TeamId::RED,
        Point::new(13, 10),
    );
    universe.update_visibility_status(false);
    order_attack(&mut universe, attacker, Point::new(13, 10));

    let rounds = universe
        .snapshot()
        .unit(attacker)
        .expect("attacker")
        .base_values
        .get_attribute(max_core::unit_values::ATTRIB_ROUNDS);
    let damage = universe
        .snapshot()
        .unit(attacker)
        .expect("attacker")
        .base_values
        .get_attribute(max_core::unit_values::ATTRIB_ATTACK)
        - universe
            .snapshot()
            .unit(target)
            .expect("target")
            .base_values
            .get_attribute(max_core::unit_values::ATTRIB_ARMOR);
    let ammo_before = i32::from(universe.snapshot().unit(attacker).expect("attacker").ammo);
    let hits_before = i32::from(universe.snapshot().unit(target).expect("target").hits);
    let mover_hits_before = i32::from(universe.snapshot().unit(mover).expect("mover").hits);

    // Close GREEN's turn: the drain must wait for the volley — and finish.
    universe.end_local_turn(TeamId::GREEN);
    assert!(
        universe.turn_close_pending(),
        "the close must wait for the attacker that is ready to fire"
    );

    let mut ticks = 0;
    while universe.turn_close_pending() {
        universe.tick();
        ticks += 1;
        assert!(
            ticks < 2000,
            "the turn close did not converge in {ticks} passes (closing_turn_passes \
             {}, particles {:?})",
            universe.closing_turn_passes(),
            universe
                .snapshot()
                .unit_list(UnitListKind::Particle)
                .iter()
                .filter_map(|id| universe.snapshot().unit(*id).map(|unit| (
                    unit.unit_type,
                    unit.team,
                    unit.orders,
                    unit.state,
                    unit.grid
                )))
                .collect::<Vec<_>>()
        );
    }

    let attacker = universe
        .snapshot()
        .unit(attacker)
        .expect("attacker")
        .clone();
    let target = universe.snapshot().unit(target).expect("target").clone();
    let mover_hits_after = universe
        .snapshot()
        .unit(mover)
        .map(|unit| i32::from(unit.hits));
    assert_eq!(
        i32::from(ammo_before) - i32::from(attacker.ammo),
        rounds,
        "the closing team's volley must fire in its own turn, after the projectile lands"
    );
    assert_eq!(
        i32::from(hits_before) - i32::from(target.hits),
        damage * rounds,
        "every round of the volley must hit the target"
    );
    assert!(
        mover_hits_after.is_none_or(|hits| hits < mover_hits_before),
        "the foreign projectile must fly and hit its target inside the turn close \
         (mover {mover_hits_before} -> {mover_hits_after:?})"
    );
    assert!(
        universe
            .snapshot()
            .unit_list(UnitListKind::Particle)
            .iter()
            .filter_map(|id| universe.snapshot().unit(*id))
            .all(|unit| !matches!(unit.unit_type, UnitType::Rocket | UnitType::Torpedo)),
        "the foreign projectile must land inside the turn close, not survive it"
    );
}
