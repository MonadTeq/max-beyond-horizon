//! Draw-layer order of the unit sprite pass (`UnitInfoGroup::RenderGroups`).

use super::*;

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
    let tank_layer = unit_draw_layer(&tank);
    assert_eq!(tank_layer.layer, 0);
    assert_eq!(tank_layer.sub_layer, 6, "sea_land_units is the last group");

    let mut generator = UnitInfo::new(UnitType::PowerGenerator, TeamId::RED, UnitId(2));
    generator.flags = unit_flags::STATIONARY | unit_flags::STANDALONE;
    assert_eq!(
        unit_draw_layer(&generator).layer,
        1,
        "elevated_bridge: a stationary building"
    );

    let mut pad = UnitInfo::new(UnitType::LandingPad, TeamId::RED, UnitId(3));
    pad.flags = unit_flags::STATIONARY;
    let pad_layer = unit_draw_layer(&pad);
    assert_eq!(
        pad_layer.layer, 0,
        "the oracle keeps `LANDPAD` in `ground_covers`"
    );
    assert_eq!(pad_layer.sub_layer, 5, "ground_covers");

    // A construction tape is `GROUND_COVER | BUILDING | STATIONARY`; `Populate`
    // (`unitinfogroup.cpp:100-140`) classifies it as a ground cover, not as an
    // elevated building — the builder works at the tape center and stays visible.
    let mut tape = UnitInfo::new(UnitType::LargeTape, TeamId::RED, UnitId(8));
    tape.flags = unit_flags::GROUND_COVER | unit_flags::BUILDING | unit_flags::STATIONARY;
    let tape_layer = unit_draw_layer(&tape);
    assert_eq!(
        tape_layer.layer, 0,
        "a ground cover stays in the ground-cover group"
    );
    assert_eq!(tape_layer.sub_layer, 5, "ground_covers");

    let mut platform = UnitInfo::new(UnitType::WaterPlatform, TeamId::RED, UnitId(9));
    platform.flags = unit_flags::GROUND_COVER;
    let platform_layer = unit_draw_layer(&platform);
    assert_eq!(platform_layer.layer, 0, "water_platform is a ground cover");
    assert_eq!(platform_layer.sub_layer, 1, "water_platform");

    // The torpedo is `GROUND_COVER | MISSILE_UNIT`; `Populate` tests
    // `GROUND_COVER` before `MISSILE_UNIT`, so it stays in `torpedos`.
    let mut torpedo = UnitInfo::new(UnitType::Torpedo, TeamId::RED, UnitId(10));
    torpedo.flags = unit_flags::GROUND_COVER | unit_flags::MISSILE_UNIT;
    let torpedo_layer = unit_draw_layer(&torpedo);
    assert_eq!(torpedo_layer.layer, 0);
    assert_eq!(torpedo_layer.sub_layer, 0, "torpedos");

    let mut landed = UnitInfo::new(UnitType::Fighter, TeamId::RED, UnitId(4));
    landed.flags = unit_flags::MOBILE_AIR_UNIT;
    landed.orders = UnitOrder::Await;
    assert_eq!(unit_draw_layer(&landed).layer, 2, "air_units_on_ground");

    let mut hovering = landed.clone();
    hovering.flags |= unit_flags::HOVERING;
    assert_eq!(unit_draw_layer(&hovering).layer, 4, "air_units_in_air");

    let mut taking_off = landed.clone();
    taking_off.orders = UnitOrder::Move;
    assert_eq!(
        unit_draw_layer(&taking_off).layer,
        4,
        "an aircraft with `ORDER_MOVE` is `air_units_in_air` too"
    );

    let mut rocket = UnitInfo::new(UnitType::Rocket, TeamId::RED, UnitId(5));
    rocket.flags = unit_flags::MISSILE_UNIT;
    assert_eq!(unit_draw_layer(&rocket).layer, 3, "rockets");

    let mut smoke = UnitInfo::new(UnitType::RocketSmoke, TeamId::RED, UnitId(6));
    smoke.flags = unit_flags::MISSILE_UNIT | unit_flags::ANIMATED | unit_flags::EXPLODING;
    assert_eq!(
        unit_draw_layer(&smoke).layer,
        3,
        "`RKTSMOKE` stays in the rockets group"
    );

    let mut blast = UnitInfo::new(UnitType::LandExplosion, TeamId::RED, UnitId(7));
    blast.flags = unit_flags::STATIONARY | unit_flags::ANIMATED | unit_flags::EXPLODING;
    assert_eq!(unit_draw_layer(&blast).layer, 5, "air_particles_explosions");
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

    fn layer_of(unit_type: UnitType, flags: u32) -> max_render::viewport::DrawLayer {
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
        generator.layer > engineer.layer,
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

/// The ground-level sub-order of `UnitInfoGroup::RenderGroups`
/// (`unitinfogroup.cpp:181-208`): the water platform is drawn **before** the
/// site tape/cones and before the constructor, on either Y order.
///
/// The owner's `save4.dta` scene: the platform (`WTRPLTFM`) is on the site cell
/// and the constructor stands south of it. The old flattened layer 0 sorted by
/// `grid_y`, so the platform was drawn over the tape and the builder.
#[test]
fn a_water_platform_is_drawn_below_the_site_and_the_constructor() {
    use max_core::enums::{unit_flags, UnitType};
    use max_core::team::TeamId;
    use max_core::unit::{UnitId, UnitInfo};
    use max_render::viewport::draw_order_layered;

    fn unit(unit_type: UnitType, flags: u32) -> UnitInfo {
        let mut unit = UnitInfo::new(unit_type, TeamId::RED, UnitId(1));
        unit.flags = flags;
        unit
    }

    let platform = unit(UnitType::WaterPlatform, unit_flags::GROUND_COVER);
    let tape = unit(
        UnitType::LargeTape,
        unit_flags::GROUND_COVER | unit_flags::BUILDING | unit_flags::STATIONARY,
    );
    let constructor = unit(UnitType::Constructor, unit_flags::MOBILE_LAND_UNIT);

    for (positions, what) in [
        // The platform is south (larger y) of the tape and the constructor.
        ([(10, 10), (10, 10), (10, 11)], "platform south"),
        // The platform is north (smaller y) of the tape and the constructor.
        ([(10, 11), (10, 11), (10, 10)], "platform north"),
    ] {
        let layers = [
            unit_draw_layer(&platform),
            unit_draw_layer(&tape),
            unit_draw_layer(&constructor),
        ];
        assert_eq!(
            draw_order_layered(&positions, &layers),
            vec![0, 1, 2],
            "{what}: the platform is first, then the tape, then the constructor"
        );
    }
}
