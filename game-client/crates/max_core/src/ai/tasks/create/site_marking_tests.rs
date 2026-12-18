//! `site_marking` — the construction-map spacing of the oracle's `FindSite`.
//!
//! The marking decides where a new mine or building may be anchored
//! (`taskmanagebuildings.cpp:162-259, 892-921`): mines only on the reserved cells
//! around deposits, buildings only on the reserved/blocked cross bands around the
//! base.

use super::*;
use crate::enums::{Surface, TeamClan, UnitOrder, UnitOrderState, UnitType};
use crate::game::GameState;
use crate::map::{Map, ResourceKind, ResourceMapEntry};
use crate::team::TeamKind;

fn land_map() -> Map {
    let mut map = Map::new();

    for y in 0..crate::geo::MAP_HEIGHT {
        for x in 0..crate::geo::MAP_WIDTH {
            map.surface.set(x, y, Surface::LAND);
        }
    }

    map
}

fn red_state() -> GameState {
    let mut state = GameState::with_setup(
        land_map(),
        [
            TeamKind::Computer,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    for team in 0..2 {
        state.teams[team].team_type = TeamKind::Computer;
        state.teams[team].team_clan = TeamClan::Musashi;
    }

    state
}

fn put_ore(state: &mut GameState, site: Point, amount: u8) {
    state.map.resources.set(
        site.x,
        site.y,
        ResourceMapEntry::new(amount, Some(ResourceKind::Raw), 0x0F),
    );
}

/// With a mine already standing, `MarkMiningAreas` keeps only deposits within the
/// ten-cell margin of an own structure (`taskmanagebuildings.cpp:174-194`) — the
/// far deposit is not a valid anchor, so the next mine cannot scatter there.
#[test]
fn a_second_mine_reserves_only_deposits_near_the_base() {
    let mut state = red_state();
    state
        .spawn_unit(UnitType::MiningStation, TeamId::RED, Point::new(10, 10), 0)
        .expect("mining station");
    put_ore(&mut state, Point::new(13, 13), 20);
    put_ore(&mut state, Point::new(40, 40), 20);

    let area = build_area_map(&state, TeamId::RED, UnitType::MiningStation, &[], &[]);

    assert!(
        area.is_candidate_anchor(Point::new(12, 12)),
        "the deposit inside the base margin must be reserved for the next mine"
    );
    assert_eq!(
        area.marker(Point::new(13, 13)),
        AREA_RESERVED,
        "the deposit cell itself is part of its 2×2 reserve (MarkMiningAreas:189)"
    );
    assert_eq!(
        area.marker(Point::new(40, 40)),
        AREA_FREE,
        "a deposit beyond the ten-cell margin is not a valid mining anchor"
    );
    assert!(
        !area.is_candidate_anchor(Point::new(40, 40)),
        "the scattered far deposit must not be an anchor"
    );
}

/// Without a mine (the first mine of the base), every deposit gets its reserve —
/// the oracle skips the margin filter when `mining_station_found == false`
/// (`taskmanagebuildings.cpp:185`).
#[test]
fn the_first_mine_reserves_every_deposit() {
    let mut state = red_state();
    state
        .spawn_unit(
            UnitType::MaterialStorage,
            TeamId::RED,
            Point::new(10, 10),
            0,
        )
        .expect("material storage");
    put_ore(&mut state, Point::new(40, 40), 20);

    let area = build_area_map(&state, TeamId::RED, UnitType::MiningStation, &[], &[]);

    assert!(
        area.is_candidate_anchor(Point::new(39, 39)),
        "the first mine may anchor at the deposit's 2×2 reserve anywhere on the map"
    );
}

/// `MarkBuildingAreas` draws the four-band cross around an own building and clears
/// the structure's own footprint; the free margin immediately next to the building is
/// not an anchor, the far end of the reserved band is
/// (`taskmanagebuildings.cpp:202-245`).
#[test]
fn building_areas_mark_the_reserved_cross_around_the_base() {
    let mut state = red_state();
    state
        .spawn_unit(
            UnitType::LightVehiclePlant,
            TeamId::RED,
            Point::new(10, 10),
            0,
        )
        .expect("light vehicle plant");

    let area = build_area_map(&state, TeamId::RED, UnitType::Radar, &[], &[]);

    // The 2×2 plant at (10,10): the free clearance is (7..13)×(7..13), the blocked
    // cross is (8..13)×(9..12) and (9..12)×(8..13); the reserved band continues to
    // x = 15 on the plant's rows.
    assert!(
        area.marker(Point::new(10, 10)) >= 10,
        "the plant's own footprint is an obstacle (ClearBuildingAreas) and carries its unique \
         block marker (LimitBlockSize)"
    );
    assert_eq!(
        area.marker(Point::new(14, 10)),
        AREA_RESERVED,
        "the reserved band east of the plant is a candidate anchor"
    );
    assert_eq!(
        area.marker(Point::new(14, 14)),
        AREA_FREE,
        "a diagonal cell outside the cross stays free and is not an anchor"
    );
    assert!(area.is_candidate_anchor(Point::new(14, 10)));
    assert!(!area.is_candidate_anchor(Point::new(14, 14)));
    assert_eq!(
        area.marker_penalty(UnitType::Radar, Point::new(14, 10)),
        -1000,
        "EvaluateSiteValue penalizes AREA_RESERVED for non-mine buildings"
    );
    assert_eq!(
        area.marker_penalty(UnitType::MiningStation, Point::new(14, 10)),
        0,
        "a mining station is scored by resources only"
    );
}

/// An actively building plan blocks its own cross like a finished structure, while
/// an uncommitted plan only occupies its footprint
/// (`taskmanagebuildings.cpp:247-258`, `:352-374`).
#[test]
fn an_active_plan_blocks_its_cross_but_a_planned_one_does_not() {
    let mut state = red_state();
    state
        .spawn_unit(
            UnitType::MaterialStorage,
            TeamId::RED,
            Point::new(10, 10),
            0,
        )
        .expect("material storage");

    let plan = Point::new(20, 10);
    let without = build_area_map(&state, TeamId::RED, UnitType::Radar, &[], &[(plan, 2)]);
    let with = build_area_map(
        &state,
        TeamId::RED,
        UnitType::Radar,
        &[(plan, 2, UnitType::Radar)],
        &[(plan, 2)],
    );

    assert!(
        without.marker(Point::new(20, 10)) >= 10,
        "ClearPlannedBuildings marks the plan's footprint and LimitBlockSize gives it a unique \
         block marker"
    );
    assert_ne!(
        without.marker(Point::new(19, 10)),
        AREA_BLOCKED,
        "the control cell starts outside the plan's blocked cross"
    );
    assert_eq!(
        with.marker(Point::new(19, 10)),
        AREA_BLOCKED,
        "an actively building plan marks the free cell of its cross blocked"
    );
}

/// A building that just completed and still waits for its builder's exit
/// (`ORDER_IDLE`/`ORDER_STATE_BUILDING_READY`) is not in the manager's `units`
/// list yet (the spacing half skips it), but the oracle's `ClearBuildingAreas`
/// walks the whole stationary list with no order/state filter
/// (`taskmanagebuildings.cpp:308-317`), so its footprint is an obstacle — this is
/// the window in which an overlapping plan used to be admitted.
#[test]
fn a_building_waiting_for_its_builder_exit_marks_the_occupancy_map() {
    let mut state = red_state();
    let waiting = state
        .spawn_unit(
            UnitType::LightVehiclePlant,
            TeamId::RED,
            Point::new(20, 20),
            0,
        )
        .expect("light vehicle plant");
    let mut info = state.unit(waiting).expect("plant").clone();
    info.orders = UnitOrder::Idle;
    info.state = UnitOrderState::BuildingReady;
    state.write_unit(waiting, info);

    let area = build_area_map(&state, TeamId::RED, UnitType::GoldRefinery, &[], &[]);

    for cell in [
        Point::new(20, 20),
        Point::new(21, 20),
        Point::new(20, 21),
        Point::new(21, 21),
    ] {
        assert!(
            area.marker(cell) > AREA_FREE,
            "the completed-but-not-exited building must occupy {cell:?} \
             (ClearBuildingAreas has no ORDER_STATE filter)"
        );
    }

    // The spacing half still skips it: its reserved band east of the footprint
    // (24,20) stays free instead of `AREA_RESERVED`.
    assert_eq!(
        area.marker(Point::new(24, 20)),
        AREA_FREE,
        "a building not yet handed to the manager does not draw its spacing band"
    );

    // A candidate whose footprint covers the waiting building is unsafe.
    assert!(
        !crate::ai::tasks::create::create_building_site::is_safe_site(
            &state,
            &area,
            UnitType::GoldRefinery,
            Point::new(19, 20),
            crate::team::Cargo::init(),
        ),
        "a site overlapping a completed-but-not-exited building must be rejected"
    );
}

/// A unit in a factory hold (`ORDER_STATE_STORE`) is not a placed structure; the
/// spacing half must not draw its cross (a placement in the hold cell still sees
/// the cell itself as occupied by the occupancy half, like the oracle's
/// stationary list).
#[test]
fn a_unit_in_the_hold_does_not_draw_the_spacing_cross() {
    let mut state = red_state();
    let held = state
        .spawn_unit(UnitType::GunTurret, TeamId::RED, Point::new(20, 20), 0)
        .expect("turret");
    let mut info = state.unit(held).expect("turret").clone();
    info.orders = UnitOrder::Idle;
    info.state = UnitOrderState::Store;
    state.write_unit(held, info);

    let area = build_area_map(&state, TeamId::RED, UnitType::Radar, &[], &[]);

    // A placed unit would mark the blocked cross at (19,20) and the reserved
    // band at (24,20); a held unit leaves them untouched.
    assert_eq!(
        area.marker(Point::new(19, 20)),
        AREA_FREE,
        "a unit in a factory hold must not block the cells next to it"
    );
    assert_eq!(
        area.marker(Point::new(24, 20)),
        AREA_FREE,
        "a unit in a factory hold must not reserve the band around it"
    );
}

/// Every construction-site decal (`LRGTAPE`/`SMLTAPE`/`LRGCONES`/`SMLCONES`/
/// `LRGSLAB`/`SMLSLAB`) is an obstacle on the construction map's occupancy half.
///
/// The oracle's `ClearBuildingAreas` walks only stationary units (the decals are
/// ground cover); it reserves a plan's footprint through `ClearPlannedBuildings`
/// instead (`taskmanagebuildings.cpp:352-374`). The port's plan record evaporates
/// on load or completion, so the live decals must reserve the footprint themselves
/// (owner behavioural fix 2026-12-19, `docs/analysis/site-placement-classification.md`
/// §4.2.2). Only the footprint is marked — the spacing half (`area_units`) still
/// does not see the decals.
#[test]
fn every_construction_site_decal_marks_the_occupancy_map() {
    for decal in [
        UnitType::LargeTape,
        UnitType::SmallTape,
        UnitType::LargeCones,
        UnitType::SmallCones,
        UnitType::LargeSlab,
        UnitType::SmallSlab,
    ] {
        let mut state = red_state();
        let site = Point::new(20, 20);
        state
            .spawn_unit(decal, TeamId::RED, site, 0)
            .expect("decal");

        let area = build_area_map(&state, TeamId::RED, UnitType::GoldRefinery, &[], &[]);
        let size = crate::production::footprint(decal);

        for dy in 0..size {
            for dx in 0..size {
                let cell = Point::new(site.x + dx, site.y + dy);
                assert!(
                    area.marker(cell) > AREA_FREE,
                    "{decal:?} must occupy {cell:?} on the occupancy map"
                );
            }
        }

        assert!(
            !crate::ai::tasks::create::create_building_site::is_safe_site(
                &state,
                &area,
                UnitType::GoldRefinery,
                Point::new(site.x - 1, site.y),
                crate::team::Cargo::init(),
            ),
            "a candidate overlapping {decal:?} must be rejected"
        );
        assert!(
            crate::ai::tasks::create::create_building_site::is_safe_site(
                &state,
                &area,
                UnitType::GoldRefinery,
                Point::new(site.x + 8, site.y + 8),
                crate::team::Cargo::init(),
            ),
            "a candidate away from {decal:?} stays valid"
        );
    }
}

/// `ClearPathways` (`taskmanagebuildings.cpp:320-350`): when only one perimeter cell
/// of a plant is usable, that cell becomes `AREA_PATHWAY`; the last exit cannot be
/// built over. With two collinear open cells of a 2×2 plant both are reserved.
#[test]
fn clear_pathways_reserves_the_last_open_exit_of_a_plant() {
    let bounds = Rect {
        ulx: 10,
        uly: 10,
        lrx: 12,
        lry: 12,
    };
    let mut map = AreaMap::new();

    // Ring walk order (N, E, S, W from (ulx-1, lry)): (9,11), (9,10), (10,9),
    // (11,9), (12,10), (12,11), (11,12), (10,12). Closed sides are built-in markers.
    for point in [
        (9, 11),
        (9, 10),
        (10, 9),
        (11, 9),
        (12, 10),
        (11, 12),
        (10, 12),
    ] {
        map.set(Point::new(point.0, point.1), AREA_BUILT_IN);
    }
    map.set(Point::new(12, 11), AREA_FREE);

    clear_pathways(&mut map, bounds, 2, false);

    assert_eq!(
        map.marker(Point::new(12, 11)),
        AREA_PATHWAY,
        "the lone open perimeter cell is the reserved exit"
    );
    assert!(
        !map.is_candidate_anchor(Point::new(12, 11)),
        "a new plant cannot be anchored on the reserved exit"
    );
    assert_eq!(
        map.marker(Point::new(12, 10)),
        AREA_BUILT_IN,
        "a closed perimeter cell is not touched"
    );

    let mut map = AreaMap::new();

    for point in [(9, 11), (9, 10), (10, 9), (11, 9), (11, 12), (10, 12)] {
        map.set(Point::new(point.0, point.1), AREA_BUILT_IN);
    }

    clear_pathways(&mut map, bounds, 2, false);

    assert_eq!(map.marker(Point::new(12, 10)), AREA_PATHWAY);
    assert_eq!(map.marker(Point::new(12, 11)), AREA_PATHWAY);
    assert!(!map.is_candidate_anchor(Point::new(12, 10)));
    assert!(!map.is_candidate_anchor(Point::new(12, 11)));
}

/// Factory exit-cell reserve (owner task 2026-12-17): a unit factory always reserves
/// the first open cell of the engine's activation walk as `AREA_PATHWAY`, not only
/// the last open cell. The dense base starts with several open ring cells; protecting
/// only the last one let the second mine cover the light plant's exit cell.
#[test]
fn a_factory_reserves_its_exit_cell() {
    let mut state = red_state();
    state
        .spawn_unit(
            UnitType::LightVehiclePlant,
            TeamId::RED,
            Point::new(10, 10),
            0,
        )
        .expect("light vehicle plant");

    let area = build_area_map(&state, TeamId::RED, UnitType::Radar, &[], &[]);

    // `activation_exit_cell` starts at (ulx-1, lry) = (9,12) and walks N, E, S, W;
    // the first cell is the top-left ring cell (9,11).
    assert_eq!(
        area.marker(Point::new(9, 11)),
        AREA_PATHWAY,
        "the factory's exit cell must be reserved"
    );
    assert!(
        !area.is_candidate_anchor(Point::new(9, 11)),
        "no plan may be anchored on the factory exit cell"
    );

    assert!(
        !crate::ai::tasks::create::create_building_site::is_safe_site(
            &state,
            &area,
            UnitType::Radar,
            Point::new(9, 11),
            crate::team::Cargo::init(),
        ),
        "a building covering the factory exit cell must be rejected"
    );
}

/// `LimitBlockSize`/`ClearBlocks` (`taskmanagebuildings.cpp:503-588`): a
/// built-in block wider than six cells turns the blocked cell attached to it into
/// `AREA_PATHWAY`, so the blocked band cannot grow into a wall.
#[test]
fn limit_block_size_turns_an_oversized_blocked_band_into_a_pathway() {
    let mut map = AreaMap::new();

    // An eleven-cell-wide built-in strip and one blocked cell attached to its west
    // side: the horizontal overhang is wider than the six-cell limit.
    map.fill(10, 10, 21, 12, AREA_BUILT_IN);
    map.set(Point::new(9, 10), AREA_BLOCKED);

    limit_block_size(&mut map, 2);

    assert!(
        map.marker(Point::new(10, 10)) >= 10,
        "the built-in block gets its unique SiteMarker value"
    );
    assert_eq!(
        map.marker(Point::new(9, 10)),
        AREA_PATHWAY,
        "the over-long blocked band becomes a pathway"
    );
}

/// `IsSafeSite`'s ring walk (`taskmanagebuildings.cpp:761-798`): the same building
/// marker (`>= 10`) on two separated arcs of the candidate's perimeter means the
/// candidate would be enclosed by one building and is rejected.
#[test]
fn a_candidate_enclosed_by_one_building_is_rejected() {
    let state = red_state();
    let mut map = AreaMap::new();

    // Left and right arcs of the perimeter of the 2×2 candidate at (20,20), joined
    // by a bridge of the same building outside the perimeter ring.
    for point in [
        (19, 20),
        (19, 21),
        (22, 20),
        (22, 21),
        (18, 21),
        (18, 20),
        (18, 19),
        (18, 18),
        (19, 18),
        (20, 18),
        (21, 18),
        (22, 18),
        (23, 18),
        (23, 19),
        (23, 20),
        (23, 21),
    ] {
        map.set(Point::new(point.0, point.1), AREA_BUILT_IN);
    }
    limit_block_size(&mut map, 2);

    assert!(
        !crate::ai::tasks::create::create_building_site::is_safe_site(
            &state,
            &map,
            UnitType::LightVehiclePlant,
            Point::new(20, 20),
            crate::team::Cargo::init(),
        ),
        "one building on two separated perimeter arcs encloses the candidate"
    );

    // Without the bridge the two arcs are separate buildings with different
    // markers: the candidate is not enclosed.
    let mut map = AreaMap::new();

    for point in [(19, 20), (19, 21), (22, 20), (22, 21)] {
        map.set(Point::new(point.0, point.1), AREA_BUILT_IN);
    }
    limit_block_size(&mut map, 2);

    assert!(
        crate::ai::tasks::create::create_building_site::is_safe_site(
            &state,
            &map,
            UnitType::LightVehiclePlant,
            Point::new(20, 20),
            crate::team::Cargo::init(),
        ),
        "separate buildings on two arcs do not enclose the candidate"
    );
}
