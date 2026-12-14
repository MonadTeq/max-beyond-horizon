use super::*;
use crate::AppConfig;

/// `UnitInfo::RenderShadow` (`unitinfo.cpp:3067`: `point -= shadow_offset`):
/// the presentation keeps the C++ sign, the sprite renderer adds the offset,
/// so a hovering aircraft (C++ `(-64, -64)`) draws its shadow one cell
/// **down-right** of the hull.
#[test]
fn the_air_shadow_is_drawn_below_and_right_of_the_hull() {
    use max_core::geo::Point;

    let mut presentation = UnitPresentation::new();
    assert_eq!(
        shadow_render_offset(&presentation),
        (0, 0),
        "shadow under the hull"
    );

    // `UnitInfo::Redraw` for `MOBILE_AIR_UNIT | HOVERING`.
    presentation.shadow_offset = Point::new(-64, -64);
    assert_eq!(
        shadow_render_offset(&presentation),
        (64, 64),
        "a flying aircraft's shadow is one cell down-right (airborne look)"
    );

    // A takeoff step of `Take()`: `shadow_offset -= 16` → a smaller shift.
    presentation.shadow_offset = Point::new(-32, -32);
    assert_eq!(shadow_render_offset(&presentation), (32, 32));
}

/// `UnitInfo::ShakeAir` (`unitinfo.cpp:4636-4678`): the hull swings at most
/// two pixels along the rotating direction, the offsets cancel in each 8-tick
/// block, and the shadow moves three times as far (`shadow_offset -= 2 * offset`
/// on top of the hull's `OffsetDrawZones(offset)`).
#[test]
fn the_flight_bob_follows_shake_air() {
    // First block: north. Two even ticks out, two even ticks back.
    assert_eq!(shake_air_offset(0), (0, -1));
    assert_eq!(shake_air_offset(1), (0, -1));
    assert_eq!(shake_air_offset(2), (0, -2));
    assert_eq!(shake_air_offset(3), (0, -2));
    assert_eq!(shake_air_offset(4), (0, -1));
    assert_eq!(shake_air_offset(5), (0, -1));
    assert_eq!(shake_air_offset(6), (0, 0));
    assert_eq!(shake_air_offset(7), (0, 0));
    // Second block: north-east.
    assert_eq!(shake_air_offset(8), (1, -1));
    assert_eq!(shake_air_offset(10), (2, -2));
    assert_eq!(shake_air_offset(14), (0, 0));
    // Last block: north-west — the `moved / 8` direction index wraps.
    assert_eq!(shake_air_offset(56), (-1, -1));
    assert_eq!(shake_air_offset(62), (0, 0));

    // The shadow: the hull anchor carries `offset`, the stored value takes
    // `-2 * offset`, so the shadow ends `3 * offset` from its base.
    let mut presentation = UnitPresentation::new();
    presentation.shadow_offset = Point::new(-64, -64);
    assert_eq!(
        bobbed_shadow_offset(&presentation, (0, -2)),
        Point::new(-64, -60),
        "shadow_offset -= 2 * offset"
    );
    let bobbing = bobbed_shadow_offset(&presentation, (0, -2));
    assert_eq!(
        (-bobbing.x, -bobbing.y),
        (64, 60),
        "the shadow moves 3 × 2 px north of its base"
    );
    assert_eq!(
        bobbed_shadow_offset(&presentation, (0, 0)),
        presentation.shadow_offset,
        "no bob — the stored shadow offset is unchanged"
    );
}

/// `UnitInfo::ShakeWater` (`unitinfo.cpp:4592-4634`): every 32nd order tick the
/// ship is pushed one pixel along `DIRECTION_OFFSETS[moved / 64]` and pulled back
/// on the next 32nd; the shadow moves twice as far (`shadow_offset -= offset`).
#[test]
fn the_water_bob_follows_shake_water() {
    use max_core::geo::Point;

    // `moved = 0..31`: north, one pixel out of the anchor.
    assert_eq!(shake_water_offset(0), (0, -1));
    assert_eq!(shake_water_offset(1), (0, -1));
    assert_eq!(shake_water_offset(31), (0, -1));
    // `moved = 32..63`: the return offset — the hull is back on its anchor.
    assert_eq!(shake_water_offset(32), (0, 0));
    assert_eq!(shake_water_offset(63), (0, 0));
    // `moved = 64..95`: the next direction, north-east.
    assert_eq!(shake_water_offset(64), (1, -1));
    assert_eq!(shake_water_offset(96), (0, 0));
    // `moved = 128`: east.
    assert_eq!(shake_water_offset(128), (1, 0));
    // The oracle reads `DIRECTION_OFFSETS[moved / 64]` past its end after 512
    // ticks; the presentation wraps the direction.
    assert_eq!(shake_water_offset(512), (0, -1));

    // The shadow: the hull anchor carries `offset`, the stored value takes
    // `-offset`, so the shadow ends `2 * offset` from its base.
    let mut presentation = UnitPresentation::new();
    presentation.shadow_offset = Point::new(-64, -64);
    assert_eq!(
        water_bobbed_shadow_offset(&presentation, (0, -1)),
        Point::new(-64, -63),
        "shadow_offset -= offset"
    );
    let rocking = water_bobbed_shadow_offset(&presentation, (0, -1));
    assert_eq!(
        (-rocking.x, -rocking.y),
        (64, 63),
        "the shadow moves 2 × 1 px north of its base"
    );
    assert_eq!(
        water_bobbed_shadow_offset(&presentation, (0, 0)),
        presentation.shadow_offset,
        "no rock — the stored shadow offset is unchanged"
    );
}

/// `UnitInfo::ShakeSabotage` (`unitinfo.cpp:4680-4700`): the target of a
/// capture/disable swings along `±DIRECTION_OFFSETS[shake_effect_state / 2]`,
/// the sign alternating every state; state `0` is the resting state and a
/// `BUILDING` never shakes.
#[test]
fn the_sabotage_shake_offset_follows_shake_sabotage() {
    // State 0 — not shaking (the order state machine advances on the wrap).
    assert_eq!(sabotage_shake_offset(0, false), (0, 0));

    // State 1 — `DIRECTION_OFFSETS[0]`, odd: north.
    assert_eq!(sabotage_shake_offset(1, false), (0, -1));
    // State 2/3 — `DIRECTION_OFFSETS[1]`, negated on the even state.
    assert_eq!(sabotage_shake_offset(2, false), (-1, 1));
    assert_eq!(sabotage_shake_offset(3, false), (1, -1));
    // State 4 — `DIRECTION_OFFSETS[2]`, negated on the even state.
    assert_eq!(sabotage_shake_offset(4, false), (-1, 0));
    // The last pair — north-west (`shake_effect_state / 2 == 7`).
    assert_eq!(sabotage_shake_offset(14, false), (1, 1));
    assert_eq!(sabotage_shake_offset(15, false), (-1, -1));

    // `!(flags & BUILDING)`: a building target never shakes, whatever the state.
    for state in 1..16 {
        assert_eq!(
            sabotage_shake_offset(state, true),
            (0, 0),
            "a BUILDING target must not shake (state {state})"
        );
    }
}

/// The z-layers repeat `UnitInfoGroup::RenderGroups`
/// (`unitinfogroup.cpp:181-237`): mobiles, then stationary buildings, then
/// aircraft and effects.
#[test]
fn the_unit_draw_layers_follow_the_render_groups() {
    use max_core::enums::{unit_flags, UnitOrder, UnitType};
    use max_core::team::TeamId;
    use max_core::unit::{UnitId, UnitInfo};

    let mut tank = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    tank.flags = unit_flags::MOBILE_LAND_UNIT;
    assert_eq!(unit_draw_layer(&tank), 0);

    let mut generator = UnitInfo::new(UnitType::PowerGenerator, TeamId::RED, UnitId(2));
    generator.flags = unit_flags::STATIONARY | unit_flags::STANDALONE;
    assert_eq!(
        unit_draw_layer(&generator),
        1,
        "elevated_bridge: a stationary building"
    );

    let mut pad = UnitInfo::new(UnitType::LandingPad, TeamId::RED, UnitId(3));
    pad.flags = unit_flags::STATIONARY;
    assert_eq!(
        unit_draw_layer(&pad),
        0,
        "the oracle keeps `LANDPAD` in `ground_covers`"
    );

    // A construction tape is `GROUND_COVER | BUILDING | STATIONARY`; `Populate`
    // (`unitinfogroup.cpp:100-140`) classifies it as a ground cover, not as an
    // elevated building — the builder works at the tape center and stays visible.
    let mut tape = UnitInfo::new(UnitType::LargeTape, TeamId::RED, UnitId(8));
    tape.flags = unit_flags::GROUND_COVER | unit_flags::BUILDING | unit_flags::STATIONARY;
    assert_eq!(
        unit_draw_layer(&tape),
        0,
        "a ground cover stays in the ground-cover group"
    );

    let mut landed = UnitInfo::new(UnitType::Fighter, TeamId::RED, UnitId(4));
    landed.flags = unit_flags::MOBILE_AIR_UNIT;
    landed.orders = UnitOrder::Await;
    assert_eq!(unit_draw_layer(&landed), 2, "air_units_on_ground");

    let mut hovering = landed.clone();
    hovering.flags |= unit_flags::HOVERING;
    assert_eq!(unit_draw_layer(&hovering), 4, "air_units_in_air");

    let mut taking_off = landed.clone();
    taking_off.orders = UnitOrder::Move;
    assert_eq!(
        unit_draw_layer(&taking_off),
        4,
        "an aircraft with `ORDER_MOVE` is `air_units_in_air` too"
    );

    let mut rocket = UnitInfo::new(UnitType::Rocket, TeamId::RED, UnitId(5));
    rocket.flags = unit_flags::MISSILE_UNIT;
    assert_eq!(unit_draw_layer(&rocket), 3, "rockets");

    let mut smoke = UnitInfo::new(UnitType::RocketSmoke, TeamId::RED, UnitId(6));
    smoke.flags = unit_flags::MISSILE_UNIT | unit_flags::ANIMATED | unit_flags::EXPLODING;
    assert_eq!(
        unit_draw_layer(&smoke),
        3,
        "`RKTSMOKE` stays in the rockets group"
    );

    let mut blast = UnitInfo::new(UnitType::LandExplosion, TeamId::RED, UnitId(7));
    blast.flags = unit_flags::STATIONARY | unit_flags::ANIMATED | unit_flags::EXPLODING;
    assert_eq!(unit_draw_layer(&blast), 5, "air_particles_explosions");
}

/// The fixed building-versus-mobile order of `UnitInfoGroup::Populate`/
/// `RenderGroups` (`unitinfogroup.cpp:142-148/206-212`): a stationary building
/// belongs to `elevated_bridge`, drawn after every land/sea mobile, so the
/// `grid_y` of the two cells no longer decides who covers whom.
///
/// This is the owner's "generator over the engineer" case: the generator
/// (`POWGEN`, `STATIONARY | STANDALONE`, 1×1) and the engineer
/// (`MOBILE_LAND_UNIT`) stand on adjacent cells; both orders of their rows must
/// draw the generator last.
#[test]
fn a_stationary_building_keeps_its_fixed_layer_over_a_mobile_unit() {
    use max_core::enums::{unit_flags, UnitType};
    use max_core::team::TeamId;
    use max_core::unit::{UnitId, UnitInfo};
    use max_render::viewport::draw_order_layered;

    fn layer_of(unit_type: UnitType, flags: u32) -> u8 {
        let mut unit = UnitInfo::new(unit_type, TeamId::RED, UnitId(1));
        unit.flags = flags;
        unit_draw_layer(&unit)
    }

    let engineer = layer_of(UnitType::Engineer, unit_flags::MOBILE_LAND_UNIT);
    let generator = layer_of(
        UnitType::PowerGenerator,
        unit_flags::STATIONARY | unit_flags::STANDALONE,
    );
    assert!(
        generator > engineer,
        "the building layer is above the mobiles"
    );

    // `positions[0]` — the generator, `positions[1]` — the engineer.
    // Case A: the engineer stands south (greater y) — the old shared layer 0
    // would have drawn the engineer last (over the generator).
    let order = draw_order_layered(&[(10, 10), (10, 11)], &[generator, engineer]);
    assert_eq!(
        order,
        vec![1, 0],
        "the engineer is drawn first even south of the generator"
    );

    // Case B: the engineer stands north — the generator is still last.
    let order = draw_order_layered(&[(10, 11), (10, 10)], &[generator, engineer]);
    assert_eq!(
        order,
        vec![1, 0],
        "the engineer is drawn first on either side; the order is not a Y-sort"
    );
}

/// Death rule: a unit killed with `hits == 0` in `ORDER_STATE_DESTROY` has no
/// hull sprite any more; explosion effects and the `INFANTRY`/`COMMANDO` own
/// death animation are the documented exceptions.
#[test]
fn the_hull_of_a_dying_unit_is_not_drawn() {
    use max_core::enums::{unit_flags, UnitOrderState, UnitType};
    use max_core::team::TeamId;
    use max_core::unit::{UnitId, UnitInfo};

    let mut tank = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    tank.hits = 5;
    assert!(hull_sprite_drawn(&tank), "a live unit is drawn");

    // `UnitsManager_StartExplosion` (`units_manager.cpp:3995-3997`).
    tank.hits = 0;
    tank.state = UnitOrderState::Destroy;
    assert!(
        !hull_sprite_drawn(&tank),
        "the hull of a dying unit is gone"
    );
    assert!(!dead_unit_sprite_drawn(&tank));

    // `LNDEXPLD`/`HITEXPLD` have `hits == 0` for their whole life by `SC_ATTRI`
    // and are the death animation themselves.
    let mut blast = UnitInfo::new(UnitType::LandExplosion, TeamId::RED, UnitId(2));
    blast.flags = unit_flags::STATIONARY | unit_flags::ANIMATED | unit_flags::EXPLODING;
    blast.state = UnitOrderState::Destroy;
    assert!(hull_sprite_drawn(&blast));

    // A flying projectile has `hits == 0` too, but is not in the death state.
    let mut rocket = UnitInfo::new(UnitType::Rocket, TeamId::RED, UnitId(3));
    rocket.flags = unit_flags::MISSILE_UNIT;
    assert!(hull_sprite_drawn(&rocket));

    // `INFANTRY`/`COMMANDO`: the own 8-frame block is the death animation
    // (`units_manager.cpp:3932-3946`).
    let mut infantry = UnitInfo::new(UnitType::Infantry, TeamId::RED, UnitId(4));
    infantry.hits = 0;
    infantry.state = UnitOrderState::Destroy;
    infantry.image_base = DEATH_ANIMATION_IMAGE_BASE;
    assert!(hull_sprite_drawn(&infantry));
    assert!(dead_unit_sprite_drawn(&infantry));
}

/// `AirPath::Execute` (`airpath.cpp:219-242`) and `UnitsManager_StartExplosion`
/// (`units_manager.cpp:3991-3994`): both are drawn at the stored **pixel**
/// position, not at the cell anchor — the air path is a straight pixel segment and
/// the blast takes the dying unit's `x/y`.
#[test]
fn aircraft_and_explosions_are_drawn_on_their_pixel() {
    use max_core::enums::{unit_flags, UnitType};
    use max_core::geo::Point;
    use max_core::team::TeamId;
    use max_core::unit::{UnitId, UnitInfo};

    let mut fighter = UnitInfo::new(UnitType::Fighter, TeamId::RED, UnitId(1));
    fighter.flags |= unit_flags::MOBILE_AIR_UNIT;
    fighter.grid = Point::new(10, 10);
    // Twelve pixels right and three down of the cell center: a point of the air
    // path between two cells.
    fighter.x = (10 * 64 + 32 + 12) as u16;
    fighter.y = (10 * 64 + 32 + 3) as u16;

    let visual = (f32::from(fighter.x) / 64.0, f32::from(fighter.y) / 64.0);
    assert_eq!(
        air_pixel_anchor(&fighter, visual),
        Some((i32::from(fighter.x), i32::from(fighter.y))),
        "the frame point (cells) × 64 is the air-path pixel, without the +32 center"
    );

    let mut tank = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(2));
    tank.flags |= unit_flags::MOBILE_LAND_UNIT;
    tank.grid = Point::new(10, 10);
    // `unit_anchor_world` takes the simulation pixel in cells: the cell center is
    // `grid + 0.5` (`UnitInfo::SetPosition`).
    assert_eq!(air_pixel_anchor(&tank, (10.5, 10.5)), None);
    assert_eq!(
        unit_anchor_world(&tank, (10.5, 10.5)),
        (10 * 64 + 32, 10 * 64 + 32),
        "a ground unit is drawn on its simulation pixel (the cell center)"
    );
    // A walked pixel position is drawn there, not on the cell center.
    assert_eq!(
        unit_anchor_world(&tank, (10.25, 10.5)),
        (10 * 64 + 16, 10 * 64 + 32),
        "a routed pixel position is the anchor"
    );

    let mut blast = UnitInfo::new(UnitType::LandExplosion, TeamId::RED, UnitId(3));
    blast.flags |= unit_flags::EXPLODING;
    blast.x = 700;
    blast.y = 690;
    assert_eq!(explosion_pixel_anchor(&blast), Some((700, 690)));
    assert_eq!(explosion_pixel_anchor(&tank), None);
}

/// `UnitsManager_StartClearing` (`units_manager.cpp:4124`): the bulldozer switches
/// to the working pose `image_index + 8` when the clear order starts and keeps it
/// through the tape drive-in; `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3469`)
/// returns the idle pose (`- 8`) before the drive-off.
#[test]
fn bulldozer_clearing_uses_the_working_pose() {
    use max_core::enums::UnitType;
    use max_core::team::TeamId;
    use max_core::unit::{UnitId, UnitInfo};

    let mut bulldozer = UnitInfo::new(UnitType::Bulldozer, TeamId::RED, UnitId(1));
    bulldozer.flags = max_core::access::unit_type_flags(UnitType::Bulldozer);
    let idle = unit_frame_index_for_angle(&bulldozer, 0, 40, 0);
    assert_eq!(idle, 0);

    // `CLEAR`/`IN_PROGRESS` — the working pose while the rubble is cleared.
    bulldozer.orders = UnitOrder::Clear;
    bulldozer.state = UnitOrderState::InProgress;
    assert_eq!(
        unit_frame_index_for_angle(&bulldozer, 0, 40, 0),
        idle + BULLDOZER_CLEAR_FRAME_OFFSET,
        "DrawSpriteFrame(image_index + 8)"
    );

    // The drive-in to the tape centre keeps the pose (`prior` is the clearing order).
    bulldozer.orders = UnitOrder::AwaitTapePositioning;
    bulldozer.state = UnitOrderState::TapePositioningEnter;
    bulldozer.prior_orders = UnitOrder::Clear;
    assert_eq!(
        unit_frame_index_for_angle(&bulldozer, 0, 40, 0),
        idle + BULLDOZER_CLEAR_FRAME_OFFSET,
        "the working pose survives the tape positioning"
    );

    // The drive-off after completion (`prior` is the restored `AWAIT`).
    bulldozer.state = UnitOrderState::TapePositioningDeinit;
    bulldozer.prior_orders = UnitOrder::Await;
    assert_eq!(
        unit_frame_index_for_angle(&bulldozer, 0, 40, 0),
        idle,
        "SpawnNewUnit: DrawSpriteFrame(image_index - 8)"
    );
}

#[test]
fn frame_index_uses_the_given_body_angle_and_power_on_offset() {
    use max_core::enums::UnitType;
    use max_core::team::TeamId;
    use max_core::unit::{UnitId, UnitInfo};

    let mut unit = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    unit.angle = 7;
    for angle in 0..8u8 {
        assert_eq!(
            unit_frame_index_for_angle(&unit, 10, 100, angle),
            10 + usize::from(angle),
            "кадр корпуса = image_base + angle"
        );
    }
    assert_eq!(unit_frame_index(&unit, 10, 100), 17);

    // `ORDER_POWER_ON` — the next frame of a powered-on building.
    unit.orders = UnitOrder::PowerOn;
    assert_eq!(unit_frame_index_for_angle(&unit, 0, 100, 2), 3);
    // The last frame does not overflow.
    assert_eq!(unit_frame_index_for_angle(&unit, 0, 3, 2), 2);
}

/// Owner item 5b: the mission saves store the working frame of `AWAIT` storage
/// buildings in `image_index` (`SAVE1.CAM` team 1: `DOCK(29,37)`, `HANGAR(26,28)`,
/// `DEPOT(28,28)` — `image_index = image_base + 1`). C++ renders the stored
/// `image_index` (`unitinfo.cpp:3138-3141`); the derived frame must not show them
/// "off".
#[test]
fn await_storage_building_draws_the_stored_on_frame() {
    use max_core::enums::UnitType;
    use max_core::team::TeamId;
    use max_core::unit::{UnitId, UnitInfo};

    for unit_type in [
        UnitType::Depot,
        UnitType::Hangar,
        UnitType::Dock,
        UnitType::Barracks,
    ] {
        let mut building = UnitInfo::new(unit_type, TeamId::RED, UnitId(1));
        building.flags = max_core::access::unit_type_flags(unit_type);
        building.image_base = 0;
        building.image_index = 1;
        building.orders = UnitOrder::Await;

        assert_eq!(
            unit_frame_index_for_angle(&building, 0, 2, 0),
            1,
            "{unit_type:?}: the mission save's stored on-frame is drawn"
        );
        assert_eq!(
            unit_frame_index_with_animation(&building, 0, 2, 1, 0, FrameAnimation::default(), true),
            1,
            "{unit_type:?}: the static frame keeps the stored on-frame"
        );

        // `PowerDown` re-draws `image_base` (`unitinfo.cpp:5132`): a building the
        // player turned off must render off even with the stale stored `+1`.
        building.orders = UnitOrder::PowerOff;
        assert_eq!(unit_frame_index_for_angle(&building, 0, 2, 0), 0);
    }

    // A factory's on-frame follows its order (`factory_on_frame_active`), so a
    // stored `+1` on an `AWAIT` factory is not taken.
    let mut factory = UnitInfo::new(UnitType::LightVehiclePlant, TeamId::RED, UnitId(2));
    factory.flags = max_core::access::unit_type_flags(UnitType::LightVehiclePlant);
    factory.image_base = 0;
    factory.image_index = 1;
    factory.orders = UnitOrder::Await;
    assert_eq!(unit_frame_index_for_angle(&factory, 0, 2, 0), 0);

    // Directional stationary types (body frames ≠ 2) are not affected: the stored
    // index equals `base + angle` for them.
    let mut radar = UnitInfo::new(UnitType::Radar, TeamId::RED, UnitId(3));
    radar.flags = max_core::access::unit_type_flags(UnitType::Radar);
    radar.image_base = 0;
    radar.image_index = 2;
    radar.angle = 2;
    radar.orders = UnitOrder::Await;
    assert_eq!(unit_frame_index_for_angle(&radar, 0, 16, 2), 2);
}

#[test]
fn elevated_bridge_draws_its_stored_elevation_frame() {
    use max_core::enums::UnitType;
    use max_core::team::TeamId;
    use max_core::unit::{UnitId, UnitInfo};

    // `UnitInfo::IsBridgeElevated` (`unitinfo.cpp:3030`): the `BRIDGE` sprite's
    // frames 0..4 are elevation states; `ORDER_STATE_ELEVATE`/`LOWER` change
    // `image_index`, and C++ renders exactly that index
    // (`UnitInfo::Render`, `unitinfo.cpp:3141`). Without this the bridge looked
    // lowered while a ship passed under it.
    let mut bridge = UnitInfo::new(UnitType::Bridge, TeamId::RED, UnitId(1));
    bridge.image_base = 0;
    bridge.image_index = 0;
    assert_eq!(unit_frame_index_for_angle(&bridge, 0, 5, 0), 0);

    for elevation in 1..=3 {
        bridge.image_index = elevation;
        for angle in 0..8u8 {
            assert_eq!(
                unit_frame_index_for_angle(&bridge, 0, 5, angle),
                elevation as usize,
                "the raised bridge draws frame {elevation}, not base + angle"
            );
        }
    }

    // A non-bridge unit keeps the base + angle frame even if `image_index` differs
    // (e.g. a stale save field).
    let mut tank = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(2));
    tank.image_index = 3;
    assert_eq!(unit_frame_index_for_angle(&tank, 8, 16, 2), 10);
}

#[test]
fn builder_work_cycle_matches_the_cpp_plus_eight_minus_sixteen_loop() {
    use max_core::enums::UnitType;
    use max_core::team::TeamId;
    use max_core::unit::{UnitId, UnitInfo};

    let mut builder = UnitInfo::new(UnitType::Constructor, TeamId::RED, UnitId(1));
    builder.orders = UnitOrder::Build;
    builder.state = UnitOrderState::BuildInProgress;

    // CONSTRCT: 40 frames, angle 3 → image_index = 3 + 16 = 19.
    // C++ ProcessOrderBuild: +8, +8, then 35 + 8 >= 40 → 35 - 16 = 19.
    let cycle: Vec<usize> = (0..7)
        .map(|step| unit_frame_index_for_animation(&builder, 0, 40, 3, step % 3))
        .collect();
    assert_eq!(cycle, vec![19, 27, 35, 19, 27, 35, 19]);

    // Angle 0: construction start frames +16 = 16, then 24 and 32.
    let cycle: Vec<usize> = (0..3)
        .map(|step| unit_frame_index_for_animation(&builder, 0, 40, 0, step))
        .collect();
    assert_eq!(cycle, vec![16, 24, 32]);

    // The engineer has no cycle: the working pose +16 is constant (StartBuilding).
    let engineer = {
        let mut unit = UnitInfo::new(UnitType::Engineer, TeamId::RED, UnitId(2));
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::BuildInProgress;
        unit
    };
    for step in 0..3 {
        assert_eq!(
            unit_frame_index_for_animation(&engineer, 0, 32, 3, step),
            19,
            "ENGINEER держит DrawSpriteFrame(image_index + 16)"
        );
    }

    // After construction the frame returns to the base regardless of the step.
    builder.orders = UnitOrder::Await;
    builder.state = UnitOrderState::ExecutingOrder;
    for step in 0..3 {
        assert_eq!(unit_frame_index_for_animation(&builder, 0, 40, 3, step), 3);
    }
}

/// `SPINNING_TURRET` radar: `UnitInfo::SpinningTurretAdvanceAnimation`
/// (`unitinfo.cpp:3891`) advances `turret_image_index` by one on every
/// `UnitsManager_ProcessOrder` tick and wraps at
/// `turret_image_base + turret_image_count - 1` back to `turret_image_base`
/// (`UnitsManager_DeployUnit`, `units_manager.cpp:2446-2449`).
#[test]
fn spinning_turret_walks_through_its_d_resource_frames() {
    use max_core::enums::UnitType;
    use max_core::team::TeamId;
    use max_core::unit::{UnitId, UnitInfo};

    let info = |base: u8, count: u8| max_assets::sprite::FrameInfo {
        turret_image_base: base,
        turret_image_count: count,
        ..max_assets::sprite::FrameInfo::default()
    };
    let frame = |info: &max_assets::sprite::FrameInfo, unit: &UnitInfo, step: u32| {
        spinning_turret_frame_index(
            info,
            unit,
            FrameAnimation {
                turret_step: step,
                ..FrameAnimation::default()
            },
        )
    };

    // `AWAC`: `D_AWAC` turret base 8, 30 frames (`max_core::frames`).
    let mut awac = UnitInfo::new(UnitType::Awac, TeamId::RED, UnitId(1));
    awac.flags |= unit_flags::SPINNING_TURRET;
    awac.orders = UnitOrder::Sentry;
    assert!(spinning_turret_animation_active(&awac));

    let awac_info = info(8, 30);
    assert_eq!(frame(&awac_info, &awac, 0), Some(8));
    assert_eq!(frame(&awac_info, &awac, 1), Some(9));
    assert_eq!(frame(&awac_info, &awac, 29), Some(37));
    assert_eq!(
        frame(&awac_info, &awac, 30),
        Some(8),
        "wrap to turret_image_base"
    );
    assert_eq!(frame(&awac_info, &awac, 31), Some(9));

    // `SCANNER`: `D_SCANNER` turret base 8, 16 frames.
    let mut scanner = UnitInfo::new(UnitType::Scanner, TeamId::RED, UnitId(2));
    scanner.flags |= unit_flags::SPINNING_TURRET;
    scanner.orders = UnitOrder::Await;
    assert!(spinning_turret_animation_active(&scanner));

    let scanner_info = info(8, 16);
    assert_eq!(frame(&scanner_info, &scanner, 15), Some(23));
    assert_eq!(frame(&scanner_info, &scanner, 16), Some(8));

    // The start phase is the C++ stored frame `turret_image_base + turret_angle`
    // (`UnitInfo::UpdateTurretAngle`, `unitinfo.cpp:2690-2696`).
    awac.turret_angle = 3;
    assert_eq!(frame(&awac_info, &awac, 0), Some(11));
    assert_eq!(frame(&awac_info, &awac, 27), Some(8));

    // `ORDER_DISABLE` — `UnitsManager_ProcessOrder` skips the animation
    // (`units_manager.cpp:3263`); a turret-less type and an empty `D_*` row
    // have no cycle either.
    awac.orders = UnitOrder::Disable;
    assert!(!spinning_turret_animation_active(&awac));

    let tank = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(3));
    assert!(
        !spinning_turret_animation_active(&tank),
        "TANK has TURRET_SPRITE, not SPINNING_TURRET"
    );
    assert_eq!(frame(&info(8, 0), &scanner, 5), None);
}

#[test]
fn scaler_scale_matches_the_cpp_divisor() {
    assert_eq!(scaler_scale(0), 1.0);
    assert_eq!(scaler_scale(1), 0.5);
    assert_eq!(scaler_scale(2), 0.25);
    assert_eq!(scaler_scale(3), 0.125);
    assert_eq!(scaler_scale(4), 0.0625);
    // `scaler_adjust` in C++ — uint8_t, but really 0..4; we clamp it.
    assert_eq!(scaler_scale(9), 0.0625);
}

#[test]
fn frame_without_assets_has_screen_size_and_is_opaque() {
    let app = App::new(AppConfig::default().with_screen(64, 48));
    let (frame, stats) = app.render_frame_with_stats();

    assert_eq!(frame.width(), 64);
    assert_eq!(frame.height(), 48);
    assert_eq!(frame.len(), 64 * 48);
    assert!(stats.map_tiles > 0, "карта должна рисоваться без ассетов");
    assert_eq!(stats.units(), stats.units_drawn + stats.units_marker);
    assert!(frame.pixels().chunks_exact(4).all(|pixel| pixel[3] == 255));
}

#[test]
fn enemy_units_are_rendered_only_when_visible() {
    use max_core::enums::UnitType;
    use max_core::geo::Point;
    use max_core::team::TeamId;

    let mut app = App::new(AppConfig::default());
    app.universe = max_core::universe::GameUniverse::default();

    let own = app
        .universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(55, 55), 0)
        .expect("свой танк");
    let enemy = app
        .universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(56, 55), 0)
        .expect("чужой танк");

    assert!(app
        .state_ref()
        .unit(own)
        .unwrap()
        .is_visible_to_team(TeamId::RED));
    assert!(
        !app.state_ref()
            .unit(enemy)
            .unwrap()
            .is_visible_to_team(TeamId::RED),
        "чужой юнит вне FOV не виден"
    );

    // Without assets units are drawn with markers: own — one.
    let (frame, stats) = app.render_frame_with_stats();
    assert_eq!(stats.units_marker, 1, "виден только свой юнит");
    assert_eq!(stats.units_drawn, 0);
    assert_eq!(
        frame.get(
            55 * 64 + 32 - app.viewport().origin().0,
            55 * 64 + 32 - app.viewport().origin().1
        ),
        Some(MARKER_COLORS[0]),
        "свой маркер на карте"
    );

    // Appeared in the FOV (survey/radar) — a foreign one is drawn too.
    app.universe
        .unit_mut(enemy)
        .unwrap()
        .set_visible_to_team(TeamId::RED, true);
    let (_, stats) = app.render_frame_with_stats();
    assert_eq!(stats.units_marker, 2, "видимый чужой юнит рисуется");
}

#[test]
fn ppm_header_is_p6_with_frame_dimensions() {
    let path = std::env::temp_dir().join("max_app_render_test.ppm");
    let frame = RgbaBuffer::filled(3, 2, Rgba::rgb(1, 2, 3));

    write_ppm(&path, &frame).expect("ppm written");
    let bytes = std::fs::read(&path).expect("ppm read back");
    let header = b"P6\n3 2\n255\n";

    assert_eq!(&bytes[..header.len()], header);
    assert_eq!(bytes.len(), header.len() + 3 * 2 * 3);
    assert_eq!(&bytes[header.len()..header.len() + 3], &[1, 2, 3]);

    let _ = std::fs::remove_file(&path);
}
