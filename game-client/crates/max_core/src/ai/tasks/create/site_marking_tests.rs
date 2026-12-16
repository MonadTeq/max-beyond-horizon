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
    assert_eq!(
        area.marker(Point::new(10, 10)),
        AREA_BUILT_IN,
        "the plant's own footprint is an obstacle (ClearBuildingAreas)"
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
        &[(plan, 2)],
        &[(plan, 2)],
    );

    assert_eq!(
        without.marker(Point::new(20, 10)),
        AREA_BUILT_IN,
        "ClearPlannedBuildings marks the plan's footprint"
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

/// A building whose order became `ORDER_IDLE` while still unfolded in a factory
/// (`ORDER_STATE_STORE`) or waiting for its builder's exit (`ORDER_STATE_BUILDING_READY`)
/// is not part of the manager's structures yet and must not mark the map.
#[test]
fn a_unit_in_the_hold_does_not_mark_the_map() {
    let mut state = red_state();
    let held = state
        .spawn_unit(UnitType::GunTurret, TeamId::RED, Point::new(20, 20), 0)
        .expect("turret");
    let mut info = state.unit(held).expect("turret").clone();
    info.orders = UnitOrder::Idle;
    info.state = UnitOrderState::Store;
    state.write_unit(held, info);

    let area = build_area_map(&state, TeamId::RED, UnitType::Radar, &[], &[]);

    assert_eq!(
        area.marker(Point::new(20, 20)),
        AREA_FREE,
        "a unit in a factory hold is not a placed structure"
    );
}
