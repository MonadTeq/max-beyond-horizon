//! Infiltrator/infantry animation: the `Move()` walk block and the "busted" pose.
//!
//! Oracle (`origins/max-cpp-port/src/unitinfo.cpp`):
//!
//! * `UnitInfo::Move` (`:1826-1833`) — for `COMMANDO`/`INFANTRY` every order
//!   tick draws `image_index + 8`, and when `image_index + 8 > image_index_max`
//!   it returns to the standing pose `image_base + angle`; `image_index_max` is
//!   the hard-coded `103` (`:288-294`), so the walk blocks are
//!   `angle, angle + 8, …, angle + 96`;
//! * `DrawBustedCommando` (`:5013`) — a `COMMANDO` spotted while standing in
//!   `ORDER_AWAIT` is drawn with `angle + 200`, a separate block of the 208-frame
//!   `COMMANDO` sheet; `UnitInfo::Draw` (`:2842-2870`) returns to `angle` once no
//!   enemy sees it.
//!
//! The tests pin the frame arithmetic and the frame-only clock: `dt = 0` leaves
//! the standing pose, so the golden frames do not drift.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::render::{
    draw_unit_sprites_with_animation, unit_frame_index_with_animation, walk_animation_active,
    BUSTED_COMMANDO_IMAGE_BASE, DEATH_ANIMATION_IMAGE_BASE, INFANTRY_WALK_BLOCKS,
    INFANTRY_WALK_IMAGE_INDEX_MAX,
};
use max_app::{App, AppConfig, Assets, ORDER_TICK_SECONDS};
use max_core::access::unit_type_flags;
use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::{PathStep, Point};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::{GroundPath, UnitId, UnitInfo, UnitPath, UnitPresentation};
use max_core::universe::GameUniverse;
use max_render::buffer::RgbaBuffer;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn game_assets() -> Option<Assets> {
    let max_res = repo_path("origins/max-original/MAX.RES");
    let color_pal = repo_path("origins/max-original/COLOR.PAL");
    let patches = repo_path("tests/fixtures/assets/PATCHES.RES");

    if !max_res.is_file() || !color_pal.is_file() || !patches.is_file() {
        eprintln!("infiltrator_animation: no game data next to the repository");
        return None;
    }

    let config = AppConfig {
        max_res,
        color_pal,
        patches_res: patches,
        ..Default::default()
    };

    Some(Assets::load(&config).expect("game assets"))
}

/// A one-unit match: an infiltrator at (20,20), facing east (`angle = 3` is a
/// south-east turn, so the frame index is not confused with the route direction).
fn app_with(unit_type: UnitType, order: UnitOrder) -> (App, UnitId) {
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

    let id = universe
        .spawn_unit(
            unit_type,
            TeamId::RED,
            Point::new(20, 20),
            unit_type_flags(unit_type),
        )
        .expect("unit spawned");

    let mut unit = universe.snapshot().unit(id).cloned().expect("unit");
    unit.angle = 3;
    unit.orders = order;
    unit.state = match order {
        UnitOrder::Move => UnitOrderState::InProgress,
        _ => UnitOrderState::ExecutingOrder,
    };

    if order == UnitOrder::Move {
        unit.path = Some(UnitPath::Ground(GroundPath {
            end_x: 30,
            end_y: 20,
            step_index: 0,
            steps: vec![PathStep::new(1, 0); 10],
        }));
    }

    universe.write_unit(id, unit);

    let mut app = App::new(AppConfig::default());
    app.adopt_universe(universe);

    (app, id)
}

/// The body frame the app would draw for `id`.
fn drawn_frame(app: &App, id: UnitId) -> usize {
    let unit = app.state_ref().unit(id).cloned().expect("unit");
    let animation = app.unit_animation(id);

    unit_frame_index_with_animation(
        &unit,
        unit.image_base,
        208,
        208,
        unit.angle,
        animation,
        true,
    )
}

/// `Move()`: one walk block per order tick, `angle + 8 * phase`, wrapping after
/// the twelfth block (`angle + 96`, the last index `<= 103`), and the standing
/// pose again when the route ends.
#[test]
fn the_walk_clock_advances_and_wraps_at_103() {
    let (mut app, id) = app_with(UnitType::Infiltrator, UnitOrder::Move);
    let angle = usize::from(app.state_ref().unit(id).expect("unit").angle);

    // `dt = 0` (QA/headless) — the standing pose, even with a pending route.
    app.update_visual_units(0.0);
    assert_eq!(app.unit_animation(id).walk_step, 0);
    assert_eq!(drawn_frame(&app, id), angle);

    for phase in 1..=12u32 {
        app.update_visual_units(ORDER_TICK_SECONDS);

        assert_eq!(
            app.unit_animation(id).walk_step,
            phase,
            "walk block after {phase} order ticks"
        );
        assert_eq!(
            drawn_frame(&app, id),
            angle + 8 * phase as usize,
            "walk frame at block {phase}"
        );
        assert!(
            drawn_frame(&app, id) <= INFANTRY_WALK_IMAGE_INDEX_MAX,
            "the walk frame stays inside the hard-coded bound"
        );
    }

    // The block advances once more: `angle + 96 + 8 > 103` for every angle, so
    // C++ wraps to the standing `image_base + angle`.
    app.update_visual_units(ORDER_TICK_SECONDS);
    assert_eq!(app.unit_animation(id).walk_step, 0);
    assert_eq!(drawn_frame(&app, id), angle);
    assert_eq!(INFANTRY_WALK_BLOCKS, 13);

    // `MoveFinished` — no route: the clock is dropped and the stand pose stays.
    let mut unit = app.state_ref().unit(id).cloned().expect("unit");
    unit.path = None;
    unit.state = UnitOrderState::ExecutingOrder;
    app.universe_mut().write_unit(id, unit);

    app.update_visual_units(ORDER_TICK_SECONDS);
    assert_eq!(app.unit_animation(id).walk_step, 0);
    assert_eq!(drawn_frame(&app, id), angle);
}

/// A forced retreat leaves a stale route: `TaskMove::Finished` (`taskmove.cpp:512`)
/// removes the task without touching `UnitInfo::path`, so the unit can stand in a
/// non-movement order while its path is still installed. The walk clock must mirror
/// `UnitInfo::MoveFinished` (`unitinfo.cpp:3668-3674`, `UpdateSpriteFrame(0, …)`) and
/// return to the standing pose instead of spinning over the stale route.
#[test]
fn a_forced_retreat_returns_to_the_standing_pose() {
    let (mut app, id) = app_with(UnitType::Infiltrator, UnitOrder::Move);
    let angle = usize::from(app.state_ref().unit(id).expect("unit").angle);
    let stale_path = app
        .state_ref()
        .unit(id)
        .and_then(|unit| unit.path.clone())
        .expect("the test route");

    for _ in 0..3 {
        app.update_visual_units(ORDER_TICK_SECONDS);
    }
    assert_eq!(app.unit_animation(id).walk_step, 3);

    // The retreat moved through the task layer: the order is back to `AWAIT` (the
    // destination is reached) while `path` is still installed, and even a mid-walk
    // state must not keep the walk block alive.
    let mut unit = app.state_ref().unit(id).cloned().expect("unit");
    unit.orders = UnitOrder::Await;
    unit.state = UnitOrderState::InProgress;
    unit.path = Some(stale_path);
    app.universe_mut().write_unit(id, unit);

    assert!(
        !walk_animation_active(app.state_ref().unit(id).expect("unit")),
        "a non-movement order over a stale path is not a walk"
    );

    app.update_visual_units(ORDER_TICK_SECONDS);
    assert_eq!(app.unit_animation(id).walk_step, 0);
    assert_eq!(drawn_frame(&app, id), angle);
}

/// The `103` bound is absolute, not `angle + 12 * 8`: for `angle = 7` the last
/// block is exactly `103` (`7 + 96`).
#[test]
fn the_last_walk_block_is_exactly_103() {
    let (mut app, id) = app_with(UnitType::Infiltrator, UnitOrder::Move);
    {
        let mut unit = app.state_ref().unit(id).cloned().expect("unit");
        unit.angle = 7;
        app.universe_mut().write_unit(id, unit);
    }

    for _ in 0..12 {
        app.update_visual_units(ORDER_TICK_SECONDS);
    }

    assert_eq!(app.unit_animation(id).walk_step, 12);
    assert_eq!(drawn_frame(&app, id), 103);
}

/// A spotted standing infiltrator is drawn with the `angle + 200` block;
/// a hidden one, a moving one and an infantryman are not.
#[test]
fn a_spotted_standing_infiltrator_shows_the_busted_block() {
    let (mut app, id) = app_with(UnitType::Infiltrator, UnitOrder::Await);
    let angle = usize::from(app.state_ref().unit(id).expect("unit").angle);

    {
        let mut unit = app.state_ref().unit(id).cloned().expect("unit");
        unit.spot_by_team(TeamId::RED);
        app.universe_mut().write_unit(id, unit);
    }

    assert!(app.unit_animation(id).busted);
    assert_eq!(drawn_frame(&app, id), BUSTED_COMMANDO_IMAGE_BASE + angle);

    // The observer no longer detects it (`spotted_by_team` is cleared at the
    // turn start): the normal pose returns.
    {
        let mut unit = app.state_ref().unit(id).cloned().expect("unit");
        unit.spotted_by_team = [false; 5];
        app.universe_mut().write_unit(id, unit);
    }

    assert!(!app.unit_animation(id).busted);
    assert_eq!(drawn_frame(&app, id), angle);

    // `SpotByTeam` only applies the busted frame while the unit stands in
    // `ORDER_AWAIT`: a moving (or otherwise occupied) infiltrator draws the walk
    // block instead.
    let (mut app, id) = app_with(UnitType::Infiltrator, UnitOrder::Move);
    {
        let mut unit = app.state_ref().unit(id).cloned().expect("unit");
        unit.spot_by_team(TeamId::RED);
        app.universe_mut().write_unit(id, unit);
    }
    assert!(!app.unit_animation(id).busted);

    // The block exists only in the infiltrator sheet: `INFANTRY` stays normal.
    let (mut app, id) = app_with(UnitType::Infantry, UnitOrder::Await);
    {
        let mut unit = app.state_ref().unit(id).cloned().expect("unit");
        unit.spot_by_team(TeamId::RED);
        app.universe_mut().write_unit(id, unit);
    }
    assert!(!app.unit_animation(id).busted);
    assert!(drawn_frame(&app, id) < BUSTED_COMMANDO_IMAGE_BASE);
}

/// The frames are real sprite blocks: the walk block and the busted block draw
/// different pixels from the standing pose.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_walk_and_busted_blocks_are_drawn_differently() {
    if original_data::original_data_missing() {
        return;
    }

    let assets = game_assets().expect(concat!(
        "test fixture is missing: ",
        stringify!(game_assets())
    ));

    let mut unit = UnitInfo::new(UnitType::Infiltrator, TeamId::RED, UnitId(1));
    unit.flags = unit_type_flags(UnitType::Infiltrator);
    unit.angle = 2;
    // The walk block only replaces the stand pose while `Move()` walks a route.
    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::InProgress;
    unit.path = Some(UnitPath::Ground(GroundPath {
        end_x: 30,
        end_y: 20,
        step_index: 0,
        steps: vec![PathStep::new(1, 0); 10],
    }));

    let sprite = assets.sprite(UnitType::Infiltrator).expect("COMMANDO");
    assert!(
        sprite.sheet.len() > BUSTED_COMMANDO_IMAGE_BASE + 7,
        "the COMMANDO sheet carries the 8-frame busted block at 200"
    );

    let mut presentation = UnitPresentation::new();
    presentation.brightness = 7;

    let render = |animation| {
        let mut frame = RgbaBuffer::new(512, 512);
        draw_unit_sprites_with_animation(
            &assets,
            &assets.system_palette,
            &unit,
            &presentation,
            unit.image_base,
            unit.angle,
            animation,
            true,
            0,
            &mut frame,
            (256, 256),
            128,
        )
        .expect("COMMANDO drawn");
        frame
    };

    let stand = render(max_app::render::FrameAnimation::default());
    let walk = render(max_app::render::FrameAnimation {
        walk_step: 1,
        ..max_app::render::FrameAnimation::default()
    });
    let busted = render(max_app::render::FrameAnimation {
        busted: true,
        ..max_app::render::FrameAnimation::default()
    });

    let changed = |a: &RgbaBuffer, b: &RgbaBuffer| {
        a.pixels()
            .chunks_exact(4)
            .zip(b.pixels().chunks_exact(4))
            .filter(|(left, right)| left != right)
            .count()
    };

    assert!(changed(&stand, &walk) > 0, "the walk block is a new frame");
    assert!(
        changed(&stand, &busted) > 0,
        "the busted block is a new frame"
    );
}

/// `UnitsManager_StartExplosion` (`units_manager.cpp:3932-3946`): a dying
/// `INFANTRY`/`COMMANDO` gets `image_base = 168 + (angle / 2) * 8` and
/// `image_index_max = image_base + 7`. The eight angles collapse to four poses
/// (frames 168..199); `UnitsManager_ProgressExplosion` (`:4006-4033`) advances
/// `image_index` one frame every two ticks and `UnitInfo::Render`
/// (`unitinfo.cpp:3138-3141`) draws exactly that stored frame.
#[test]
fn the_death_block_plays_its_eight_stored_frames() {
    for (angle, base) in [
        (0u8, 168usize),
        (1, 168),
        (2, 176),
        (3, 176),
        (4, 184),
        (5, 184),
        (6, 192),
        (7, 192),
    ] {
        let (mut app, id) = app_with(UnitType::Infiltrator, UnitOrder::Await);
        let mut unit = app.state_ref().unit(id).cloned().expect("unit");
        unit.angle = angle;
        unit.hits = 0;
        unit.state = UnitOrderState::Destroy;
        unit.image_base = base as i16;
        unit.image_index_max = base as i16 + 7;
        app.universe_mut().write_unit(id, unit);

        for offset in 0..8usize {
            // The simulation frame, advanced by `ProgressExplosion`.
            let mut unit = app.state_ref().unit(id).cloned().expect("unit");
            unit.image_index = (base + offset) as i16;
            app.universe_mut().write_unit(id, unit);

            assert_eq!(
                drawn_frame(&app, id),
                base + offset,
                "angle {angle} must draw death frame {offset} of its pose block"
            );
        }
    }
}

/// The stored-frame rule is the `INFANTRY`/`COMMANDO` special case only
/// (`plays_own_death_animation`): another type keeps its `image_base + angle`
/// frame even if the save carries a death-block `image_base`.
#[test]
fn the_death_frames_belong_to_the_infantry_class_only() {
    let (mut app, id) = app_with(UnitType::Tank, UnitOrder::Await);
    let mut unit = app.state_ref().unit(id).cloned().expect("unit");
    unit.angle = 1;
    unit.image_base = 168;
    unit.image_index = 175;
    app.universe_mut().write_unit(id, unit);

    assert_eq!(
        drawn_frame(&app, id),
        169,
        "a tank keeps image_base + angle, not the stored death frame"
    );
}

/// The frames are real sprite blocks: the `COMMANDO` sheet carries 208 frames
/// (death 168..199, busted 200..207), the `INFANTRY` sheet 200 (the death block
/// ends exactly at the last frame). Each of the eight death frames draws
/// different pixels from the next one and from the standing pose.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_death_block_frames_are_real_sprite_frames() {
    if original_data::original_data_missing() {
        return;
    }

    let assets = game_assets().expect(concat!(
        "test fixture is missing: ",
        stringify!(game_assets())
    ));

    let commando = assets.sprite(UnitType::Infiltrator).expect("COMMANDO");
    assert!(
        commando.sheet.len() >= 208,
        "the COMMANDO sheet carries the death block (168..199) and the busted block (200..207)"
    );
    let infantry = assets.sprite(UnitType::Infantry).expect("INFANTRY");
    assert!(
        infantry.sheet.len() >= 200,
        "the INFANTRY sheet ends at the last death frame (199)"
    );

    let mut unit = UnitInfo::new(UnitType::Infiltrator, TeamId::RED, UnitId(1));
    unit.flags = unit_type_flags(UnitType::Infiltrator);
    unit.angle = 2;
    unit.hits = 0;
    unit.state = UnitOrderState::Destroy;
    // `(angle / 2) * 8` — pose 1 for the east-facing frame.
    unit.image_base = DEATH_ANIMATION_IMAGE_BASE + 8;
    unit.image_index_max = unit.image_base + 7;

    let mut presentation = UnitPresentation::new();
    presentation.brightness = 7;

    let render = |unit: &UnitInfo| {
        let mut frame = RgbaBuffer::new(512, 512);
        draw_unit_sprites_with_animation(
            &assets,
            &assets.system_palette,
            unit,
            &presentation,
            unit.image_base,
            unit.angle,
            max_app::render::FrameAnimation::default(),
            true,
            0,
            &mut frame,
            (256, 256),
            128,
        )
        .expect("COMMANDO drawn");
        frame
    };

    let mut frames = Vec::new();
    for offset in 0..8i16 {
        unit.image_index = unit.image_base + offset;
        frames.push(render(&unit));
    }

    let changed = |a: &RgbaBuffer, b: &RgbaBuffer| {
        a.pixels()
            .chunks_exact(4)
            .zip(b.pixels().chunks_exact(4))
            .filter(|(left, right)| left != right)
            .count()
    };

    for (offset, pair) in frames.windows(2).enumerate() {
        assert!(
            changed(&pair[0], &pair[1]) > 0,
            "death frames {offset} and {} are different sprite frames",
            offset + 1
        );
    }

    let mut standing = unit.clone();
    standing.hits = 1;
    standing.state = UnitOrderState::ExecutingOrder;
    standing.image_base = 0;
    assert!(
        changed(&frames[0], &render(&standing)) > 0,
        "the first death frame is not the standing pose"
    );
}
