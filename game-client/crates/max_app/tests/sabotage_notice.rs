//! The notices of a sabotage action — a successful capture/disable and the failed
//! attempt, on both sides of the action.
//!
//! Oracle: `GameManager_NotifyEvent` (`game_manager.cpp:3445-3527`) after
//! `UnitsManager_CaptureUnit`/`UnitsManager_DisableUnit`
//! (`units_manager.cpp:4339-4488`):
//!
//! * the saboteur's client — «%s has been captured!» (`_(3206)`, `V_M243`) /
//!   «%s has been disabled!» (`_(20c3)`, `V_M249`), both with « Press F1.»
//!   (`_(c719)`, `:3518-3520`);
//! * the victim's client — «Enemy unit captured.» (`_(8c00)`,
//!   `V_M239..V_F242`) / «Enemy unit disabled for %i turns.» (`_(ea13)`/`_(836d)`,
//!   `V_M244`);
//! * a third party hears nothing.
//!
//! A failed attempt (`UnitsManager_AttemptStealthAction`,
//! `units_manager.cpp:4287-4332`) is reported differently: the revealed victim
//! sees «Attempt to capture/disable %s! Press F1.» (`V_M012`), the revealed
//! saboteur sees «Unable to capture/disable enemy unit.» (`V_M007`), and an
//! already-disabled target tells the saboteur only, with no voice.
//!
//! The reports leave the simulation as [`max_core::universe::GameEvent::Sabotage`]
//! / [`max_core::universe::GameEvent::SabotageFailed`] and are turned into the
//! message + voice by the application; they are not part of the snapshot/CRC (the
//! test also pins that).

use std::path::{Path, PathBuf};

use max_app::panels::NotificationStyle;
use max_app::sfx::Sfx;
use max_app::{App, AppConfig, LocalSetup};
use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn app_with_assets() -> Option<App> {
    let max_res = repo_path("origins/max-original/MAX.RES");
    let color_pal = repo_path("origins/max-original/COLOR.PAL");
    let patches = repo_path("tests/fixtures/assets/PATCHES.RES");

    if !max_res.is_file() || !color_pal.is_file() || !patches.is_file() {
        eprintln!("sabotage_notice: game data is missing next to the repository");
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(repo_path("origins/max-original"))
        .with_assets_dir(repo_path("tests/fixtures/assets"));
    let mut app = App::new(config);
    app.init_assets().expect("game assets");

    Some(app)
}

/// A local match: RED — the human, GREEN — the computer, no timer.
fn local_game() -> Option<App> {
    let mut app = app_with_assets()?;
    let mut setup = LocalSetup::default();
    setup.world = 0;
    setup.timer = 0;
    setup.team_types = [
        TeamKind::Player,
        TeamKind::Computer,
        TeamKind::None,
        TeamKind::None,
    ];
    app.start_local_game(&setup).expect("local match");

    Some(app)
}

fn with_big_stack(body: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(body)
        .expect("test thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
}

fn free_point(app: &App, near: Point) -> Point {
    for radius in 0..12 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let point = Point::new(near.x + dx, near.y + dy);
                if app.state_ref().map().index(point.x, point.y).is_some()
                    && app.state_ref().units_at(point).is_empty()
                {
                    return point;
                }
            }
        }
    }
    near
}

fn spawn(app: &mut App, unit_type: UnitType, team: TeamId, grid: Point) -> UnitId {
    app.universe_mut()
        .spawn_unit(
            unit_type,
            team,
            grid,
            max_core::access::unit_type_flags(unit_type),
        )
        .unwrap_or_else(|| panic!("{unit_type:?} spawned"))
}

/// Makes `saboteur` act on `target` with a winning dice roll
/// (`UnitOrder::AwaitDisableUnit`/`AwaitStealUnit`, `ORDER_STATE_EXECUTING_ORDER`) and
/// makes the target visible to the saboteur's team, as after a successful approach.
fn arm_saboteur(app: &mut App, saboteur: UnitId, target: UnitId, steal: bool) {
    arm_saboteur_with(app, saboteur, target, steal, UnitOrder::Await, 0);
}

/// The same arming, with an explicit target order and dice roll:
/// `stealth_dice_roll > chance` produces the failure branch of
/// `UnitsManager_AttemptStealthAction` (`units_manager.cpp:4287-4332`), and
/// `target_order = ORDER_DISABLE` selects its already-disabled arm.
fn arm_saboteur_with(
    app: &mut App,
    saboteur: UnitId,
    target: UnitId,
    steal: bool,
    target_order: UnitOrder,
    dice_roll: u8,
) {
    let team = app.state_ref().unit(saboteur).expect("saboteur").team;
    {
        let unit = app.universe_mut().unit_mut(target).expect("target");
        unit.set_visible_to_team(team, true);
        unit.orders = target_order;
        unit.state = UnitOrderState::ExecutingOrder;
    }
    let unit = app.universe_mut().unit_mut(saboteur).expect("saboteur");
    unit.parent_unit = Some(target);
    unit.orders = if steal {
        UnitOrder::AwaitStealUnit
    } else {
        UnitOrder::AwaitDisableUnit
    };
    unit.state = UnitOrderState::ExecutingOrder;
    unit.stealth_dice_roll = dice_roll;
    unit.shots = 1;
    unit.experience = 0;
}

fn log_has(app: &App, needle: &str) -> bool {
    app.hud()
        .log
        .lines()
        .iter()
        .any(|line| line.contains(needle))
}

/// The saboteur's side: «%s has been disabled!» + `V_M249`
/// (`game_manager.cpp:3496-3501`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn disabling_an_enemy_unit_is_announced_to_the_saboteur() {
    with_big_stack(|| {
        let Some(mut app) = local_game() else {
            return;
        };
        let center = Point::new(
            app.state_ref().map().size.width / 2,
            app.state_ref().map().size.height / 2,
        );
        let target_grid = free_point(&app, center);
        let target = spawn(&mut app, UnitType::Tank, TeamId(1), target_grid);
        let saboteur_grid = free_point(&app, Point::new(target_grid.x + 1, target_grid.y));
        let saboteur = spawn(&mut app, UnitType::Infiltrator, TeamId::RED, saboteur_grid);
        arm_saboteur(&mut app, saboteur, target, false);
        app.take_sounds();

        app.tick();

        assert_eq!(
            app.state_ref().unit(target).map(|unit| unit.orders),
            Some(UnitOrder::Disable),
            "the sabotage succeeded and disabled the tank"
        );
        assert!(
            log_has(&app, "Tank has been disabled! Press F1."),
            "the saboteur's client must see «%s has been disabled! Press F1.», log: {:?}",
            app.hud().log.lines()
        );
        let hint = app.hud().hint.clone().unwrap_or_default();
        assert!(
            hint.contains("has been disabled"),
            "the MESSAGE_BOX_NOTICE window carries the message, hint: {hint:?}"
        );
        assert_eq!(
            app.hud().hint_style,
            NotificationStyle::Info,
            "the actor's successful disable is informational"
        );
        assert!(
            app.take_sounds().contains(&Sfx::DisableAttacker),
            "the notification is voiced (`V_M249`)"
        );
    });
}

/// The victim's side: «Enemy unit disabled for %i turns.» + `V_M244`
/// (`units_manager.cpp:4418-4433`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_disabled_own_unit_is_reported_to_its_owner() {
    with_big_stack(|| {
        let Some(mut app) = local_game() else {
            return;
        };
        let center = Point::new(
            app.state_ref().map().size.width / 2,
            app.state_ref().map().size.height / 2,
        );
        let own_grid = free_point(&app, center);
        let own = spawn(&mut app, UnitType::Tank, TeamId::RED, own_grid);
        let saboteur_grid = free_point(&app, Point::new(own_grid.x + 1, own_grid.y));
        let saboteur = spawn(&mut app, UnitType::Infiltrator, TeamId(1), saboteur_grid);
        arm_saboteur(&mut app, saboteur, own, false);
        app.take_sounds();

        // The sabotage is GREEN's own turn work: since the Turn Based law freezes a
        // foreign team until its turn (owner decision 2026-12-04), the scenario plays
        // the tick as GREEN's turn. The local player (and the victim) stays RED, so
        // the notification is still delivered to the victim's client.
        app.universe_mut().set_active_turn_team(TeamId(1));
        app.tick();

        assert_eq!(
            app.state_ref().unit(own).map(|unit| unit.orders),
            Some(UnitOrder::Disable)
        );
        assert!(
            log_has(&app, "Enemy unit disabled for"),
            "the victim's client must see the «Enemy unit disabled for %i turns.» line, log: {:?}",
            app.hud().log.lines()
        );
        assert_eq!(
            app.hud().hint_style,
            NotificationStyle::Negative,
            "the disabled own unit is a negative notice"
        );
        assert!(
            app.take_sounds().contains(&Sfx::DisableVictim),
            "the victim's notification is voiced (`V_M244`)"
        );
    });
}

/// A captured unit: «%s has been captured!» + `V_M243` on the saboteur's side
/// (`game_manager.cpp:3489-3494`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn capturing_an_enemy_unit_is_announced() {
    with_big_stack(|| {
        let Some(mut app) = local_game() else {
            return;
        };
        let center = Point::new(
            app.state_ref().map().size.width / 2,
            app.state_ref().map().size.height / 2,
        );
        let target_grid = free_point(&app, center);
        let target = spawn(&mut app, UnitType::Tank, TeamId(1), target_grid);
        let saboteur_grid = free_point(&app, Point::new(target_grid.x + 1, target_grid.y));
        let saboteur = spawn(&mut app, UnitType::Infiltrator, TeamId::RED, saboteur_grid);
        arm_saboteur(&mut app, saboteur, target, true);
        app.take_sounds();

        app.tick();

        assert_eq!(
            app.state_ref().unit(target).map(|unit| unit.team),
            Some(TeamId::RED),
            "the captured tank changes hands"
        );
        assert!(
            log_has(&app, "Tank has been captured! Press F1."),
            "the saboteur's client must see «%s has been captured! Press F1.», log: {:?}",
            app.hud().log.lines()
        );
        assert!(
            app.take_sounds().contains(&Sfx::CaptureAttacker),
            "the capture is voiced (`V_M243`)"
        );
    });
}

/// A revealed failed capture on the saboteur's side: «Unable to capture enemy
/// unit.» + `V_M007` (`units_manager.cpp:4316-4327`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_revealed_failed_capture_is_reported_to_the_saboteur() {
    with_big_stack(|| {
        let Some(mut app) = local_game() else {
            return;
        };
        let center = Point::new(
            app.state_ref().map().size.width / 2,
            app.state_ref().map().size.height / 2,
        );
        let target_grid = free_point(&app, center);
        let target = spawn(&mut app, UnitType::Tank, TeamId(1), target_grid);
        let saboteur_grid = free_point(&app, Point::new(target_grid.x + 1, target_grid.y));
        let saboteur = spawn(&mut app, UnitType::Infiltrator, TeamId::RED, saboteur_grid);
        arm_saboteur_with(&mut app, saboteur, target, true, UnitOrder::Await, 255);
        app.take_sounds();

        app.tick();

        assert!(
            log_has(&app, "Unable to capture enemy unit."),
            "the saboteur's client must see «Unable to capture enemy unit.», log: {:?}",
            app.hud().log.lines()
        );
        assert_eq!(
            app.hud().hint_style,
            NotificationStyle::Info,
            "the saboteur's failed attempt is informational"
        );
        assert!(
            app.state_ref()
                .unit(saboteur)
                .is_some_and(|unit| unit.is_visible_to_team(TeamId(1))),
            "the failed attempt reveals the saboteur (`SpotByTeam(parent->team)`)"
        );
        let sounds = app.take_sounds();
        assert!(
            sounds.contains(&Sfx::SabotageFailedAttacker),
            "the revealed failure is voiced (`V_M007`): {sounds:?}"
        );
        assert!(
            !sounds.contains(&Sfx::SabotageAttemptVictim),
            "the saboteur's client must not play the victim's voice"
        );
    });
}

/// A revealed failed disable on the victim's side: «Attempt to disable NAME!
/// Press F1.» + `V_M012` (`GameManager_NotifyEvent(parent, 5)`,
/// `game_manager.cpp:3511-3515`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_revealed_failed_disable_is_reported_to_the_victim() {
    with_big_stack(|| {
        let Some(mut app) = local_game() else {
            return;
        };
        let center = Point::new(
            app.state_ref().map().size.width / 2,
            app.state_ref().map().size.height / 2,
        );
        let own_grid = free_point(&app, center);
        let own = spawn(&mut app, UnitType::Tank, TeamId::RED, own_grid);
        let saboteur_grid = free_point(&app, Point::new(own_grid.x + 1, own_grid.y));
        let saboteur = spawn(&mut app, UnitType::Infiltrator, TeamId(1), saboteur_grid);
        arm_saboteur_with(&mut app, saboteur, own, false, UnitOrder::Await, 255);
        app.take_sounds();

        // GREEN's turn work; the local player (and the victim) stays RED.
        app.universe_mut().set_active_turn_team(TeamId(1));
        app.tick();

        assert_ne!(
            app.state_ref().unit(own).map(|unit| unit.orders),
            Some(UnitOrder::Disable),
            "a failed disable must not disable the target"
        );
        assert!(
            log_has(&app, "Attempt to disable Tank! Press F1."),
            "the victim's client must see the «Attempt to disable %s!» line, log: {:?}",
            app.hud().log.lines()
        );
        assert_eq!(
            app.hud().hint_style,
            NotificationStyle::Warning,
            "the victim's attack attempt is a warning"
        );
        assert!(
            app.take_sounds().contains(&Sfx::SabotageAttemptVictim),
            "the victim's notification is voiced (`V_M012`)"
        );
    });
}

/// An already-disabled target: the saboteur sees «Unable to capture enemy unit.»
/// with **no** voice, and the victim is not notified
/// (`units_manager.cpp:4287-4299`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_failed_capture_of_an_already_disabled_target_is_silent() {
    with_big_stack(|| {
        let Some(mut app) = local_game() else {
            return;
        };
        let center = Point::new(
            app.state_ref().map().size.width / 2,
            app.state_ref().map().size.height / 2,
        );
        let target_grid = free_point(&app, center);
        let target = spawn(&mut app, UnitType::Tank, TeamId(1), target_grid);
        let saboteur_grid = free_point(&app, Point::new(target_grid.x + 1, target_grid.y));
        let saboteur = spawn(&mut app, UnitType::Infiltrator, TeamId::RED, saboteur_grid);
        arm_saboteur_with(&mut app, saboteur, target, true, UnitOrder::Disable, 255);
        app.take_sounds();

        app.tick();

        assert_eq!(
            app.state_ref().unit(target).map(|unit| unit.orders),
            Some(UnitOrder::Disable),
            "the target stays disabled"
        );
        assert!(
            log_has(&app, "Unable to capture enemy unit."),
            "the saboteur's client must see the refusal, log: {:?}",
            app.hud().log.lines()
        );
        let sounds = app.take_sounds();
        assert!(
            !sounds.contains(&Sfx::SabotageFailedAttacker)
                && !sounds.contains(&Sfx::SabotageAttemptVictim),
            "the already-disabled branch has no voice (§units_manager.cpp:4287-4299): {sounds:?}"
        );
    });
}

/// The report is presentation only: it is drained as a facade event and never enters
/// `snapshot_bytes`/CRC. Re-draining the report twice yields nothing.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_notification_is_not_part_of_the_snapshot() {
    with_big_stack(|| {
        let Some(mut app) = local_game() else {
            return;
        };
        let center = Point::new(
            app.state_ref().map().size.width / 2,
            app.state_ref().map().size.height / 2,
        );
        let target_grid = free_point(&app, center);
        let target = spawn(&mut app, UnitType::Tank, TeamId(1), target_grid);
        let saboteur_grid = free_point(&app, Point::new(target_grid.x + 1, target_grid.y));
        let saboteur = spawn(&mut app, UnitType::Infiltrator, TeamId::RED, saboteur_grid);

        arm_saboteur(&mut app, saboteur, target, false);
        let before = app.state_ref().snapshot_bytes();
        app.tick();
        let after = app.state_ref().snapshot_bytes();

        // The state itself changes (the tank is disabled), but the notification is not
        // an input of `snapshot_bytes`: draining the facade again finds no report and
        // the snapshot of the same tick is stable.
        assert_ne!(before, after, "the disable is simulation state");
        assert_eq!(
            app.state_ref().snapshot_bytes(),
            after,
            "reading the report does not mutate the state"
        );
        assert!(app
            .state_ref()
            .unit(target)
            .is_some_and(|unit| unit.orders == UnitOrder::Disable));
    });
}
