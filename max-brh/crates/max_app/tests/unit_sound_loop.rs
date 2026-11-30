//! The persistent unit sound loop (`idle`/`drive`/`building`) and its positional
//! volume вЂ” the integration contract of `SoundManager::PlaySfx`/`UpdateSfxPosition`.
//!
//! Oracle:
//! * `SoundManager::PlaySfx(UnitInfo*, SfxType)` (`sound_manager.cpp:413-494`):
//!   `sfx_types.infinite_looping` в†’ `loop_count = -1` (`:468`), the persistent slot
//!   `m_sfx` is replaced on every kind change (`:783-789`);
//! * `SoundManager::UpdateSfxPosition` (`:496-539`): the gain is
//!   `volume_2 * GetDistanceAttenuation * GetZoomAttenuation` from the unit cell and
//!   the map-view center in cells.
//!
//! The clips are preloaded into the mock player and the real game directory is never
//! needed: the resource tags come from `SC_UNITS` (`data/unit_sfx.json`).

use std::sync::{Arc, Mutex};

use max_app::audio::{AudioBackend, AudioPlayer};
use max_app::sfx::CameraAttenuation;
use max_app::{App, AppConfig};
use max_assets::WavClip;
use max_core::enums::UnitType;
use max_core::geo::{PathStep, Point};
use max_core::unit::{GroundPath, UnitId, UnitPath};

/// One call of the backend, in order.
#[derive(Debug, Clone, PartialEq)]
enum Call {
    /// A one-shot clip (`play_scaled` with `Mode::Once`).
    Once(f32),
    /// A new unit loop voice.
    Loop(f32),
    /// The gain of the running unit loop was re-applied.
    Gain(f32),
    /// The unit loop voice was stopped.
    Stop,
}

#[derive(Debug, Default)]
struct MockBackend {
    calls: Arc<Mutex<Vec<Call>>>,
}

impl AudioBackend for MockBackend {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn play(&mut self, _clip: Arc<WavClip>, _mode: max_app::audio::PlayMode) -> Result<(), String> {
        Ok(())
    }

    fn play_scaled(
        &mut self,
        _clip: Arc<WavClip>,
        mode: max_app::audio::PlayMode,
        gain: f32,
    ) -> Result<(), String> {
        if mode == max_app::audio::PlayMode::Loop {
            self.calls.lock().expect("lock").push(Call::Loop(gain));
        } else {
            self.calls.lock().expect("lock").push(Call::Once(gain));
        }

        Ok(())
    }

    fn play_unit_loop(&mut self, _clip: Arc<WavClip>, gain: f32) -> Result<(), String> {
        self.calls.lock().expect("lock").push(Call::Loop(gain));

        Ok(())
    }

    fn set_unit_loop_gain(&mut self, gain: f32) {
        self.calls.lock().expect("lock").push(Call::Gain(gain));
    }

    fn stop_unit_loop(&mut self) {
        self.calls.lock().expect("lock").push(Call::Stop);
    }
}

fn clip() -> WavClip {
    WavClip {
        sample_rate: 22050,
        channels: 1,
        samples: vec![1, 2, 3],
    }
}

fn player() -> (AudioPlayer, Arc<Mutex<Vec<Call>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut player = AudioPlayer::with_backend(Box::new(MockBackend {
        calls: calls.clone(),
    }));

    // The unit sounds of a tank: idle (`TANK1`), engine (`TANK5`), stop (`TANK7`).
    for tag in ["TANK1", "TANK5", "TANK7"] {
        player.preload(tag, clip());
    }

    (player, calls)
}

/// A tank on (10,10) with the camera centered on it.
fn app_with_tank() -> (App, UnitId) {
    let mut app = App::new(AppConfig::default().with_screen(512, 384));
    let tank = app
        .universe_mut()
        .spawn_unit(
            UnitType::Tank,
            max_core::team::TeamId::RED,
            Point::new(10, 10),
            0,
        )
        .expect("tank");
    app.viewport_mut().center_on_grid(10, 10);

    (app, tank)
}

fn set_route(app: &mut App, unit: UnitId, steps: u32) {
    let mut info = app.state_ref().unit(unit).cloned().expect("unit");
    info.path = Some(UnitPath::Ground(GroundPath {
        end_x: 10 + steps as i16,
        end_y: 10,
        step_index: 0,
        steps: vec![PathStep { x: 1, y: 0 }; steps as usize],
    }));
    info.speed = 8;
    app.universe_mut().write_unit(unit, info);
}

/// One simulated frame of the frame-level sound drain (`main.rs` calls both).
fn frame(app: &mut App, player: &mut AudioPlayer) {
    app.collect_selected_unit_sounds();
    app.present_combat_audio(player);
}

/// The loop of the tank on the camera center, with the gain of the current frame.
fn expected_gain(app: &App, grid: Point, table_volume: f32) -> f32 {
    CameraAttenuation::for_viewport(app.viewport()).volume(grid) * table_volume
}

/// Selecting the tank starts its idle loop **once** (`PlayMode::Loop`), the loop is
/// not restarted on the next frames вЂ” only its gain is re-applied вЂ” and a drive
/// replaces it with the engine loop (`sound_manager.cpp:468/783-789`).
#[test]
fn idle_and_drive_loop_until_the_kind_changes() {
    let (mut app, tank) = app_with_tank();
    let (mut player, calls) = player();

    app.select_unit(Some(tank));
    frame(&mut app, &mut player);

    assert_eq!(player.unit_loop_name(), Some("TANK1"));
    let idle_gain = expected_gain(&app, Point::new(10, 10), 0.2);
    assert_eq!(*calls.lock().expect("lock"), vec![Call::Loop(idle_gain)]);

    // The next frame: the same loop keeps sounding, only the positional gain is
    // refreshed (`UpdateSfxPosition`), no new loop voice.
    frame(&mut app, &mut player);
    assert_eq!(
        calls.lock().expect("lock").as_slice(),
        &[Call::Loop(idle_gain), Call::Gain(idle_gain)]
    );

    // A drive (`SFX_TYPE_DRIVE`, `infinite_looping`) replaces the idle loop.
    set_route(&mut app, tank, 3);
    frame(&mut app, &mut player);

    assert_eq!(player.unit_loop_name(), Some("TANK5"));
    let drive_gain = expected_gain(&app, Point::new(10, 10), 0.5);
    let last = calls.lock().expect("lock").last().expect("a call").clone();
    assert_eq!(last, Call::Loop(drive_gain));
}

/// The stop is persistent but **not** `infinite_looping`: it plays once and the
/// engine loop is stopped (`sound_manager.cpp:468`), then the idle loop returns.
#[test]
fn stop_plays_once_and_ends_the_loop() {
    let (mut app, tank) = app_with_tank();
    let (mut player, calls) = player();

    set_route(&mut app, tank, 3);
    app.select_unit(Some(tank));
    frame(&mut app, &mut player);
    assert_eq!(player.unit_loop_name(), Some("TANK5"));

    // One step left: stop в†’ a one-shot clip, the loop voice stops.
    set_route(&mut app, tank, 1);
    frame(&mut app, &mut player);

    assert_eq!(player.unit_loop_name(), None, "stop is not a loop");
    let calls = calls.lock().expect("lock").clone();
    assert!(
        calls
            .iter()
            .any(|call| matches!(call, Call::Once(gain) if (*gain - 0.5).abs() < 0.01)),
        "the stop clip plays once: {calls:?}"
    );

    // The route is cleared: `MoveFinished` returns the idle loop.
    let mut info = app.state_ref().unit(tank).cloned().expect("tank");
    info.path = None;
    app.universe_mut().write_unit(tank, info);
    frame(&mut app, &mut player);
    assert_eq!(player.unit_loop_name(), Some("TANK1"));
}

/// Deselecting stops the loop voice (`GameManager_MenuUnitSelect` в†’
/// `PlaySfx(unit, SFX_TYPE_INVALID)`), and selecting again restarts it.
#[test]
fn deselecting_stops_the_loop() {
    let (mut app, tank) = app_with_tank();
    let (mut player, calls) = player();

    app.select_unit(Some(tank));
    frame(&mut app, &mut player);
    assert_eq!(player.unit_loop_name(), Some("TANK1"));

    app.select_unit(None);
    frame(&mut app, &mut player);

    assert_eq!(player.unit_loop_name(), None);
    assert!(calls.lock().expect("lock").contains(&Call::Stop));

    // Selecting the same tank again restarts the loop (the selection moved).
    app.select_unit(Some(tank));
    frame(&mut app, &mut player);
    assert_eq!(player.unit_loop_name(), Some("TANK1"));
}

/// The gain of a running loop follows the camera: it is halved 56 cells away and
/// silenced at the 112-cell attenuation range (`sound_manager.cpp:853-857`), and
/// the zoom attenuation applies below level 32 (`:859-870`).
#[test]
fn the_loop_gain_is_attenuated_by_the_camera_distance() {
    let (mut app, tank) = app_with_tank();
    let (mut player, _calls) = player();

    app.select_unit(Some(tank));
    frame(&mut app, &mut player);
    let near = player.unit_loop_gain();
    assert!(near > 0.0);

    // 56 cells to the right: half the volume, and the loop is **not** restarted вЂ”
    // `UpdateSfxPosition` keeps the same sample and only sets its volume.
    app.viewport_mut().center_on_grid(66, 10);
    frame(&mut app, &mut player);
    let far = player.unit_loop_gain();
    assert_eq!(player.unit_loop_name(), Some("TANK1"));
    assert!(
        (far - near * 0.5).abs() < 1e-6,
        "56 cells away must halve the loop gain: {near} в†’ {far}"
    );

    // 112 cells from the camera center: the attenuation range ends in silence, while
    // the sample itself keeps running.
    let mut info = app.state_ref().unit(tank).cloned().expect("tank");
    info.grid = Point::new(178, 10);
    app.universe_mut().write_unit(tank, info);
    frame(&mut app, &mut player);
    assert_eq!(player.unit_loop_gain(), 0.0);
    assert_eq!(player.unit_loop_name(), Some("TANK1"));
}
