//! Unit tests of [`SelectedUnitSounds`] — the selected-unit idle/engine/building/turret
//! sounds (`GameManager_MenuUnitSelect`, `UnitInfo::Move`/`MoveFinished`,
//! `units_manager.cpp:2817-2872`).
//!
//! The expected resources come from `SC_UNITS` (`data/unit_sfx.json`), e.g. `TANK1` for
//! the tank at rest, `TANK5` for its engine, `TANK7` for its stop and `GEN_TRRT` — the
//! default, transient turret sound every unit without its own one plays.

use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::game::UnitSoundKind;
use max_core::geo::PathStep;
use max_core::unit::{GroundPath, UnitId, UnitPath};
use max_core::universe::StateRef;

use super::SelectedUnitSounds;
use crate::{App, AppConfig};

/// A bare application with one RED tank on (10,10).
fn tank_app() -> (App, UnitId) {
    let mut app = App::new(AppConfig::default().with_screen(512, 384));
    let tank = app
        .universe
        .spawn_unit(
            UnitType::Tank,
            max_core::team::TeamId::RED,
            Point::new(10, 10),
            0,
        )
        .expect("tank");

    (app, tank)
}

/// Gives the unit a ground route with `steps` steps left — the drive/stop source
/// (`UnitPath::remaining_steps`).
fn set_route(app: &mut App, unit: UnitId, steps: u32) {
    let mut info = app.state_ref().unit(unit).cloned().expect("unit");
    info.path = Some(UnitPath::Ground(GroundPath {
        end_x: 10 + steps as i16,
        end_y: 10,
        step_index: 0,
        steps: vec![PathStep { x: 1, y: 0 }; steps as usize],
    }));
    info.speed = 8;
    app.universe.write_unit(unit, info);
}

fn clip_tags(sounds: &[crate::sfx::CombatSfx]) -> Vec<&'static str> {
    sounds.iter().map(|sound| sound.tag).collect()
}

/// The tank at rest plays its idle sound (`TANK1`) once when selected
/// (`GameManager_MenuUnitSelect`, `game_manager.cpp:7226-7239`), the engine starts once
/// per drive (`TANK5`), the stop follows on the last step (`TANK7`,
/// `unitinfo.cpp:1749-1758`), and the end of the route returns to idle
/// (`UnitInfo::MoveFinished`, `unitinfo.cpp:3654-3660`) — one clip per change, no
/// overlap.
#[test]
fn the_selected_unit_idles_drives_and_stops_like_the_oracle() {
    let (mut app, tank) = tank_app();
    let mut sounds = SelectedUnitSounds::default();

    // The unit is selected while it stands: idle (`SFX_TYPE_IDLE`).
    assert_eq!(
        clip_tags(&sounds.update(app.state_ref(), Some(tank))),
        vec!["TANK1"]
    );

    // The same state again: a persistent sound is not restarted
    // (`sound_manager.cpp:431-433`).
    assert!(sounds.update(app.state_ref(), Some(tank)).is_empty());

    // A route with three steps: drive.
    set_route(&mut app, tank, 3);
    assert_eq!(clip_tags(&sounds.update(app.state_ref(), Some(tank))), vec!["TANK5"]);

    // The same route again: the engine loop is not restarted.
    assert!(sounds.update(app.state_ref(), Some(tank)).is_empty());

    // One step left — `IsEndStep`: stop.
    set_route(&mut app, tank, 1);
    assert_eq!(clip_tags(&sounds.update(app.state_ref(), Some(tank))), vec!["TANK7"]);

    // The route is over (`path = None`): `MoveFinished` returns the engine to idle.
    let mut info = app.state_ref().unit(tank).cloned().expect("tank");
    info.path = None;
    app.universe.write_unit(tank, info);
    assert_eq!(clip_tags(&sounds.update(app.state_ref(), Some(tank))), vec!["TANK1"]);
    assert!(
        sounds.update(app.state_ref(), Some(tank)).is_empty(),
        "the idle loop is not restarted"
    );
}

/// A unit whose speed is spent mid-route stops (`SFX_TYPE_STOP`, `unitinfo.cpp:1750`)
/// and returns to idle when the route is cleared (`UnitInfo::MoveFinished`).
#[test]
fn a_stopped_route_ends_with_stop_then_idle() {
    let (mut app, tank) = tank_app();
    let mut sounds = SelectedUnitSounds::default();

    set_route(&mut app, tank, 3);
    assert_eq!(clip_tags(&sounds.update(app.state_ref(), Some(tank))), vec!["TANK5"]);

    // `speed == 0` — the oracle takes the stop branch even with the route left.
    let mut info = app.state_ref().unit(tank).cloned().expect("tank");
    info.speed = 0;
    app.universe.write_unit(tank, info);
    assert_eq!(clip_tags(&sounds.update(app.state_ref(), Some(tank))), vec!["TANK7"]);

    // The emergency stop clears the route: `MoveFinished` → idle.
    let mut info = app.state_ref().unit(tank).cloned().expect("tank");
    info.path = None;
    app.universe.write_unit(tank, info);
    assert_eq!(clip_tags(&sounds.update(app.state_ref(), Some(tank))), vec!["TANK1"]);
}

/// A persistent sound taken from `default_sound_effects` is freed instead of played
/// (`sound_manager.cpp:431-435`: `is_default && !is_transient`).
#[test]
fn a_default_drive_sound_is_not_played() {
    let (mut app, _tank) = tank_app();
    let default_type = UnitType::ALL
        .iter()
        .copied()
        .find(|unit_type| {
            crate::sfx::unit_sound(*unit_type, UnitSoundKind::Drive)
                .is_some_and(|info| info.is_default)
        })
        .expect("a type with the default engine sound");

    let unit = app
        .universe
        .spawn_unit(default_type, max_core::team::TeamId::RED, Point::new(12, 10), 0)
        .expect("unit");
    set_route(&mut app, unit, 3);

    let mut sounds = SelectedUnitSounds::default();

    assert!(
        sounds.update(app.state_ref(), Some(unit)).is_empty(),
        "{default_type:?} has no engine sound of its own"
    );
}

/// The builder loop starts once when the order enters `BUILD_IN_PROGRESS`
/// (`units_manager.cpp:2856-2872`) — and only with a unit-specific sound. Selecting a
/// builder that is neither moving nor working plays its idle sound
/// (`GameManager_MenuUnitSelect`, `game_manager.cpp:7226-7239`).
#[test]
fn the_building_sound_starts_once_per_build() {
    let (mut app, _tank) = tank_app();
    let builder = app
        .universe
        .spawn_unit(
            UnitType::Constructor,
            max_core::team::TeamId::RED,
            Point::new(14, 10),
            0,
        )
        .expect("constructor");
    let idle = crate::sfx::unit_sound(UnitType::Constructor, UnitSoundKind::Idle)
        .expect("the constructor has an idle sound");
    let expected = crate::sfx::unit_sound(UnitType::Constructor, UnitSoundKind::Building)
        .expect("the constructor has a building sound");
    assert!(
        !expected.is_default,
        "the builder must define its own work sound"
    );

    let mut sounds = SelectedUnitSounds::default();
    let order = |app: &mut App, order: UnitOrder, state: UnitOrderState| {
        app.universe.set_order(builder, order, state);
    };

    // At rest before the build starts: idle (the selection sound).
    order(&mut app, UnitOrder::Build, UnitOrderState::InProgress);
    assert_eq!(
        clip_tags(&sounds.update(app.state_ref(), Some(builder))),
        vec![idle.tag]
    );

    // `Build` + `BUILD_IN_PROGRESS`: the work loop starts (`SFX_TYPE_BUILDING`).
    order(&mut app, UnitOrder::Build, UnitOrderState::BuildInProgress);
    assert_eq!(
        clip_tags(&sounds.update(app.state_ref(), Some(builder))),
        vec![expected.tag]
    );

    // Still building on the next tick: the loop is not restarted.
    assert!(sounds.update(app.state_ref(), Some(builder)).is_empty());
}

/// `SFX_TYPE_TURRET` at the transition into `ORDER_STATE_ATTACK_BEGINNING`
/// (`units_manager.cpp:2817-2822`); the sound is transient, so the default `GEN_TRRT`
/// plays when the type has none of its own. The unit waits at rest first, so selecting
/// it plays the idle clip (`GameManager_MenuUnitSelect`).
#[test]
fn the_turret_sound_plays_at_attack_beginning() {
    let (mut app, tank) = tank_app();
    let idle = crate::sfx::unit_sound(UnitType::Tank, UnitSoundKind::Idle)
        .expect("the tank idle sound");
    let expected = crate::sfx::unit_sound(UnitType::Tank, UnitSoundKind::Turret)
        .expect("the turret sound");

    let mut sounds = SelectedUnitSounds::default();

    app.universe
        .set_order(tank, UnitOrder::MoveToAttack, UnitOrderState::InProgress);
    assert_eq!(
        clip_tags(&sounds.update(app.state_ref(), Some(tank))),
        vec![idle.tag]
    );

    app.universe
        .set_order(tank, UnitOrder::MoveToAttack, UnitOrderState::AttackBeginning);
    assert_eq!(
        clip_tags(&sounds.update(app.state_ref(), Some(tank))),
        vec![expected.tag]
    );

    // The same state on the next tick: no second turret sound.
    assert!(sounds.update(app.state_ref(), Some(tank)).is_empty());
}

/// An aircraft has no step list (`AirPath` is one segment): the oracle plays
/// `SFX_TYPE_DRIVE` while `m_length != 1` and `SFX_TYPE_STOP` on the last cell crossing
/// (`airpath.cpp:214-216`/`:265-267`) — the port uses the segment's end cell for the
/// same transition.
#[test]
fn an_aircraft_drives_until_the_last_cell() {
    let (mut app, _tank) = tank_app();
    let plane = app
        .universe
        .spawn_unit(
            UnitType::Fighter,
            max_core::team::TeamId::RED,
            Point::new(14, 14),
            0,
        )
        .expect("fighter");

    let mut info = app.state_ref().unit(plane).cloned().expect("fighter");
    info.path = Some(UnitPath::Air(max_core::unit::AirPath {
        end_x: 20,
        end_y: 14,
        ..Default::default()
    }));
    info.speed = 8;
    app.universe.write_unit(plane, info);

    let mut sounds = SelectedUnitSounds::default();
    let drive = crate::sfx::unit_sound(UnitType::Fighter, UnitSoundKind::Drive)
        .expect("fighter drive");

    assert_eq!(
        clip_tags(&sounds.update(app.state_ref(), Some(plane))),
        vec![drive.tag],
        "the engine runs while the aircraft is away from the segment end"
    );

    // The last cell of the segment: stop.
    let mut info = app.state_ref().unit(plane).cloned().expect("fighter");
    info.grid = Point::new(20, 14);
    app.universe.write_unit(plane, info);

    let stop = crate::sfx::unit_sound(UnitType::Fighter, UnitSoundKind::Stop)
        .expect("fighter stop");
    assert_eq!(
        clip_tags(&sounds.update(app.state_ref(), Some(plane))),
        vec![stop.tag]
    );
}

/// The state is per selection: switching the selected unit resets the persistent kind,
/// so the next engine start of the new unit is played (`GameManager_MenuUnitSelect` →
/// `PlaySfx(unit, SFX_TYPE_INVALID)`).
#[test]
fn a_selection_change_restarts_the_engine_state() {
    let (mut app, tank) = tank_app();
    let other = app
        .universe
        .spawn_unit(UnitType::Tank, max_core::team::TeamId::RED, Point::new(12, 10), 0)
        .expect("second tank");

    set_route(&mut app, tank, 3);
    set_route(&mut app, other, 3);

    let mut sounds = SelectedUnitSounds::default();
    assert_eq!(clip_tags(&sounds.update(app.state_ref(), Some(tank))), vec!["TANK5"]);

    // Selecting the other moving tank plays its start clip again.
    assert_eq!(clip_tags(&sounds.update(app.state_ref(), Some(other))), vec!["TANK5"]);

    // No selection at all clears the state.
    assert!(sounds.update(app.state_ref(), None).is_empty());
}

/// The state machine only reads the simulation: the snapshot of the tick is unchanged
/// (`StateRef` is a read-only view; nothing here is part of the CRC).
#[test]
fn the_sound_state_does_not_touch_the_simulation() {
    let (mut app, tank) = tank_app();
    set_route(&mut app, tank, 3);

    let before = app.state_ref().snapshot_bytes();
    let mut sounds = SelectedUnitSounds::default();
    let _: Vec<crate::sfx::CombatSfx> = sounds.update(app.state_ref(), Some(tank));
    let after = app.state_ref().snapshot_bytes();

    assert_eq!(before, after, "the frame sound state never writes the state");
}

/// `StateRef` is used through [`App::state_ref`] in these tests; keep the import used.
fn _state_ref_is_public(state: StateRef<'_>) {
    let _ = state.turn_counter();
}
