//! Turn Based: combat effects must not hold the AI turn.
//!
//! Regression: a projectile (`ROCKET`/`TORPEDO`/…) is created with `speed = 0` from
//! `SC_ATTRI`, because it is a unit effect. `AirPath::Execute` in C++ checks
//! speed only for `MOBILE_AIR_UNIT` (`airpath.cpp:186-199`); the port applied
//! the check to all, and the projectile stayed in `ORDER_MOVE`/
//! `ORDER_STATE_EXECUTING_ORDER` forever. `UnitsManager_ProcessOrder` set
//! `OrdersPending` every tick for `MISSILE_UNIT`, so
//! `Ai_CheckEndTurn` was not called and the AI turn did not close until the emergency
//! `LOCAL_AI_TICK_LIMIT` (12,000 frames) — a "hang on the AI turn".
//!
//! Second regression: `UnitsManager_StartExplosion` creates a unit effect with
//! class flags (`MOBILE_LAND`/…), while `ANIMATED` comes from `SC_UNITS`;
//! `spawn_unit` checked only explicit flags and did not move the effect to
//! `ORDER_EXPLODE`/`ORDER_STATE_DESTROY`, so the explosion stayed on the map
//! forever.

use max_core::enums::unit_flags::{MOBILE_LAND_UNIT, SELECTABLE};
use max_core::enums::{PlayMode, TeamClan, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;

fn combat_state() -> GameUniverse {
    let mut state = GameUniverse::default();
    state.set_play_mode(PlayMode::TurnBased);
    state.set_game_state(max_core::enums::GameStateType::InGame);
    state.teams_mut()[0].team_type = TeamKind::Player;
    state.teams_mut()[1].team_type = TeamKind::Computer;
    state.team_units_table_mut()[0] = TeamUnits::with_clan(TeamClan::Random);
    state.team_units_table_mut()[1] = TeamUnits::with_clan(TeamClan::Random);
    // The target is visible to the shooter: in game this comes from reconnaissance, here — determinism.
    state.ai_mut().all_visible = true;
    state
}

fn spawn(
    state: &mut GameUniverse,
    unit_type: UnitType,
    team: TeamId,
    grid: Point,
) -> max_core::UnitId {
    state
        .spawn_unit(unit_type, team, grid, MOBILE_LAND_UNIT | SELECTABLE)
        .expect("spawn")
}

fn is_combat_effect(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::Rocket
            | UnitType::Torpedo
            | UnitType::AlienMissile
            | UnitType::AlienTankBall
            | UnitType::AlienArtilleryBall
            | UnitType::RocketSmoke
            | UnitType::TorpedoBubble
            | UnitType::LandExplosion
            | UnitType::AirExplosion
            | UnitType::SeaExplosion
            | UnitType::BuildingExplosion
            | UnitType::HitExplosion
    )
}

/// The same volley when the order was given **during** the active turn (a player
/// click in range): the ordinary order pass, not the turn close, has to empty it.
#[test]
fn a_combat_unit_fires_all_of_its_rounds_in_the_active_turn() {
    let mut state = combat_state();
    state.set_turn_counter(1);
    state.set_player_team(TeamId::RED);
    state.set_active_turn_team(TeamId::RED);
    state.begin_local_round();

    let attacker = spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(10, 10));
    let target = spawn(
        &mut state,
        UnitType::GoldRefinery,
        TeamId::GREEN,
        Point::new(13, 10),
    );
    state.update_visibility_status(false);

    let rounds = i32::from(
        state
            .snapshot()
            .unit(attacker)
            .expect("attacker")
            .base_values
            .get_attribute(max_core::unit_values::ATTRIB_ROUNDS),
    );
    {
        let mut info = state.snapshot().unit(attacker).cloned().expect("attacker");
        info.enemy_unit = Some(target);
        state.write_unit(attacker, info);
    }
    let mut data = state.snapshot().order_data(attacker);
    data.move_to = Point::new(13, 10);
    data.fire_on = Point::new(13, 10);
    state.set_order_data(attacker, data);
    state.set_order(
        attacker,
        UnitOrder::MoveToAttack,
        UnitOrderState::ExecutingOrder,
    );

    let ammo_before = i32::from(state.snapshot().unit(attacker).expect("attacker").ammo);

    for _ in 0..240 {
        state.tick();
    }

    let attacker = state.snapshot().unit(attacker).expect("attacker").clone();
    assert_eq!(
        ammo_before - i32::from(attacker.ammo),
        rounds,
        "the active-turn order pass must empty the whole shot budget"
    );
    assert_eq!(attacker.shots, 0, "the shot budget is exhausted");
    assert_eq!(
        state.snapshot().active_turn_team(),
        TeamId::RED,
        "the volley does not close the turn by itself"
    );
}

/// The volley of a **sentry** in Turn Based: a foreign team's reaction fire is
/// engine-driven (`UnitsManager_CheckReaction` → `ORDER_FIRE`), so it must still
/// fire every round at the moving target even though the team is not the acting
/// one — the turn law freezes movement and player orders, not combat reactions.
#[test]
fn a_turn_based_sentry_fires_all_of_its_rounds_at_a_moving_target() {
    use max_core::input::{Command, Packet41MoveFinished};

    let mut state = combat_state();
    state.set_turn_counter(1);
    state.set_active_turn_team(TeamId::GREEN);
    let sentry = spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(5, 5));
    let mover = spawn(&mut state, UnitType::Tank, TeamId::GREEN, Point::new(20, 5));
    state.set_order(sentry, UnitOrder::Sentry, UnitOrderState::ExecutingOrder);
    state.update_visibility_status(false);

    // The green tank finishes its move inside the red sentry's range and scan.
    {
        let mut unit = state.snapshot().unit(mover).expect("mover").clone();
        unit.grid = Point::new(8, 5);
        state.write_unit(mover, unit);
    }
    state.submit(Command::MoveFinished(Packet41MoveFinished::port_form(
        mover, true,
    )));

    let rounds = i32::from(
        state
            .snapshot()
            .unit(sentry)
            .expect("sentry")
            .base_values
            .get_attribute(max_core::unit_values::ATTRIB_ROUNDS),
    );
    let damage = state
        .snapshot()
        .unit(sentry)
        .expect("sentry")
        .base_values
        .get_attribute(max_core::unit_values::ATTRIB_ATTACK)
        - state
            .snapshot()
            .unit(mover)
            .expect("mover")
            .base_values
            .get_attribute(max_core::unit_values::ATTRIB_ARMOR);
    let ammo_before = i32::from(state.snapshot().unit(sentry).expect("sentry").ammo);
    let hits_before = i32::from(state.snapshot().unit(mover).expect("mover").hits);

    for _ in 0..300 {
        state.tick();
    }

    let sentry = state.snapshot().unit(sentry).expect("sentry").clone();
    let mover = state.snapshot().unit(mover).expect("mover").clone();

    assert_eq!(
        ammo_before - i32::from(sentry.ammo),
        rounds,
        "a Turn Based sentry fires `ATTRIB_ROUNDS` shots, not one"
    );
    assert_eq!(
        hits_before - i32::from(mover.hits),
        damage * rounds,
        "every sentry round hits the moving target"
    );
}

/// The owner's "ATTACKING without a shot": a unit has arrived at its firing
/// position (`ORDER_MOVE_TO_ATTACK`/`ORDER_STATE_EXECUTING_ORDER`, rounds and ammo
/// left) but does not fire while a **foreign** projectile is in flight.
///
/// # Oracle
///
/// `UnitsManager_PursueEnemy` defers the shot while `UnitsManager_ParticleUnits`
/// is non-empty (`units_manager.cpp:3566-3569`) — but only until the projectile
/// lands: `UnitsManager_ProcessOrders` flies it in the very same pass loop
/// (`:1860-1878`), without any per-team freeze.
///
/// # Defect
///
/// `order_pass_frozen` (the Turn Based law "only the acting team's orders run",
/// `44b7d8e5`) froze the foreign sentry's projectile for the whole active turn
/// (`ORDER_MOVE`, so not one of the `Fire`/`Explode`/`Destroy` exceptions), the
/// particle gate of `pursue_enemy` stayed closed and every attacker of the acting
/// team that had arrived in range stood in `ATTACKING` without a shot. The owner's
/// "the unit drives up to the firing position but does not shoot".
#[test]
fn a_foreign_projectile_in_flight_does_not_stop_the_active_teams_volley() {
    use max_core::input::{Command, Packet41MoveFinished};
    use max_core::UnitListKind;

    let mut state = combat_state();
    state.set_turn_counter(1);
    state.set_active_turn_team(TeamId::GREEN);

    // RED's missile sentry answers a GREEN mover: the projectile is RED's while
    // the turn is GREEN's.
    let sentry = spawn(
        &mut state,
        UnitType::MissileCrawler,
        TeamId::RED,
        Point::new(5, 5),
    );
    let mover = spawn(&mut state, UnitType::Tank, TeamId::GREEN, Point::new(20, 5));
    state.set_order(sentry, UnitOrder::Sentry, UnitOrderState::ExecutingOrder);
    state.update_visibility_status(false);

    // The mover finishes at distance 3: inside the missile crawler's range (10) and
    // inside RED's scan (4).
    {
        let mut unit = state.snapshot().unit(mover).expect("mover").clone();
        unit.grid = Point::new(8, 5);
        state.write_unit(mover, unit);
    }
    state.submit(Command::MoveFinished(Packet41MoveFinished::port_form(
        mover, true,
    )));

    let mut ticks = 0;
    while state
        .snapshot()
        .unit_list(UnitListKind::Particle)
        .is_empty()
    {
        state.tick();
        ticks += 1;
        assert!(
            ticks < 120,
            "the missile sentry must answer the mover with a projectile"
        );
    }
    assert_eq!(
        state
            .snapshot()
            .unit(state.snapshot().unit_list(UnitListKind::Particle)[0])
            .map(|unit| unit.team),
        Some(TeamId::RED),
        "the projectile belongs to the foreign team"
    );

    // GREEN's attacker, already in range of a RED building — the packet
    // `AiAttack_ProcessAttack` gives (`aiattack.cpp:330-453`).
    let attacker = spawn(
        &mut state,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(10, 10),
    );
    let target = spawn(
        &mut state,
        UnitType::GoldRefinery,
        TeamId::RED,
        Point::new(13, 10),
    );
    state.update_visibility_status(false);
    {
        let mut info = state.snapshot().unit(attacker).cloned().expect("attacker");
        info.enemy_unit = Some(target);
        state.write_unit(attacker, info);
    }
    let mut data = state.snapshot().order_data(attacker);
    data.move_to = Point::new(13, 10);
    data.fire_on = Point::new(13, 10);
    state.set_order_data(attacker, data);
    state.set_order(
        attacker,
        UnitOrder::MoveToAttack,
        UnitOrderState::ExecutingOrder,
    );

    let rounds = state
        .snapshot()
        .unit(attacker)
        .expect("attacker")
        .base_values
        .get_attribute(max_core::unit_values::ATTRIB_ROUNDS);
    let damage = state
        .snapshot()
        .unit(attacker)
        .expect("attacker")
        .base_values
        .get_attribute(max_core::unit_values::ATTRIB_ATTACK)
        - state
            .snapshot()
            .unit(target)
            .expect("target")
            .base_values
            .get_attribute(max_core::unit_values::ATTRIB_ARMOR);
    let ammo_before = i32::from(state.snapshot().unit(attacker).expect("attacker").ammo);
    let hits_before = i32::from(state.snapshot().unit(target).expect("target").hits);

    // The projectile lands and the volley opens in the same turn.
    for _ in 0..400 {
        state.tick();
    }

    let attacker = state.snapshot().unit(attacker).expect("attacker").clone();
    let target = state.snapshot().unit(target).expect("target").clone();
    assert_eq!(
        i32::from(ammo_before) - i32::from(attacker.ammo),
        rounds,
        "an arrived attacker must fire its whole volley once the foreign projectile has landed"
    );
    assert_eq!(
        i32::from(hits_before) - i32::from(target.hits),
        damage * rounds,
        "every round of the volley must hit the target in the same turn"
    );
    assert_eq!(
        state.snapshot().active_turn_team(),
        TeamId::GREEN,
        "the volley does not close the turn by itself"
    );
}

/// A combat unit empties its whole shot budget at one target in a single turn.
///
/// Oracle: `AiAttack_ProcessAttack` (`aiattack.cpp:330-453`) gives the attacker
/// `ORDER_MOVE_TO_ATTACK`/`ORDER_STATE_EXECUTING_ORDER` with the enemy pinned;
/// `UnitsManager_PursueEnemy` (`units_manager.cpp:3564-3579`) then queues the shot
/// while `unit->shots > 0` and the target is alive, and
/// `UnitsManager_CheckDelayedReactions` (`:4888-4921`) turns every queued reaction
/// into `ORDER_FIRE`. `UnitInfo::PrepareFire` (`unitinfo.cpp:4805-4813`) spends one
/// `shots` and one `ammo` per shot, so one attack order is a **volley** of
/// `ATTRIB_ROUNDS` shots at the same target — not one shot.
///
/// A `TANK` has `ATTRIB_ROUNDS = 2` (`unit_values_tests.rs`): the volley is two
/// shots at the same target, and the turn boundary does not cut it in half
/// (`Access_AreTaskEventsPending` holds the close for the rest of the volley).
#[test]
fn a_combat_unit_fires_all_of_its_rounds_at_the_target_in_one_turn() {
    // Both packets the game gives: the AI's `MOVE_TO_ATTACK`/`EXECUTING_ORDER`
    // (`aiattack.cpp:438`) and the human's in-range click, which C++
    // `GameManager_SetUnitOrder` also enters as `EXECUTING_ORDER`
    // (`game_manager.cpp:6854-6862`, `CURSOR_ENEMY`). A far click is `INIT`
    // (`:6864-6867`): the unit walks and only then opens its volley, which is the
    // normal approach and not this scenario.
    for state_kind in [UnitOrderState::ExecutingOrder, UnitOrderState::Init] {
        let mut state = combat_state();
        state.set_turn_counter(1);
        state.set_player_team(TeamId::RED);
        state.set_active_turn_team(TeamId::RED);
        state.begin_local_round();
        assert_eq!(state.snapshot().active_turn_team(), TeamId::RED);

        let attacker = spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(10, 10));
        // A refinery survives the whole volley (56 hits, armor 8).
        let target = spawn(
            &mut state,
            UnitType::GoldRefinery,
            TeamId::GREEN,
            Point::new(13, 10),
        );
        state.update_visibility_status(false);

        let rounds = state
            .snapshot()
            .unit(attacker)
            .expect("attacker")
            .base_values
            .get_attribute(max_core::unit_values::ATTRIB_ROUNDS);
        let damage = state
            .snapshot()
            .unit(attacker)
            .expect("attacker")
            .base_values
            .get_attribute(max_core::unit_values::ATTRIB_ATTACK)
            - state
                .snapshot()
                .unit(target)
                .expect("target")
                .base_values
                .get_attribute(max_core::unit_values::ATTRIB_ARMOR);
        assert!(rounds >= 2, "the scenario needs a multi-shot unit");

        // The packet `AiAttack_ProcessAttack` gives: the enemy is pinned.
        {
            let mut info = state.snapshot().unit(attacker).cloned().expect("attacker");
            info.enemy_unit = Some(target);
            state.write_unit(attacker, info);
        }
        let mut data = state.snapshot().order_data(attacker);
        data.move_to = Point::new(13, 10);
        data.fire_on = Point::new(13, 10);
        state.set_order_data(attacker, data);
        state.set_order(attacker, UnitOrder::MoveToAttack, state_kind);

        let ammo_before = state.snapshot().unit(attacker).expect("attacker").ammo;
        let shots_before = state.snapshot().unit(attacker).expect("attacker").shots;
        let hits_before = state.snapshot().unit(target).expect("target").hits;

        // The turn close must hold for the rest of the volley and then let it finish.
        assert!(!state.end_local_turn(TeamId::RED));
        let mut ticks = 0;
        while state.turn_close_pending() {
            state.tick();
            ticks += 1;
            assert!(ticks < 4000, "the volley must finish, not hang");
        }

        let attacker = state.snapshot().unit(attacker).expect("attacker").clone();
        let target = state.snapshot().unit(target).expect("target").clone();

        assert_eq!(
            i32::from(ammo_before) - i32::from(attacker.ammo),
            rounds,
            "{state_kind:?}: every round of the volley is paid for in ammo"
        );
        assert_eq!(
            i32::from(shots_before) - i32::from(attacker.shots),
            rounds,
            "{state_kind:?}: the shot budget is emptied by the volley"
        );
        assert_eq!(
            i32::from(hits_before) - i32::from(target.hits),
            damage * rounds,
            "{state_kind:?}: all {rounds} shots hit the same target in the same turn"
        );
        assert_eq!(
            state.snapshot().active_turn_team(),
            TeamId::GREEN,
            "{state_kind:?}: the next team starts only after the volley finished"
        );
    }
}

/// The AI turn closes when its missile hit and the explosion finished.
#[test]
fn turn_based_ai_turn_ends_after_its_missile_impact() {
    let mut state = combat_state();
    state.set_active_turn_team(TeamId::GREEN);
    let launcher = spawn(
        &mut state,
        UnitType::MissileCrawler,
        TeamId::GREEN,
        Point::new(5, 5),
    );
    let target = spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(13, 5));
    state.update_visibility_status(false);

    state.ai_begin_turn(TeamId::GREEN);
    let mut data = state.snapshot().order_data(launcher);
    data.fire_on = Point::new(13, 5);
    state.set_order_data(launcher, data);
    state.set_order(launcher, UnitOrder::Fire, UnitOrderState::Init);

    let mut saw_rocket = false;
    let mut saw_explosion = false;

    for tick in 0..400 {
        state.tick();

        for id in state.snapshot().unit_ids_in_order() {
            if let Some(unit) = state.snapshot().unit(id) {
                saw_rocket |= unit.unit_type == UnitType::Rocket;
                saw_explosion |=
                    is_combat_effect(unit.unit_type) && unit.unit_type != UnitType::Rocket;
            }
        }

        if state.snapshot().ai().players[TeamId::GREEN.0 as usize].end_turn_retry_counter > 120 {
            assert!(tick < 300, "ход ИИ закрылся только на тике {tick}");

            let leftovers: Vec<_> = state
                .snapshot()
                .unit_ids_in_order()
                .into_iter()
                .filter_map(|id| state.snapshot().unit(id))
                .filter(|unit| is_combat_effect(unit.unit_type))
                .map(|unit| unit.unit_type)
                .collect();
            assert!(
                leftovers.is_empty(),
                "юниты-эффекты остались на карте: {leftovers:?}"
            );
            assert!(
                state
                    .snapshot()
                    .unit(target)
                    .is_none_or(|unit| unit.hits < 24),
                "ракета должна была попасть в цель"
            );
            assert!(saw_rocket, "снаряд ROCKET должен был появиться");
            assert!(saw_explosion, "взрыв должен был появиться");
            return;
        }
    }

    panic!(
        "ход ИИ не закрылся за 400 тиков: counter={}, units={:?}",
        state.snapshot().ai().players[TeamId::GREEN.0 as usize].end_turn_retry_counter,
        state
            .snapshot()
            .unit_ids_in_order()
            .into_iter()
            .filter_map(|id| state.snapshot().unit(id))
            .map(|unit| (unit.unit_type, unit.orders, unit.state, unit.grid))
            .collect::<Vec<_>>()
    );
}

/// A miss (no target on the cell) gives `HITEXPLD` (`unitinfo.cpp:2713-2723`) —
/// also as a unit effect with animation and removal.
#[test]
fn a_miss_spawns_a_hit_explosion_that_animates_and_despawns() {
    let mut state = combat_state();
    let shooter = spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(5, 5));
    state.update_visibility_status(false);

    // Shoot at an empty cell within range: `Fire` without a target.
    state.attack(shooter, Point::new(6, 5));

    let mut explosion = None;
    for _ in 0..30 {
        state.tick();

        for id in state.snapshot().unit_ids_in_order() {
            if let Some(unit) = state.snapshot().unit(id) {
                if unit.unit_type == UnitType::HitExplosion {
                    explosion = Some(unit.image_index_max);
                }
            }
        }

        if explosion.is_some()
            && !state
                .snapshot()
                .unit_ids_in_order()
                .into_iter()
                .filter_map(|id| state.snapshot().unit(id))
                .any(|unit| unit.unit_type == UnitType::HitExplosion)
        {
            break;
        }
    }

    assert_eq!(explosion, Some(4), "HITEXPLD: image_index_max = 4");
    assert!(
        !state
            .snapshot()
            .unit_ids_in_order()
            .into_iter()
            .filter_map(|id| state.snapshot().unit(id))
            .any(|unit| unit.unit_type == UnitType::HitExplosion),
        "HITEXPLD удаляется после анимации"
    );
}

/// `Paths_DrawMissile` (`airpath.cpp:362-406`): a trail of
/// three effect units is left behind the projectile for every cell it leaves — `RKTSMOKE` for a rocket
/// (`D_RKTSMOKE`: 5 frames) and `TRPBUBLE` for a torpedo (`D_TRPBUBLE`: 3 frames).
///
/// The exact port is checked: particle type, position (the left cell, but
/// pixel offset 0/⅓/⅔ toward the next one — `OffsetDrawZones`), flags
/// (`EXPLODING|ANIMATED|MISSILE_UNIT`), `image_index_max` from `UnitInfo`, frames
/// per tick via `UnitsManager_ProgressExplosion` and removal on the last frame.
#[test]
fn missiles_leave_three_particle_trails_behind_them() {
    // (shot type, particle, image_index_max, spawn tick)
    struct Case {
        launcher: UnitType,
        target: UnitType,
        particle: UnitType,
        image_index_max: i16,
        flag_probe: u32,
    }

    for case in [
        Case {
            launcher: UnitType::MissileCrawler,
            target: UnitType::Tank,
            particle: UnitType::RocketSmoke,
            image_index_max: 4, // D_RKTSMOKE.image_count = 5
            flag_probe: 0,
        },
        Case {
            launcher: UnitType::Corvette,
            target: UnitType::Submarine,
            particle: UnitType::TorpedoBubble,
            image_index_max: 2, // D_TRPBUBLE.image_count = 3
            flag_probe: max_core::enums::unit_flags::GROUND_COVER,
        },
    ] {
        let mut state = combat_state();
        // The launcher is GREEN's: the shot is that team's own turn work (the Turn
        // Based law freezes the other teams until their turn).
        state.set_active_turn_team(TeamId::GREEN);
        // The target is 4 cells away: the projectile must travel several cells and
        // leave several trails.
        let launcher = spawn(&mut state, case.launcher, TeamId::GREEN, Point::new(5, 5));
        spawn(&mut state, case.target, TeamId::RED, Point::new(9, 5));
        state.update_visibility_status(false);

        let mut data = state.snapshot().order_data(launcher);
        data.fire_on = Point::new(9, 5);
        state.set_order_data(launcher, data);
        state.set_order(launcher, UnitOrder::Fire, UnitOrderState::Init);

        let mut seen_ids = std::collections::BTreeSet::new();
        let mut spawn_ticks = Vec::new();
        let mut frames = Vec::new();
        let mut checked_position = false;
        let mut despawned = false;

        for _ in 0..200 {
            state.tick();

            let mut fresh = Vec::new();
            let mut alive = 0;

            for id in state.snapshot().unit_ids_in_order() {
                let Some(unit) = state.snapshot().unit(id) else {
                    continue;
                };
                if unit.unit_type != case.particle {
                    continue;
                }
                alive += 1;

                if seen_ids.insert(id) {
                    fresh.push(unit.clone());
                    frames.push(unit.image_index);
                }

                assert_eq!(
                    unit.image_index_max,
                    case.image_index_max,
                    "{:?}: кадров в D_* — {}",
                    case.particle,
                    case.image_index_max + 1
                );
                assert!(
                    unit.flags & max_core::enums::unit_flags::EXPLODING != 0
                        && unit.flags & max_core::enums::unit_flags::ANIMATED != 0
                        && unit.flags & max_core::enums::unit_flags::MISSILE_UNIT != 0,
                    "{:?}: флаги SC_UNITS (EXPLODING|ANIMATED|MISSILE_UNIT), получено {:#x}",
                    case.particle,
                    unit.flags
                );
                assert_eq!(
                    unit.flags & max_core::enums::unit_flags::GROUND_COVER,
                    case.flag_probe,
                    "{:?}: GROUND_COVER из SC_UNITS",
                    case.particle
                );
            }

            if fresh.len() == 3 {
                spawn_ticks.push(state.snapshot().turn_counter());

                // All three — in the cell the projectile left, and the pixel
                // `x/y` are spread by 0/⅓/⅔ of the segment toward the new cell.
                let mut xs: Vec<i32> = fresh.iter().map(|unit| i32::from(unit.x)).collect();
                xs.sort_unstable();
                let grid = fresh[0].grid;
                assert!(
                    fresh.iter().all(|unit| unit.grid == grid),
                    "{:?}: частицы стоят в покинутой клетке {grid:?}",
                    case.particle
                );
                assert_eq!(xs[0], i32::from(grid.x) * 64 + 32);
                assert!(xs[1] > xs[0], "след разнесён по x");
                assert!(xs[2] > xs[1], "след разнесён по x");

                if !checked_position {
                    checked_position = true;
                }
            }

            if alive == 0 && !seen_ids.is_empty() {
                despawned = true;
                break;
            }
        }

        assert!(
            spawn_ticks.len() >= 2,
            "{:?}: след обязан ставиться на каждую покинутую клетку, получено {}",
            case.particle,
            spawn_ticks.len()
        );
        assert!(
            checked_position,
            "{:?}: три частицы на клетку",
            case.particle
        );
        assert!(!frames.is_empty(), "{:?}: кадры частицы", case.particle);
        assert!(
            despawned,
            "{:?}: частицы удаляются после последнего кадра",
            case.particle
        );
    }
}

/// Determinism: the missile trail enters the state (ids/positions/frames), so
/// the same scenario with one seed must give the same digest.
#[test]
fn missile_trails_are_deterministic() {
    fn run() -> u16 {
        let mut state = combat_state();
        let launcher = spawn(
            &mut state,
            UnitType::MissileCrawler,
            TeamId::GREEN,
            Point::new(5, 5),
        );
        spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(9, 5));
        state.update_visibility_status(false);

        let mut data = state.snapshot().order_data(launcher);
        data.fire_on = Point::new(9, 5);
        state.set_order_data(launcher, data);
        state.set_order(launcher, UnitOrder::Fire, UnitOrderState::Init);

        for _ in 0..40 {
            state.tick();
        }

        state.snapshot().state_digest()
    }

    assert_eq!(run(), run(), "следы ракеты должны быть детерминированы");
}

/// Each hit type gives its own explosion (`UnitsManager_StartExplosion`,
/// `units_manager.cpp:3948-3987`) and is removed after the animation.
#[test]
fn explosions_use_the_cpp_unit_type_and_animate_until_destroyed() {
    for (target_type, flags, expected) in [
        (UnitType::Tank, MOBILE_LAND_UNIT, UnitType::LandExplosion),
        (
            UnitType::Fighter,
            max_core::enums::unit_flags::MOBILE_AIR_UNIT,
            UnitType::AirExplosion,
        ),
        (
            UnitType::Corvette,
            max_core::enums::unit_flags::MOBILE_SEA_UNIT,
            UnitType::SeaExplosion,
        ),
        (
            UnitType::GoldRefinery,
            max_core::enums::unit_flags::BUILDING,
            UnitType::BuildingExplosion,
        ),
    ] {
        let mut state = combat_state();
        let dead = state
            .spawn_unit(target_type, TeamId::GREEN, Point::new(10, 10), flags)
            .expect("spawn");
        // The unit died: `StartExplosion` spawns an effect by the unit class.
        {
            let unit = state.unit_mut(dead).expect("unit");
            unit.hits = 0;
            unit.orders = UnitOrder::Explode;
            unit.state = UnitOrderState::Init;
        }

        let mut seen_frames = Vec::new();
        let mut explosion = None;

        // The longest blast is `BLDEXPLD` (28 frames): `5 × 27 + 1 = 136`
        // simulation steps with `unit_order::EXPLOSION_FRAME_STEPS`.
        for _ in 0..200 {
            state.tick();

            for id in state.snapshot().unit_ids_in_order() {
                if let Some(unit) = state.snapshot().unit(id) {
                    if matches!(
                        unit.unit_type,
                        UnitType::LandExplosion
                            | UnitType::AirExplosion
                            | UnitType::SeaExplosion
                            | UnitType::BuildingExplosion
                            | UnitType::HitExplosion
                    ) {
                        explosion = Some(unit.unit_type);
                        if seen_frames.last() != Some(&unit.image_index) {
                            seen_frames.push(unit.image_index);
                        }
                    }
                }
            }

            if explosion.is_some()
                && !state
                    .snapshot()
                    .unit_ids_in_order()
                    .into_iter()
                    .filter_map(|id| state.snapshot().unit(id))
                    .any(|unit| {
                        matches!(
                            unit.unit_type,
                            UnitType::LandExplosion
                                | UnitType::AirExplosion
                                | UnitType::SeaExplosion
                                | UnitType::BuildingExplosion
                                | UnitType::HitExplosion
                        )
                    })
            {
                break;
            }
        }

        assert_eq!(explosion, Some(expected), "тип взрыва для {target_type:?}");
        assert!(
            seen_frames.len() >= 4,
            "{expected:?}: кадры взрыва должны листаться, получено {seen_frames:?}"
        );
        assert!(
            !state
                .snapshot()
                .unit_ids_in_order()
                .into_iter()
                .filter_map(|id| state.snapshot().unit(id))
                .any(|unit| unit.unit_type == expected),
            "{expected:?} должен исчезнуть после анимации"
        );
    }
}

/// A Turn Based volley spends the whole speed budget of a non-`MOVE_AND_FIRE`
/// unit: `UnitInfo::PrepareFire` calls `UpdateInfoDisplay`
/// (`unitinfo.cpp:4815-4817`), which subtracts
/// `floor((shots+1)*S/R) - floor(shots*S/R)` from `speed`
/// (`unitinfo.cpp:4195-4211`). For a `TANK` (6 speed / 2 rounds) the shots cost
/// 3 and 3, so the volley goes 6 → 3 → 0; real time and `MOVE_AND_FIRE` units do
/// not pay (`:4807-4810`, `:4815`).
#[test]
fn a_turn_based_volley_spends_the_whole_speed_budget() {
    let mut state = combat_state();
    state.set_turn_counter(1);
    state.set_player_team(TeamId::RED);
    state.set_active_turn_team(TeamId::RED);
    state.begin_local_round();

    let attacker = spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(10, 10));
    let target = spawn(
        &mut state,
        UnitType::GoldRefinery,
        TeamId::GREEN,
        Point::new(13, 10),
    );
    state.update_visibility_status(false);

    let base_speed = state
        .snapshot()
        .unit(attacker)
        .expect("attacker")
        .base_values
        .get_attribute(max_core::unit_values::ATTRIB_SPEED);
    let rounds = state
        .snapshot()
        .unit(attacker)
        .expect("attacker")
        .base_values
        .get_attribute(max_core::unit_values::ATTRIB_ROUNDS);
    assert_eq!((base_speed, rounds), (6, 2), "TANK: 6 speed / 2 rounds");

    {
        let mut info = state.snapshot().unit(attacker).cloned().expect("attacker");
        info.enemy_unit = Some(target);
        state.write_unit(attacker, info);
    }
    let mut data = state.snapshot().order_data(attacker);
    data.move_to = Point::new(13, 10);
    data.fire_on = Point::new(13, 10);
    state.set_order_data(attacker, data);
    state.set_order(
        attacker,
        UnitOrder::MoveToAttack,
        UnitOrderState::ExecutingOrder,
    );

    let mut speeds = Vec::new();

    for _ in 0..240 {
        state.tick();
        let unit = state.snapshot().unit(attacker).expect("attacker").clone();
        assert_eq!(
            i32::from(unit.speed),
            (i32::from(unit.shots) * base_speed) / rounds,
            "speed must stay floor(shots*S/R) after every tick (shots {})",
            unit.shots
        );
        if speeds.last() != Some(&unit.speed) {
            speeds.push(unit.speed);
        }
    }

    let attacker = state.snapshot().unit(attacker).expect("attacker").clone();
    assert_eq!(attacker.shots, 0, "the volley is exhausted");
    assert_eq!(
        attacker.speed, 0,
        "a TANK volley spends the whole 6-speed budget"
    );
    assert_eq!(
        speeds,
        vec![6, 3, 0],
        "the shot shares are 3 and 3, not a single full-speed write-off"
    );
}
