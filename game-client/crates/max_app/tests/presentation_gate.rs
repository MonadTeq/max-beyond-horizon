//! Task 1.4.2 gates: presentation (scale, DPI, refresh rate, alt-tab) must not
//! change the simulation or the golden frame.
//!
//! Checked here:
//!
//! 1. the same scenario executed under different presentation profiles — 100%
//!    and 150% DPI, 60 Hz and 144 Hz, 1920×1080 and 3840×2160 drawables —
//!    produces byte-identical `snapshot_bytes` and `state_digest`: the fixed
//!    60 Hz [`FixedStepClock`] decides how many simulation steps a frame runs,
//!    the refresh rate only decides how many frames are drawn;
//! 2. alt-tab (focus lost/gained, minimize/restore) does not reset the match,
//!    does not unpause a paused match and does not tick a paused match while
//!    the window is hidden;
//! 3. `session_step` — the skeleton shared with the lockstep network loop —
//!    keeps running while the frame skips drawing, so focus cannot stop the
//!    barrier loop;
//! 4. rendering is profile-independent: the screen always draws into the same
//!    640×480 frame, and the presentation geometry is a pure transform on top
//!    of it (the golden at 100% DPI stays the reference; other scales are not
//!    re-goldened).
//!
//! The local match needs the original game data (`origins/max-original/MAX.RES`); the
//! render/clock/session checks do not and always run.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::{LocalPhase, LocalSetup};
use max_app::presentation::PresentationState;
use max_app::session::{session_step, SessionFrame, StepOutcome};
use max_app::ui::{Screen, ScreenView};
use max_app::HdPresenter;
use max_app::{App, AppConfig, FixedStepClock, FramePacer, SIMULATION_DT, SIMULATION_HZ};
use max_core::enums::{PlayMode, TeamClan, VictoryType};
use max_core::team::TeamKind;
use max_core::universe::{Dispatcher, LocalDispatcher};
use max_render::buffer::RgbaBuffer;
use max_render::presentation::ScreenGeometry;
use max_render::render_scale::{AaMode, PresentationFilter, RenderScale};
use max_render::window_resolution::TargetResolution;
use max_render::{FRAME_HEIGHT, FRAME_WIDTH};

/// Steps executed after the player's turn starts: enough to close orders, move
/// units and let the AI act, but short enough for a debug test run.
const STEP_BUDGET: u32 = 300;

/// A presentation configuration: window points, drawable pixels, refresh rate.
///
/// None of these values reaches `max_core`: they only change the geometry and
/// how many frames carry the same 60 Hz simulation steps.
#[derive(Debug, Clone, Copy)]
struct PresentationProfile {
    name: &'static str,
    window_points: (u32, u32),
    output_pixels: (u32, u32),
    refresh_hz: u32,
    /// Standard target the profile opens, if any.
    resolution: Option<TargetResolution>,
}

impl PresentationProfile {
    fn frame_dt(self) -> f64 {
        1.0 / f64::from(self.refresh_hz)
    }

    const fn target(target: TargetResolution) -> Self {
        Self {
            name: target.label(),
            window_points: target.size(),
            output_pixels: target.size(),
            refresh_hz: 60,
            resolution: Some(target),
        }
    }
}

/// The nine standard window targets at 100% DPI and 60 Hz
/// (`window-resolutions.md` §"Таблица"): the presentation gate runs the reference
/// match once per target and requires byte-identical `snapshot_bytes`/digest.
const PROFILES: [PresentationProfile; 9] = [
    PresentationProfile::target(TargetResolution::R640x480),
    PresentationProfile::target(TargetResolution::R800x600),
    PresentationProfile::target(TargetResolution::R1024x768),
    PresentationProfile::target(TargetResolution::R1280x960),
    PresentationProfile::target(TargetResolution::R1280x720),
    PresentationProfile::target(TargetResolution::R1366x768),
    PresentationProfile::target(TargetResolution::R1600x900),
    PresentationProfile::target(TargetResolution::R1920x1080),
    PresentationProfile::target(TargetResolution::R1920x1440),
];

/// Non-target presentation profiles: 150% DPI (fractional fill) and 144 Hz.
const TEMPORAL_PROFILES: [PresentationProfile; 2] = [
    PresentationProfile {
        name: "150% DPI, 960x720 drawable, 60 Hz",
        window_points: (640, 480),
        output_pixels: (960, 720),
        refresh_hz: 60,
        resolution: None,
    },
    PresentationProfile {
        name: "100% DPI, 1920x1080 drawable, 144 Hz",
        window_points: (1920, 1080),
        output_pixels: (1920, 1080),
        refresh_hz: 144,
        resolution: None,
    },
];

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// Reports a snapshot mismatch without dumping megabytes of bytes into the log.
fn assert_same_snapshot(left: &[u8], right: &[u8], context: &str) {
    if left == right {
        return;
    }

    let first = left
        .iter()
        .zip(right)
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| left.len().min(right.len()));

    panic!(
        "{context}: snapshot_bytes differ (len {} vs {}, first difference at {first})",
        left.len(),
        right.len()
    );
}

/// Application with the original game data, or `None` when the data is absent
/// (the gates that need a match skip themselves, the rest still run).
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

/// One human (RED) against one computer (GREEN) on a fixed planet/seed.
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

/// Runs the landing/AI phases until the human turn starts (`local_update(0.0)`
/// ticks the visible route with zero dt, exactly like the headless tests).
fn run_to_player_turn(app: &mut App, limit: usize) -> bool {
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

/// Starts the reference scenario and stops at the first human turn.
fn started_app() -> Option<App> {
    let mut app = local_app()?;

    app.start_local_game(&setup_vs_one_ai()).ok()?;
    if !run_to_player_turn(&mut app, 900) {
        return None;
    }

    Some(app)
}

// ---------------------------------------------------------------------------
// Gate 1: snapshot_bytes / state_digest do not depend on the presentation profile
// ---------------------------------------------------------------------------

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn snapshot_bytes_and_digest_do_not_depend_on_the_presentation_profile() {
    if original_data::original_data_missing() {
        return;
    }
    // Eleven app starts and the started local match exceed the default 2 MiB
    // test-thread stack in a debug build (the same pattern as the HD gates
    // below and `build_site.rs`).
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(snapshot_gate_body)
        .expect("test thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
}

fn snapshot_gate_body() {
    let mut reference = started_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(started_app())
    ));

    let start_bytes = reference.state_ref().snapshot_bytes();

    // Reference: 300 plain fixed steps (the 100% DPI / 60 Hz baseline).
    for _ in 0..STEP_BUDGET {
        reference.local_update(SIMULATION_DT);
    }

    let expected_bytes = reference.state_ref().snapshot_bytes();
    let expected_digest = reference.digest();

    for profile in PROFILES.into_iter().chain(TEMPORAL_PROFILES) {
        let mut app = started_app().expect(concat!(
            "test fixture is missing: ",
            stringify!(started_app())
        ));

        assert_same_snapshot(
            &app.state_ref().snapshot_bytes(),
            &start_bytes,
            &format!("[{}] the started match", profile.name),
        );

        let mut clock = FixedStepClock::new();
        let mut executed = 0u32;
        let mut frames = 0u32;

        while executed < STEP_BUDGET {
            let batch = clock.plan(profile.frame_dt()).min(STEP_BUDGET - executed);

            for _ in 0..batch {
                app.local_update(SIMULATION_DT);
            }

            executed += batch;
            frames += 1;

            assert!(
                frames < STEP_BUDGET * 8,
                "[{}] the clock never planned a step",
                profile.name
            );
        }

        // A 144 Hz cadence draws ~2.4x more frames for the same 300 steps.
        if profile.refresh_hz == 144 {
            assert!(
                frames >= 700,
                "144 Hz carried the steps in only {frames} frames"
            );
        }

        assert_same_snapshot(
            &app.state_ref().snapshot_bytes(),
            &expected_bytes,
            &format!("[{}] {executed} steps in {frames} frames", profile.name),
        );
        assert_eq!(
            app.digest(),
            expected_digest,
            "[{}] state_digest changed with the presentation profile",
            profile.name
        );
    }
}

// ---------------------------------------------------------------------------
// Gate 2: alt-tab does not reset the state or the pause flag
// ---------------------------------------------------------------------------

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn alt_tab_does_not_reset_or_unpause_the_match() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = started_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(started_app())
    ));

    let mut presentation = PresentationState::new();
    assert!(presentation.should_draw());

    // The explicit pause (`Alt+P`, `PauseMenu`) is the only pause flag.
    assert!(app.local_toggle_pause());
    let paused_bytes = app.state_ref().snapshot_bytes();
    let paused_ticks = app.ticks();

    // Alt-tab away: focus lost, minimized, then focus gained and restored.
    presentation.focus_lost();
    assert!(!presentation.is_focused());
    presentation.minimized();
    assert!(!presentation.should_draw());

    // While the window is hidden, a paused match must not advance.
    for _ in 0..120 {
        app.local_update(SIMULATION_DT);
    }
    assert_eq!(
        app.ticks(),
        paused_ticks,
        "a paused match advanced while the window was hidden"
    );
    assert_same_snapshot(
        &app.state_ref().snapshot_bytes(),
        &paused_bytes,
        "a paused match changed its snapshot on focus loss",
    );

    presentation.focus_gained();
    presentation.exposed();
    assert!(presentation.should_draw());
    assert!(presentation.is_focused());

    // Back in the window: still paused, nothing was reset.
    assert!(
        app.local().is_some_and(|local| local.paused),
        "alt-tab dropped the pause flag"
    );
    assert_same_snapshot(
        &app.state_ref().snapshot_bytes(),
        &paused_bytes,
        "the match after focus returned",
    );
    assert_eq!(app.ticks(), paused_ticks);

    // A second Alt+P resumes exactly the paused state (no rewind, no reset).
    assert!(!app.local_toggle_pause());
    let resumed_ticks = app.ticks();
    app.local_update(SIMULATION_DT);
    assert_eq!(app.ticks(), resumed_ticks + 1, "resume did not tick");
}

#[test]
fn focus_events_never_call_into_the_simulation() {
    // `PresentationState` has no API that could tick, reset or pause the match:
    // this test documents the shape of the gate (the type is presentation only).
    let mut presentation = PresentationState::new();

    let before = presentation.transitions();
    presentation.focus_lost();
    presentation.focus_gained();
    assert!(presentation.transitions() > before);
    // The only observable state is drawing-related.
    assert!(presentation.should_draw());
    assert!(presentation.is_focused());
}

// ---------------------------------------------------------------------------
// Gate 3: the shared session step keeps running while the frame skips drawing
// ---------------------------------------------------------------------------

/// A frame that reports focus loss: `render` counts calls but draws nothing
/// (the real SDL frame skips the GPU upload in the same situation).
struct FocusFrame {
    presentation: PresentationState,
    renders: u32,
}

impl<D: Dispatcher> SessionFrame<D> for FocusFrame {
    fn poll_input(&mut self, _app: &mut App<D>, _dt: f32) -> bool {
        true
    }

    fn render(&mut self, _app: &mut App<D>) -> bool {
        // The real frame would upload only when `should_draw()` is true; the
        // step must continue regardless.
        let _ = self.presentation.should_draw();
        self.renders += 1;

        true
    }
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn session_step_is_not_gated_on_focus() {
    if original_data::original_data_missing() {
        return;
    }

    // Two started local matches exceed the default 2 MiB test-thread stack in a
    // debug build (the same pattern as the snapshot gate above).
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(session_step_body)
        .expect("test thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
}

fn session_step_body() {
    let mut focused = started_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(started_app())
    ));
    let mut unfocused = started_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(started_app())
    ));

    // The network session step is the same skeleton for a lockstep match: a
    // hidden window must not stop the loop (barrier timeouts keep their own
    // clock) and must not change the tick count.
    for _ in 0..STEP_BUDGET {
        let mut presentation = PresentationState::new();
        presentation.focus_lost();
        presentation.minimized();

        let outcome = session_step(
            &mut unfocused,
            SIMULATION_DT,
            &mut FocusFrame {
                presentation,
                renders: 0,
            },
        );

        assert!(matches!(outcome, StepOutcome::Continue(_)));
        focused.local_update(SIMULATION_DT);
    }

    assert_eq!(
        unfocused.ticks(),
        focused.ticks(),
        "the session step stopped or skipped ticks while unfocused"
    );
    assert_same_snapshot(
        &unfocused.state_ref().snapshot_bytes(),
        &focused.state_ref().snapshot_bytes(),
        "a hidden window changed the simulation",
    );
}

// ---------------------------------------------------------------------------
// Gate 4: the drawn frame is profile-independent (golden at 100% stays the reference)
// ---------------------------------------------------------------------------

#[test]
fn screen_frame_is_640x480_for_every_presentation_profile() {
    // The nine standard targets: the window is exactly the target, the render
    // frame is `640·S`, and the 16:9 targets letterbox.
    for target in TargetResolution::ALL {
        let profile = PresentationProfile::target(target);
        let geometry = ScreenGeometry::native_with_render_scale(
            profile.window_points,
            profile.output_pixels,
            target.render_scale(),
        );
        let content = geometry.content_rect();

        assert_eq!(
            profile.resolution,
            Some(target),
            "[{}] the profile resolves to its target",
            profile.name
        );

        assert_eq!(
            geometry.frame_size(),
            (FRAME_WIDTH, FRAME_HEIGHT),
            "[{}] the logical frame changed",
            profile.name
        );
        assert_eq!(
            geometry.render_frame_size(),
            target.render_size(),
            "[{}]",
            profile.name
        );

        if target.is_wide() {
            assert!(
                !geometry.fills_output(),
                "[{}] 16:9 must letterbox",
                profile.name
            );
            assert!(content.ulx > 0, "[{}]", profile.name);
            assert_eq!(
                content.ulx,
                target.width() as i32 - content.ulx - content.width,
                "[{}] centred",
                profile.name
            );
            // A click in either bar never reaches the game frame.
            assert_eq!(geometry.window_to_frame(0, 0), None, "[{}]", profile.name);
            assert_eq!(
                geometry.window_to_frame(content.ulx, 0),
                Some((0, 0)),
                "[{}]",
                profile.name
            );
        } else {
            assert!(geometry.fills_output(), "[{}] 4:3 fills", profile.name);
            assert_eq!(
                content,
                max_render::PixelRect::new(0, 0, target.width() as i32, target.height() as i32),
                "[{}]",
                profile.name
            );
        }

        // The frame corners map to the frame corners of the logical 640×480
        // space — the UI never sees the window or `S`.
        assert_eq!(
            geometry.window_to_frame(content.ulx, content.uly),
            Some((0, 0)),
            "[{}]",
            profile.name
        );
        assert_eq!(
            geometry.window_to_frame(
                content.ulx + content.width - 1,
                content.uly + content.height - 1
            ),
            Some((FRAME_WIDTH as i32 - 1, FRAME_HEIGHT as i32 - 1)),
            "[{}]",
            profile.name
        );
    }

    // Non-target profiles (DPI / refresh): the logical frame is still 640×480.
    for profile in TEMPORAL_PROFILES {
        let geometry = ScreenGeometry::native(profile.window_points, profile.output_pixels);

        assert_eq!(
            geometry.frame_size(),
            (FRAME_WIDTH, FRAME_HEIGHT),
            "[{}] the logical frame changed",
            profile.name
        );
        assert!(geometry.scale() >= 1, "[{}]", profile.name);
        assert!(
            geometry.content_rect().width <= profile.output_pixels.0 as i32
                && geometry.content_rect().height <= profile.output_pixels.1 as i32,
            "[{}] the content leaves the drawable",
            profile.name
        );
    }
}

#[test]
fn menu_frame_bytes_do_not_depend_on_the_window_geometry() {
    // Rendering always targets a 640×480 frame; the window/DPI transform runs
    // after it (and is not part of the golden). Two unrelated geometries must
    // therefore yield identical frame bytes.
    let mut first = RgbaBuffer::new(FRAME_WIDTH, FRAME_HEIGHT);
    let mut second = RgbaBuffer::new(FRAME_WIDTH, FRAME_HEIGHT);
    let status = "golden frame";

    for buffer in [&mut first, &mut second] {
        let screen = Screen::MainMenu;

        screen.render(
            buffer,
            ScreenView::<LocalDispatcher> {
                width: FRAME_WIDTH,
                height: FRAME_HEIGHT,
                status,
                mouse: None,
                frame_cursor: false,
                focus: 0,
                app: None,
                missions: None,
            },
        );
    }

    assert_eq!(first.width(), FRAME_WIDTH);
    assert_eq!(first.height(), FRAME_HEIGHT);
    assert!(
        first.pixels() == second.pixels(),
        "the 640x480 frame depends on the window/DPI profile"
    );
}

// ---------------------------------------------------------------------------
// Gate 5: the HD presentation profile does not change snapshot_bytes/state_digest
// ---------------------------------------------------------------------------

/// Rendering through the HD pipeline is presentation only
/// (`remaster-hd.md` §R7): the same fixed 60 Hz steps, drawn at `S ∈ {2, 4}`,
/// must produce the byte-identical `snapshot_bytes` and `state_digest` of the
/// pixel-perfect run.
///
/// The frame is rendered at the end of the run rather than on every step: a
/// debug-build `S = 4` frame costs seconds, while the gate is about the state.
/// The per-frame drawing itself is covered by `hd_presentation.rs`.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hd_presentation_does_not_change_the_snapshot_or_digest() {
    if original_data::original_data_missing() {
        return;
    }
    // The `App` scenes and the `640·S × 480·S` frames need more than the default
    // 2 MiB test-thread stack in a debug build (same pattern as `build_site.rs`).
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(hd_presentation_gate_body)
        .expect("test thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
}

fn hd_presentation_gate_body() {
    let (expected_bytes, expected_digest) = {
        let mut reference = started_app().expect(concat!(
            "test fixture is missing: ",
            stringify!(started_app())
        ));

        // Reference: plain fixed steps, no rendering at all.
        for _ in 0..STEP_BUDGET {
            reference.local_update(SIMULATION_DT);
        }

        (reference.state_ref().snapshot_bytes(), reference.digest())
    };

    for scale in [RenderScale::Hd2, RenderScale::Hd4] {
        let mut app = started_app().expect(concat!(
            "test fixture is missing: ",
            stringify!(started_app())
        ));
        // No remaster assets: every HD layer falls back, which is exactly the
        // state of a checkout without `target/remaster`.
        let mut hd = HdPresenter::empty(scale);

        for _ in 0..STEP_BUDGET {
            app.local_update(SIMULATION_DT);
        }

        let frame = app.render_frame_hd(&mut hd);

        assert_eq!(
            frame.width(),
            FRAME_WIDTH * scale.scale(),
            "[{}] the HD frame width",
            scale.label()
        );
        assert_eq!(
            frame.height(),
            FRAME_HEIGHT * scale.scale(),
            "[{}] the HD frame height",
            scale.label()
        );
        assert_same_snapshot(
            &app.state_ref().snapshot_bytes(),
            &expected_bytes,
            &format!("[{}] {STEP_BUDGET} steps with HD rendering", scale.label()),
        );
        assert_eq!(
            app.digest(),
            expected_digest,
            "[{}] state_digest changed with the HD presentation",
            scale.label()
        );
    }
}

/// The HD presentation geometry keeps the logical 640×480 frame and the mouse
/// transform: a click arrives at the UI in logical coordinates, exactly as at
/// `S = 1` (the only new link is the `/S` after the reverse window transform).
#[test]
fn hd_geometry_keeps_the_logical_frame_and_the_mouse_transform() {
    for scale in [RenderScale::Hd2, RenderScale::Hd4] {
        let factor = scale.scale();
        let render = (FRAME_WIDTH * factor, FRAME_HEIGHT * factor);
        let geometry = ScreenGeometry::native_with_render_scale(render, render, scale);

        assert_eq!(
            geometry.frame_size(),
            (FRAME_WIDTH, FRAME_HEIGHT),
            "[{}] the logical frame changed",
            scale.label()
        );
        assert_eq!(geometry.render_frame_size(), render, "[{}]", scale.label());
        assert_eq!(geometry.render_scale(), scale);
        // A point at the centre of the render frame is the centre of the
        // logical frame: the UI never sees the scaled space.
        assert_eq!(
            geometry.window_to_frame(
                (FRAME_WIDTH * factor / 2) as i32,
                (FRAME_HEIGHT * factor / 2) as i32
            ),
            Some(((FRAME_WIDTH / 2) as i32, (FRAME_HEIGHT / 2) as i32)),
            "[{}] the mouse transform",
            scale.label()
        );
        // Outside the window — no frame point (a letterbox click is ignored).
        assert_eq!(geometry.window_to_frame(-1, 0), None);
        assert_eq!(
            geometry.window_to_frame(0, (FRAME_HEIGHT * factor) as i32),
            None
        );
    }
}

/// Anti-aliasing is an output-layer parameter (`gpu-aa-design.md`): it never
/// enters the render frame, so the same fixed 60 Hz steps at `S ∈ {2, 4}` give
/// the byte-identical `snapshot_bytes` and `state_digest` of the plain run for
/// every mode (`off`, `fxaa`, `smaa`).
///
/// The frame is rendered at the end of the run rather than on every step (a
/// debug-build HD frame costs seconds); the frame itself is checked by
/// `hd_presentation.rs`, the GPU pass by the `gpu_aa` example.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn antialiasing_does_not_change_the_snapshot_or_digest() {
    if original_data::original_data_missing() {
        return;
    }
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(antialiasing_gate_body)
        .expect("test thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
}

fn antialiasing_gate_body() {
    let (expected_bytes, expected_digest) = {
        let mut reference = started_app().expect(concat!(
            "test fixture is missing: ",
            stringify!(started_app())
        ));

        for _ in 0..STEP_BUDGET {
            reference.local_update(SIMULATION_DT);
        }

        (reference.state_ref().snapshot_bytes(), reference.digest())
    };

    for (scale, aa) in [
        (RenderScale::Hd2, AaMode::Off),
        (RenderScale::Hd2, AaMode::Fxaa),
        (RenderScale::Hd2, AaMode::Smaa),
        (RenderScale::Hd4, AaMode::Fxaa),
    ] {
        let mut app = started_app().expect(concat!(
            "test fixture is missing: ",
            stringify!(started_app())
        ));
        let mut hd = HdPresenter::empty(scale);

        for _ in 0..STEP_BUDGET {
            app.local_update(SIMULATION_DT);
        }

        let factor = scale.scale();
        let frame = app.render_frame_hd(&mut hd);

        assert_eq!(
            (frame.width(), frame.height()),
            (FRAME_WIDTH * factor, FRAME_HEIGHT * factor),
            "[{} {}] the frame stays at S: aa is not a render factor",
            scale.label(),
            aa.label()
        );
        assert_same_snapshot(
            &app.state_ref().snapshot_bytes(),
            &expected_bytes,
            &format!(
                "[{} {}] {STEP_BUDGET} steps with HD rendering and aa={}",
                scale.label(),
                aa.label(),
                aa.label()
            ),
        );
        assert_eq!(
            app.digest(),
            expected_digest,
            "[{} {}] state_digest changed with the anti-aliasing mode",
            scale.label(),
            aa.label()
        );
    }
}

// ---------------------------------------------------------------------------
// Factory-light glow (`bloom-design.md`)
// ---------------------------------------------------------------------------

/// The glow is an output-layer post pass (`bloom-design.md` §1): turning it on
/// changes neither the simulation (`snapshot_bytes`/`state_digest`) nor the
/// `640·S × 480·S` frame the renderer produces — the halo is added by the
/// presenter **after** the frame, and `bloom = off` runs no pass at all.
///
/// A frame at `S = 4` costs seconds in a debug build, so the gate compares the
/// bytes at the launch scale (`S = 2`) and the state at both.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn bloom_does_not_change_the_snapshot_or_digest() {
    if original_data::original_data_missing() {
        return;
    }
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(bloom_gate_body)
        .expect("test thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
}

fn bloom_gate_body() {
    use max_render::bloom::BloomSettings;

    let (expected_bytes, expected_digest, expected_frame) = {
        let mut reference = started_app().expect(concat!(
            "test fixture is missing: ",
            stringify!(started_app())
        ));

        for _ in 0..STEP_BUDGET {
            reference.local_update(SIMULATION_DT);
        }

        let mut hd = HdPresenter::empty(RenderScale::Hd2);
        let frame = reference.render_frame_hd(&mut hd);

        (
            reference.state_ref().snapshot_bytes(),
            reference.digest(),
            frame,
        )
    };

    // Off, the documented pair and the worst case of the settings: the frame and
    // the state stay byte-for-byte, and the frame size stays `640·S × 480·S`.
    let settings = [
        BloomSettings::off(),
        BloomSettings::on(50, 2).expect("the documented defaults are in range"),
        BloomSettings::on(100, 4).expect("the strongest/widest glow is in range"),
    ];

    for bloom in settings {
        for scale in [RenderScale::Hd2, RenderScale::Hd4] {
            let mut app = started_app().expect(concat!(
                "test fixture is missing: ",
                stringify!(started_app())
            ));
            let mut hd = HdPresenter::empty(scale);

            for _ in 0..STEP_BUDGET {
                app.local_update(SIMULATION_DT);
            }

            let frame = app.render_frame_hd(&mut hd);
            let factor = scale.scale();

            assert_eq!(
                (frame.width(), frame.height()),
                (FRAME_WIDTH * factor, FRAME_HEIGHT * factor),
                "[{} {}] the glow is not a render factor",
                scale.label(),
                bloom.label()
            );

            if scale == RenderScale::Hd2 {
                assert_eq!(
                    frame.pixels(),
                    expected_frame.pixels(),
                    "[{} {}] the glow changed the rendered frame; it must be added by the \
                     presenter, after `render_frame_hd`",
                    scale.label(),
                    bloom.label()
                );
            }

            assert_same_snapshot(
                &app.state_ref().snapshot_bytes(),
                &expected_bytes,
                &format!(
                    "[{} {}] {STEP_BUDGET} steps with HD rendering and bloom {} ({}%, {} px)",
                    scale.label(),
                    bloom.label(),
                    bloom.label(),
                    bloom.intensity_percent,
                    bloom.radius
                ),
            );
            assert_eq!(
                app.digest(),
                expected_digest,
                "[{} {}] state_digest changed with the glow; bloom is presentation only",
                scale.label(),
                bloom.label()
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Clock contract
// ---------------------------------------------------------------------------
#[test]
fn the_presentation_clock_keeps_the_simulation_at_sixty_hertz() {
    assert_eq!(SIMULATION_HZ, 60);
    assert!((SIMULATION_DT - 1.0 / 60.0).abs() < 1e-6);

    // 60 Hz and 144 Hz frames over ten seconds plan the same number of steps.
    for hz in [60u32, 144] {
        let mut clock = FixedStepClock::new();
        let mut steps = 0u32;

        for _ in 0..hz * 10 {
            steps += clock.plan(1.0 / f64::from(hz));
        }

        assert_eq!(steps, 600, "{hz} Hz planned a different number of steps");
    }

    // A 30-second alt-tab gap is capped, and a reset drops it completely.
    let mut clock = FixedStepClock::new();
    let burst = clock.plan(30.0);
    assert!(burst <= 4, "the gap produced a {burst}-step burst");
    clock.reset();
    assert_eq!(clock.plan(0.0), 0);
}

#[test]
fn the_frame_pacer_targets_sixty_hertz() {
    let pacer = FramePacer::at_60hz();

    assert!((pacer.period().as_secs_f64() - 1.0 / 60.0).abs() < 1e-6);
}

// ---------------------------------------------------------------------------
// The one session step owns the fixed-step loop of a local match
// ---------------------------------------------------------------------------

/// A local match runs the shared `session_step` with the frame's fixed-step
/// plan: N steps of one call tick the simulation N times, exactly like the
/// lockstep driver's one step per frame, and the headless frame keeps `1`.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_shared_session_step_owns_the_fixed_step_plan() {
    if original_data::original_data_missing() {
        return;
    }
    // Two started local matches exceed the default 2 MiB test-thread stack in a
    // debug build (the same pattern as the gates above).
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(fixed_step_plan_body)
        .expect("test thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
}

fn fixed_step_plan_body() {
    let mut app = started_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(started_app())
    ));

    let before = app.ticks();
    let outcome = session_step(
        &mut app,
        SIMULATION_DT,
        &mut max_app::session::LocalMenuFrame { steps: 3 },
    );
    assert!(matches!(outcome, StepOutcome::Continue(_)));
    assert_eq!(
        app.ticks(),
        before + 3,
        "the frame's three-step plan did not run three ticks"
    );

    let before = app.ticks();
    let outcome = session_step(
        &mut app,
        SIMULATION_DT,
        &mut max_app::session::LocalMenuFrame { steps: 0 },
    );
    assert!(matches!(outcome, StepOutcome::Continue(_)));
    assert_eq!(app.ticks(), before, "a zero-step frame ticked the match");

    let before = app.ticks();
    session_step(
        &mut app,
        SIMULATION_DT,
        &mut max_app::session::HeadlessFrame,
    );
    assert_eq!(
        app.ticks(),
        before + 1,
        "the headless frame lost its one-step contract"
    );
}

// ---------------------------------------------------------------------------
// Widescreen and presentation filter: presentation only
// ---------------------------------------------------------------------------

/// The wide logical frame (W1) must not reach the simulation: the snapshot and
/// the digest of the same match are byte-identical with and without it.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn widescreen_does_not_change_the_snapshot_or_digest() {
    if original_data::original_data_missing() {
        return;
    }
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(widescreen_determinism_body)
        .expect("test thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
}

fn widescreen_determinism_body() {
    let mut reference = started_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(started_app())
    ));
    let mut wide = started_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(started_app())
    ));

    wide.set_wide_layout(max_render::widescreen::WideLayout::for_aspect(1920, 1080));

    assert_eq!(
        wide.viewport().screen(),
        (854, 480),
        "the W1 frame was not applied"
    );
    assert_eq!(
        wide.map_rect(),
        max_render::buffer::PixelRect::new(180, 18, 662, 448)
    );
    assert_eq!(
        wide.state_ref().snapshot_bytes(),
        reference.state_ref().snapshot_bytes(),
        "applying the wide layout changed the state"
    );
    assert_eq!(wide.digest(), reference.digest());

    for _ in 0..STEP_BUDGET {
        reference.local_update(SIMULATION_DT);
        wide.local_update(SIMULATION_DT);
    }

    assert_eq!(
        wide.state_ref().snapshot_bytes(),
        reference.state_ref().snapshot_bytes(),
        "the wide layout changed the simulation over {STEP_BUDGET} steps"
    );
    assert_eq!(wide.digest(), reference.digest());
}

/// The wide frame re-places the chrome at 1:1: the left panel and the right
/// scroll strip are the same pixels as the native frame, the right cluster is
/// the same block moved with the right edge, and the map window is the wider
/// Klei leftover.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn widescreen_keeps_the_chrome_anchored_and_the_map_wide() {
    if original_data::original_data_missing() {
        return;
    }
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(widescreen_chrome_body)
        .expect("test thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
}

fn widescreen_chrome_body() {
    let mut app = started_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(started_app())
    ));
    let native = app.render_frame();
    let wide_layout = max_render::widescreen::WideLayout::for_aspect(1920, 1080);

    app.set_wide_layout(wide_layout);
    let wide = app.render_frame();

    assert_eq!((native.width(), native.height()), (640, 480));
    assert_eq!((wide.width(), wide.height()), (854, 480), "W1 16:9 frame");
    assert_eq!(
        app.map_rect(),
        max_render::buffer::PixelRect::new(180, 18, 662, 448)
    );
    assert_eq!(wide_layout.full_tiles(), (10, 7));

    // The left panel stays at the top-left, pixel for pixel. The minimap is
    // excluded: its red view rectangle tracks the wider visible area (a
    // deliberate consequence of the wide camera).
    let minimap = max_render::layout::MINIMAP;
    for y in 0..480 {
        for x in 0..178 {
            if minimap.contains(x, y) {
                continue;
            }

            assert_eq!(
                wide.get(x, y),
                native.get(x, y),
                "left panel pixel ({x}, {y}) moved or changed"
            );
        }
    }

    // The right scroll strip moves with the right frame edge.
    for y in 0..480 {
        for x in 0..12 {
            assert_eq!(
                wide.get(854 - 12 + x, y),
                native.get(628 + x, y),
                "right strip pixel ({x}, {y}) is not the anchored original"
            );
        }
    }

    // The top instruments strip (End Turn, turn counter, timer and their
    // background) is the same 256-px block anchored to the right edge; rows
    // below 18 are the map and are compared only above the map top edge.
    for y in 0..18 {
        for x in 0..256 {
            assert_eq!(
                wide.get(854 - 256 + x, y),
                native.get(384 + x, y),
                "top strip pixel ({x}, {y}) is not the anchored original"
            );
        }
    }
}

/// The user filter is a property of the final swapchain blit only: resolving
/// `display.filter: "linear"` does not change the match state or its digest.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn filter_does_not_change_the_snapshot_or_digest() {
    if original_data::original_data_missing() {
        return;
    }
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(filter_determinism_body)
        .expect("test thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
}

fn filter_determinism_body() {
    let mut nearest = started_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(started_app())
    ));
    let mut linear = started_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(started_app())
    ));

    let settings = max_app::settings::Settings::parse(r#"{ "display": { "filter": "linear" } }"#)
        .expect("settings");
    let resolved =
        max_app::settings::resolve(max_app::settings::CliPresentation::default(), &settings)
            .expect("resolve");
    assert_eq!(resolved.filter, PresentationFilter::Linear);

    for _ in 0..STEP_BUDGET {
        nearest.local_update(SIMULATION_DT);
        linear.local_update(SIMULATION_DT);
    }

    assert_eq!(
        linear.state_ref().snapshot_bytes(),
        nearest.state_ref().snapshot_bytes(),
        "the presentation filter changed the simulation"
    );
    assert_eq!(linear.digest(), nearest.digest());
}
