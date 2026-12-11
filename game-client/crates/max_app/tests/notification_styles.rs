//! The three owner notification styles (owner decision 2026-12-11) on the real
//! in-game frame.
//!
//! The classes are driven by the **event** side, not by a style argument at the
//! call site:
//!
//! * a warning — the radar notice `GameManager_NotifyEvent(unit, 0)`
//!   (`game_manager.cpp:3458-3470`);
//! * an informational notice — a successful sabotage against an enemy
//!   (`GameManager_NotifyEvent(parent, 2 | 3)`, `game_manager.cpp:3489-3501`);
//! * a negative notice — the victim of a hit (`GameManager_NotifyEvent(unit, 1)`,
//!   `game_manager.cpp:3473-3487`).
//!
//! The frame part renders the real in-game screen (`App::render_frame`: map,
//! chrome, panels and the message box) and pins the per-frame blend: the box
//! corner must equal the untouched frame pixel blended with the class tint.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::hud::NoticeKind;
use max_app::panels::NotificationStyle;
use max_app::{App, AppConfig, LocalSetup};
use max_core::access;
use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::game::PLAYER_TEAM_COUNT;
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;
use max_core::TeamClan;
use max_render::buffer::RgbaBuffer;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn app_with_assets() -> Option<App> {
    let data = repo_path("origins/max-original");
    let assets = repo_path("tests/fixtures/assets");

    if !data.join("MAX.RES").is_file() || !assets.join("PATCHES.RES").is_file() {
        eprintln!("notification_styles: game data is missing next to the repository");
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(&data)
        .with_assets_dir(&assets);
    let mut app = App::new(config);
    app.init_assets().expect("game assets");

    Some(app)
}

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

/// Saves a real in-game frame to `qa/out/notification-styles/` (gitignored), so the
/// three styles can be inspected with the eyes.
fn save_frame(frame: &RgbaBuffer, name: &str) {
    let dir = repo_path("qa/out/notification-styles");
    let _ = std::fs::create_dir_all(&dir);
    let image = max_app::qa::png::Image::from_rgba(frame.width(), frame.height(), frame.pixels());
    let _ = max_app::qa::png::write(dir.join(format!("{name}.png")), &image);
}

/// The radar notice is the warning class:
/// `GameManager_NotifyEvent(unit, 0)` → «Enemy %s in radar range.»
#[test]
fn enemy_spotted_is_a_warning() {
    let mut universe = GameUniverse::with_setup(
        GameUniverse::default().snapshot().map().clone(),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );
    universe.set_player_team(TeamId::RED);

    let mover = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("RED tank");
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(25, 20), 0)
        .expect("GREEN tank");

    let mut enemy_unit = universe.snapshot().unit(enemy).cloned().expect("enemy");
    enemy_unit.visible_to_team = [false; PLAYER_TEAM_COUNT + 1];
    universe.write_unit(enemy, enemy_unit);

    let mut app = App::new(AppConfig::default());
    app.adopt_universe(universe);

    // The radar scan reaches the enemy on the next simulation cell.
    app.update_visual_units(1.0 / 60.0);
    let mut unit = app.state_ref().unit(mover).cloned().expect("unit");
    unit.grid = Point::new(unit.grid.x + 1, unit.grid.y);
    max_core::unit_order::update_grid_position(&mut unit);
    app.universe_mut().write_unit(mover, unit);
    app.tick();

    assert_eq!(
        app.hud().hint.as_deref(),
        Some("Enemy Tank in radar range.")
    );
    assert_eq!(
        app.hud().hint_style,
        NotificationStyle::Warning,
        "an enemy spotted is a warning"
    );
}

/// A sabotaged **enemy** unit is informational for the saboteur; the same event on
/// the saboteur's own unit is negative for the victim.
#[test]
fn sabotage_is_informational_for_the_actor_and_negative_for_the_victim() {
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
        app.tick();

        assert_eq!(
            app.hud().hint_style,
            NotificationStyle::Info,
            "the actor's disable is informational"
        );

        // The same report on the victim's client (player RED owns the target).
        let own_grid = free_point(&app, center);
        let own = spawn(&mut app, UnitType::Tank, TeamId::RED, own_grid);
        let enemy_saboteur_grid = free_point(&app, Point::new(own_grid.x + 1, own_grid.y));
        let enemy_saboteur = spawn(
            &mut app,
            UnitType::Infiltrator,
            TeamId(1),
            enemy_saboteur_grid,
        );
        arm_saboteur(&mut app, enemy_saboteur, own, false);
        app.universe_mut().set_active_turn_team(TeamId(1));
        app.tick();

        assert_eq!(
            app.hud().hint_style,
            NotificationStyle::Negative,
            "the victim's disabled unit is negative"
        );
    });
}

/// The victim of a hit: `%s under attack!` (and, with one hit left,
/// `%s has been destroyed!`) — the negative class.
#[test]
fn an_attacked_unit_is_a_negative_notice() {
    with_big_stack(|| {
        let Some(mut app) = duel(TeamId::RED, TeamId::RED, TeamId(1), 24) else {
            return;
        };

        tick_until_log(&mut app, "under attack");
        assert!(
            app.hud()
                .log
                .lines()
                .iter()
                .any(|line| line.contains("under attack")),
            "the victim sees «%s under attack!»: {:?}",
            app.hud().log.lines()
        );
        assert_eq!(
            app.hud().hint_style,
            NotificationStyle::Warning,
            "«under attack» is a warning: the unit is still alive"
        );

        let Some(mut app) = duel(TeamId::RED, TeamId::RED, TeamId(1), 1) else {
            return;
        };
        tick_until_log(&mut app, "has been destroyed");
        assert!(
            app.hud()
                .log
                .lines()
                .iter()
                .any(|line| line.contains("has been destroyed")),
            "a destroyed victim sees «%s has been destroyed!»: {:?}",
            app.hud().log.lines()
        );
        assert_eq!(app.hud().hint_style, NotificationStyle::Negative);
    });
}

/// A **visible enemy** destroyed by the player: `Enemy %s at [x,y] destroyed.` —
/// the informational class.
#[test]
fn a_destroyed_enemy_is_an_informational_notice() {
    with_big_stack(|| {
        let Some(mut app) = duel(TeamId::RED, TeamId::GREEN, TeamId::RED, 1) else {
            return;
        };

        tick_until_log(&mut app, "] destroyed.");
        let hint = app.hud().hint.clone().unwrap_or_default();
        assert!(
            hint.starts_with("Enemy Tank at [") && hint.ends_with("] destroyed."),
            "the third-party report, got {hint:?}"
        );
        assert_eq!(app.hud().hint_style, NotificationStyle::Info);
    });
}

/// A target and a shooter one cell east, in a plain universe (no assets needed):
/// the simulation reports the hit to the local player `player`.
fn duel(
    player: TeamId,
    target_team: TeamId,
    shooter_team: TeamId,
    target_hits: u16,
) -> Option<App> {
    let mut universe = GameUniverse::default();
    universe.set_player_team(player);
    universe.set_active_turn_team(shooter_team);
    // A local simulation step, not a lockstep network turn (`Remote_IsNetworkGame`).
    universe.set_network_game(false);
    universe.team_mut(player)?.team_type = TeamKind::Player;
    universe.team_mut(shooter_team)?.team_type = TeamKind::Computer;
    // A spawned unit takes its attributes from the team's current values.
    *universe.team_units_mut(player)? = TeamUnits::with_clan(TeamClan::Random);
    *universe.team_units_mut(shooter_team)? = TeamUnits::with_clan(TeamClan::Random);
    if target_team != player && target_team != shooter_team {
        *universe.team_units_mut(target_team)? = TeamUnits::with_clan(TeamClan::Random);
    }

    let target = universe
        .spawn_unit(
            UnitType::Tank,
            target_team,
            Point::new(20, 20),
            access::unit_type_flags(UnitType::Tank),
        )
        .expect("target");
    let shooter = universe
        .spawn_unit(
            UnitType::Tank,
            shooter_team,
            Point::new(21, 20),
            access::unit_type_flags(UnitType::Tank),
        )
        .expect("shooter");

    // Both units are already known to every team: the scenario is about the combat
    // notice, not about a radar ping that would overwrite the hint afterwards.
    for id in [target, shooter] {
        if let Some(unit) = universe.unit_mut(id) {
            for team in 0..=PLAYER_TEAM_COUNT {
                unit.set_visible_to_team(TeamId(team as u8), true);
            }
        }
    }

    {
        let mut target_unit = universe.snapshot().unit(target)?.clone();
        target_unit.hits = target_hits;
        target_unit.set_visible_to_team(player, true);
        universe.write_unit(target, target_unit);
    }

    let mut data = universe.snapshot().order_data(shooter);
    data.fire_on = Point::new(20, 20);
    data.move_to = Point::new(20, 20);
    universe.set_order_data(shooter, data);
    universe.set_order(shooter, UnitOrder::Fire, UnitOrderState::Init);

    let mut app = App::new(AppConfig::default());
    app.adopt_universe(universe);

    Some(app)
}

fn tick_until_log(app: &mut App, needle: &str) {
    for _ in 0..60 {
        app.tick();
        if app
            .hud()
            .log
            .lines()
            .iter()
            .any(|line| line.contains(needle))
        {
            return;
        }
    }
}

/// The three styles on the real in-game screen: the box corner is the untouched
/// frame pixel blended with the class tint, the label uses the class colour, and
/// the frames land in `qa/out/notification-styles/`.
#[test]
fn frame_shows_the_three_notification_styles() {
    with_big_stack(|| {
        let Some(mut app) = local_game() else {
            return;
        };
        let area = max_render::layout::MAIN_MAP;
        let corner = (area.ulx, area.uly + 10);

        // The turn-start announcement is a notice too: clear it for a clean baseline.
        app.hud_mut().clear_hint();
        let baseline = app.render_frame();
        let under = baseline.get(corner.0, corner.1).expect("map pixel");

        let cases = [
            (
                "negative",
                NoticeKind::OwnUnitDestroyed,
                "Tank has been destroyed! Press F1.",
            ),
            (
                "info",
                NoticeKind::EnemyUnitCaptured,
                "Tank has been captured! Press F1.",
            ),
            (
                "warning",
                NoticeKind::EnemySpotted,
                "Enemy Tank in radar range.",
            ),
        ];

        for (name, kind, text) in cases {
            app.hud_mut().set_notice(text, kind);
            let frame = app.render_frame();
            let style = kind.style();

            assert_eq!(
                frame.get(corner.0, corner.1),
                Some(style.blend(under)),
                "{name}: the box corner is the frame blended with the class tint"
            );

            let label = style.text();
            let label_pixels = frame
                .pixels()
                .chunks_exact(4)
                .filter(|pixel| pixel[0] == label.r && pixel[1] == label.g && pixel[2] == label.b)
                .count();
            assert!(
                label_pixels > 0,
                "{name}: the class label colour over the tint"
            );

            save_frame(&frame, name);
        }

        assert_eq!(
            NotificationStyle::Negative.tint(),
            max_render::buffer::Rgba::rgb(200, 41, 9)
        );
        assert_eq!(
            NotificationStyle::Info.tint(),
            max_render::buffer::Rgba::rgb(24, 24, 24)
        );
        assert_eq!(
            NotificationStyle::Warning.tint(),
            max_render::buffer::Rgba::rgb(245, 176, 39)
        );
        assert_eq!(
            NotificationStyle::Warning.text(),
            max_render::buffer::Rgba::WHITE
        );
    });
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
        .spawn_unit(unit_type, team, grid, access::unit_type_flags(unit_type))
        .unwrap_or_else(|| panic!("{unit_type:?} spawned"))
}

fn arm_saboteur(app: &mut App, saboteur: UnitId, target: UnitId, steal: bool) {
    let team = app.state_ref().unit(saboteur).expect("saboteur").team;
    {
        let unit = app.universe_mut().unit_mut(target).expect("target");
        unit.set_visible_to_team(team, true);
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
    unit.stealth_dice_roll = 0;
    unit.shots = 1;
    unit.experience = 0;
}
