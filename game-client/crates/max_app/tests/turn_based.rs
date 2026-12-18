//! Turn Based (PlayMode::TurnBased) — end-to-end local match scenarios.
//!
//! User instruction: all QA and soak — in Turn Based. Here:
//!
//! 1. **First-turn hang regression**: the player fires a rocket and immediately presses
//!    End Turn; the close waits for the pending `ORDER_FIRE` and the projectile hits
//!    before the AI turn starts. Previously `ROCKET` (speed = 0) got stuck in
//!    `ORDER_MOVE` forever, `OrdersPending` was not reset, `Ai_CheckEndTurn` was not
//!    called — the AI turn hung until the emergency 12 000 frames.
//! 2. **Hot-seat in Turn Based**: two humans + a computer; turn-transition
//!    windows, the AI turn and the return to a human.
//! 3. **SP in Turn Based**: several rounds in a row without hangs, the turn
//!    counter grows.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::{LocalPhase, LocalSetup};
use max_app::{App, AppConfig};
use max_core::enums::unit_flags::{MOBILE_LAND_UNIT, SELECTABLE};
use max_core::enums::{PlayMode, TeamClan, UnitOrder, UnitOrderState, UnitType, VictoryType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn local_app() -> Option<App> {
    let data = repo_path("origins/max-original");
    if !data.join("MAX.RES").is_file() {
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(&data)
        .with_assets_dir(repo_path("tests/fixtures/assets"))
        .with_mode(max_app::AppMode::Ui);

    let mut app = App::new(config);
    app.init_assets().ok()?;

    Some(app)
}

fn setup_vs_one_ai() -> LocalSetup {
    LocalSetup {
        player_name: "Tester".to_string(),
        world: 5,
        opponent: 2,
        timer: 0,
        endturn: 0,
        play_mode: PlayMode::TurnBased,
        start_gold: 150,
        raw: 1,
        fuel: 1,
        gold: 1,
        derelicts: 0,
        victory_type: VictoryType::Duration,
        victory_limit: 50,
        team_types: [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
        team_drivers: std::array::from_fn(|_| None),
        team_clans: [TeamClan::Random; 4],
        hot_seat: false,
        seed: 7,
        start_positions: [None; 4],
        team_loadouts: std::array::from_fn(|_| None),
        team_gold: [None; 4],
        team_upgrades: std::array::from_fn(|_| None),
        team_gold_spent: [None; 4],
        qa_all_ai: false,
    }
}

fn run_until_player_turn(app: &mut App, limit: usize) -> bool {
    for _ in 0..limit {
        if app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn) {
            return true;
        }
        if app.local().is_none_or(|local| local.finished()) {
            return false;
        }
        app.local_update(0.0);
    }

    app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn)
}

fn combat_effect(unit_type: UnitType) -> bool {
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

/// Records the projectile/explosion units currently on the map.
fn sample_effects(app: &App, saw_missile: &mut bool, saw_explosion: &mut bool) {
    for id in app.state_ref().unit_ids_in_order() {
        if let Some(unit) = app.state_ref().unit(id) {
            if unit.unit_type == UnitType::Rocket {
                *saw_missile = true;
            }
            if combat_effect(unit.unit_type) && unit.unit_type != UnitType::Rocket {
                *saw_explosion = true;
            }
        }
    }
}

/// First-turn hang: the player's rocket fired before End Turn must not
/// hold the AI turn. Both projectiles and explosions are checked (they do not remain on the map).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn first_turn_end_turn_with_a_missile_in_flight_returns_to_the_player() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = local_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(local_app())
    ));

    app.start_local_game(&setup_vs_one_ai())
        .expect("локальная партия Turn Based");
    assert_eq!(
        app.local().map(|local| local.phase),
        Some(LocalPhase::PlayerTurn),
        "первый ход — человек"
    );

    // The target is visible to the shooter (in the match — survey): a deterministic shot.
    app.universe_mut().ai_mut().all_visible = true;
    app.universe_mut().update_visibility_status(false);

    let base = app
        .state_ref()
        .unit_ids_in_order()
        .into_iter()
        .find_map(|id| {
            app.state_ref()
                .unit(id)
                .filter(|unit| unit.team == TeamId::RED)
                .map(|unit| unit.grid)
        })
        .expect("у RED есть юниты");

    let launcher_grid = Point::new((base.x + 1).min(108), base.y);
    let target_grid = Point::new((base.x + 9).min(110), base.y);

    let launcher = app
        .universe_mut()
        .spawn_unit(
            UnitType::MissileCrawler,
            TeamId::RED,
            launcher_grid,
            MOBILE_LAND_UNIT | SELECTABLE,
        )
        .expect("снайпер-ракетчик");
    let target = app
        .universe_mut()
        .spawn_unit(
            UnitType::Tank,
            TeamId::GREEN,
            target_grid,
            MOBILE_LAND_UNIT | SELECTABLE,
        )
        .expect("цель");
    app.universe_mut().update_visibility_status(false);

    let mut data = app.state_ref().order_data(launcher);
    data.fire_on = target_grid;
    app.universe_mut().set_order_data(launcher, data);
    app.universe_mut()
        .set_order(launcher, UnitOrder::Fire, UnitOrderState::Init);

    // The player presses End Turn without waiting for the hit. The close waits for the
    // pending `ORDER_FIRE` (`Access_AreTaskEventsPending`, `access.cpp:2273`), so the
    // projectile is already in flight before the AI turn starts.
    app.local_end_turn();

    let mut saw_missile = false;
    let mut saw_explosion = false;
    let mut settled = 0;

    while app
        .local()
        .is_some_and(|local| local.phase == LocalPhase::Advancing)
        && settled < 3_000
    {
        app.local_update(0.0);
        settled += 1;
        sample_effects(&app, &mut saw_missile, &mut saw_explosion);
    }

    assert!(
        matches!(
            app.local().map(|local| local.phase),
            Some(LocalPhase::AiTurn(TeamId::GREEN))
        ),
        "после End Turn (и доигранного выстрела) ходит компьютер"
    );

    let turn_before = app.state_ref().turn_counter();

    let mut returned = false;
    for _ in 0..3_000 {
        app.local_update(0.0);
        sample_effects(&app, &mut saw_missile, &mut saw_explosion);

        if app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn) {
            returned = true;
            break;
        }
    }

    assert!(
        returned,
        "ход ИИ не вернулся игроку за 3000 кадров (зависание): phase={:?}, \
         counters={:?}",
        app.local().map(|local| local.phase),
        (0..4)
            .map(|team| app.state_ref().ai().players[team].end_turn_retry_counter)
            .collect::<Vec<_>>()
    );
    assert!(
        app.state_ref().turn_counter() > turn_before,
        "раунд должен закрыться (turn_counter)"
    );
    assert!(saw_missile, "снаряд ROCKET должен был появиться");
    assert!(saw_explosion, "взрыв попадания должен был появиться");
    assert!(
        app.state_ref()
            .unit(target)
            .is_none_or(|unit| unit.hits < 24),
        "ракета должна была попасть в цель"
    );

    let leftovers: Vec<_> = app
        .state_ref()
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| app.state_ref().unit(id))
        .filter(|unit| combat_effect(unit.unit_type))
        .map(|unit| unit.unit_type)
        .collect();
    assert!(
        leftovers.is_empty(),
        "юниты-эффекты не должны оставаться на карте: {leftovers:?}"
    );
}

/// Hot-seat in Turn Based: two humans + a computer, turn-transition windows.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hot_seat_turn_based_covers_humans_and_the_computer() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = local_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(local_app())
    ));

    let mut setup = setup_vs_one_ai();
    setup.hot_seat = true;
    setup.team_types = [
        TeamKind::Player,
        TeamKind::Player,
        TeamKind::Computer,
        TeamKind::None,
    ];
    app.start_local_game(&setup).expect("hot-seat партия");

    // The first human is shown the window by C++ too (`PlayerTeam = ALIEN`).
    assert_eq!(
        app.local()
            .and_then(|local| local.notice.map(|notice| notice.team)),
        Some(TeamId::RED),
        "окно «Begin turn» для RED"
    );
    assert!(app.local_acknowledge_turn());

    for turn in 1..=3 {
        assert_eq!(
            app.local().map(|local| local.phase),
            Some(LocalPhase::PlayerTurn),
            "ход {turn}: ждём человека"
        );

        app.local_end_turn();

        // The second human: the turn-transition window, then their turn.
        assert_eq!(
            app.local()
                .and_then(|local| local.notice.map(|notice| notice.team)),
            Some(TeamId::GREEN),
            "ход {turn}: окно «Begin turn» для GREEN"
        );
        assert!(app.local_acknowledge_turn());
        assert_eq!(
            app.local().map(|local| local.phase),
            Some(LocalPhase::PlayerTurn)
        );

        app.local_end_turn();

        // Computer BLUE: the AI turn and the return to the first human (RED window).
        assert!(
            run_until_player_turn(&mut app, 5_000),
            "ход {turn}: компьютер должен закрыть ход"
        );
        assert_eq!(
            app.local()
                .and_then(|local| local.notice.map(|notice| notice.team)),
            Some(TeamId::RED),
            "ход {turn}: окно «Begin turn» для RED"
        );
        assert!(app.local_acknowledge_turn());
    }

    assert!(app.state_ref().turn_counter() >= 4, "раунды закрываются");
}

/// The attack click of the human empties the whole shot budget of the unit in the
/// same turn (the oracle's per-shot loop of `UnitsManager_PursueEnemy` /
/// `UnitsManager_CheckDelayedReactions`, `units_manager.cpp:3516-3576`, `:4888-4921`).
///
/// The order is built by [`max_app::hud::build_attack_order`] — the exact constructor
/// of the map click (`ORDER_MOVE_TO_ATTACK`/`INIT`, the target pinned) — and applied
/// as the UI applies it. A `TANK` has `ATTRIB_ROUNDS = 2`, so the target takes two
/// shots in the human's turn, not one.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_player_attack_volley_spends_every_round_in_one_turn() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = local_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(local_app())
    ));

    app.start_local_game(&setup_vs_one_ai())
        .expect("партия Turn Based");
    app.universe_mut().ai_mut().all_visible = true;

    let base = app
        .state_ref()
        .unit_ids_in_order()
        .into_iter()
        .find_map(|id| {
            app.state_ref()
                .unit(id)
                .filter(|unit| unit.team == TeamId::RED)
                .map(|unit| unit.grid)
        })
        .expect("у RED есть юниты");

    let attacker_grid = Point::new((base.x + 1).min(108), base.y);
    let target_grid = Point::new((base.x + 4).min(110), base.y);

    let attacker = app
        .universe_mut()
        .spawn_unit(
            UnitType::Tank,
            TeamId::RED,
            attacker_grid,
            MOBILE_LAND_UNIT | SELECTABLE,
        )
        .expect("red tank");
    let target = app
        .universe_mut()
        .spawn_unit(
            UnitType::GoldRefinery,
            TeamId::GREEN,
            target_grid,
            max_core::enums::unit_flags::BUILDING,
        )
        .expect("green refinery");
    app.universe_mut().update_visibility_status(false);

    let rounds = app
        .state_ref()
        .unit(attacker)
        .expect("attacker")
        .base_values
        .get_attribute(max_core::unit_values::ATTRIB_ROUNDS);
    assert!(rounds >= 2, "the scenario needs a multi-shot unit");
    let ammo_before = app.state_ref().unit(attacker).expect("attacker").ammo;
    let hits_before = app.state_ref().unit(target).expect("target").hits;

    let command = max_app::hud::build_attack_order(app.state_ref(), attacker, target)
        .expect("attack order of the map click");
    assert_eq!(
        app.universe_mut().apply_now(command),
        max_core::events::ApplyOutcome::Applied,
        "the attack order is accepted"
    );

    for _ in 0..240 {
        app.local_update(0.0);
    }

    let ammo_after = app.state_ref().unit(attacker).expect("attacker").ammo;
    let hits_after = app.state_ref().unit(target).expect("target").hits;
    assert_eq!(
        i32::from(ammo_before) - i32::from(ammo_after),
        rounds,
        "the whole volley is paid for in ammo (one per shot)"
    );
    assert!(
        hits_after < hits_before,
        "the target must take the volley: {hits_before} -> {hits_after}"
    );
}

/// Turn order through the live local-match loop: with four playing teams the slot
/// cursor of `GameManager_TeamTurnTurnBased` (`game_manager.cpp:458-459`) visits
/// `RED -> GREEN -> BLUE -> GRAY` and opens every round with RED. Eight rounds
/// (32 team turns) are sampled from `active_turn_team`, so the machine — not only
/// the core unit test — is pinned.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_live_loop_visits_every_slot_in_oracle_order_for_eight_rounds() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = local_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(local_app())
    ));

    let mut setup = setup_vs_one_ai();
    setup.team_types = [
        TeamKind::Player,
        TeamKind::Computer,
        TeamKind::Computer,
        TeamKind::Computer,
    ];
    app.start_local_game(&setup)
        .expect("партия на четыре команды");

    let mut visited: Vec<u8> = Vec::new();
    let mut last: Option<TeamId> = None;

    for _ in 0..120_000 {
        let active = app.state_ref().active_turn_team();
        if last != Some(active) {
            visited.push(active.0);
            last = Some(active);
        }

        if visited.len() >= 32 {
            break;
        }

        if app
            .local()
            .is_none_or(|local| local.phase == LocalPhase::Finished)
        {
            break;
        }

        if app
            .local()
            .is_some_and(|local| local.phase == LocalPhase::PlayerTurn && local.notice.is_none())
        {
            app.local_end_turn();
        }

        app.local_update(0.0);
    }

    assert!(
        visited.len() >= 32,
        "eight rounds must give 32 team turns, got {:?}",
        visited
    );
    assert_eq!(
        &visited[..32],
        &[
            0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0,
            1, 2, 3
        ],
        "after RED always GREEN, then BLUE, then GRAY, then RED again"
    );
}

/// Turn order, live-UI path: a fresh Turn Based match starts with **slot 0 (RED, the
/// human)** and every round opens with it again — `GameManager_TeamTurnTurnBased`
/// starts its loop at `PLAYER_TEAM_RED` (`game_manager.cpp:451-458`), `PLAYER_TEAM_RED
/// = 0` (`enums.hpp:155`). Regression of the owner's live report "GREEN moved before
/// RED": the first turn must never go to the second slot.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_human_slot_zero_opens_every_round() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = local_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(local_app())
    ));

    app.start_local_game(&setup_vs_one_ai()).expect("партия");

    let local = app.local().expect("локальная партия");
    assert_eq!(
        local.active_team,
        TeamId::RED,
        "the first turn belongs to slot 0 (RED), as the oracle's loop does"
    );
    assert_eq!(local.phase, LocalPhase::PlayerTurn);
    assert_eq!(app.state_ref().player_team(), TeamId::RED);
    assert_eq!(app.state_ref().active_turn_team(), TeamId::RED);
    assert_eq!(
        app.state_ref().upcoming_team(),
        Some(TeamId::GREEN),
        "the next step of the round is slot 1"
    );

    // The human closes his turn; the AI plays and the next human turn is round 2.
    app.local_end_turn();
    assert!(
        run_until_player_turn(&mut app, 20_000),
        "the AI turn must return the turn to the human"
    );

    let local = app.local().expect("локальная партия");
    assert_eq!(
        local.active_team,
        TeamId::RED,
        "round 2 opens with slot 0 again, not with the team that closed the round"
    );
    assert_eq!(app.state_ref().active_turn_team(), TeamId::RED);
    assert!(app.state_ref().turn_counter() >= 2);
}

/// SP in Turn Based: several rounds in a row, the AI turn closes normally.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn several_turn_based_rounds_close_without_hanging() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = local_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(local_app())
    ));

    app.start_local_game(&setup_vs_one_ai()).expect("партия");

    for turn in 1..=4 {
        assert_eq!(app.state_ref().turn_counter(), turn);
        assert_eq!(
            app.local().map(|local| local.phase),
            Some(LocalPhase::PlayerTurn)
        );

        app.local_end_turn();
        assert!(
            run_until_player_turn(&mut app, 5_000),
            "ход {turn}: ИИ должен вернуть ход за 5000 кадров"
        );
    }

    assert_eq!(app.state_ref().turn_counter(), 5);
}
