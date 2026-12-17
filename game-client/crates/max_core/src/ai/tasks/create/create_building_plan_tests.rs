//! `find_build_site_for_task` — the connected-site preference.
//!
//! The oracle never tests connectivity when it picks a BUILD SITE
//! (`docs/ai/connected-sites-oracle.md` §2.3); preferring a site next to the main
//! complex is a deliberate port deviation, because the port lacks the oracle's
//! `MarkBuildingAreas` spacing pass and a detached building stalls on its own
//! empty complex until a connector is built (`QA-4AI-01`).

use super::*;
use crate::enums::{Surface, TeamClan};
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

/// Chebyshev distance between a candidate footprint and a 1×1 unit cell: `1`
/// means the two are adjacent (the connection model links diagonals too).
fn footprint_distance(unit_type: UnitType, site: Point, target: Point) -> i32 {
    let size = if unit_type.is_quad() { 2 } else { 1 };
    let dx = (i32::from(site.x) - i32::from(target.x))
        .max(i32::from(target.x) - i32::from(site.x + size - 1))
        .max(0);
    let dy = (i32::from(site.y) - i32::from(target.y))
        .max(i32::from(target.y) - i32::from(site.y + size - 1))
        .max(0);

    dx.max(dy)
}

/// The resource survey of a mining site's own 2×2 footprint
/// (`Survey_GetTotalResourcesInArea(site, 1)`).
fn ore_around(state: &GameState, site: Point) -> i32 {
    let mut ore = 0;

    for dy in 0..2 {
        for dx in 0..2 {
            ore += resource_amount(state, Point::new(site.x + dx, site.y + dy));
        }
    }

    ore
}

/// The old search returned the first free cell at the closest distance (scan
/// order). The connected-site bonus must break such a tie toward the complex: a
/// `Radar` planned from (12,12) with a dump at (14,12) picks the adjacent (13,12),
/// although the scan reaches the non-connected (11,12) first.
#[test]
fn a_build_site_prefers_the_complex_over_the_nearest_free_cell() {
    let mut state = red_state();
    let dump = state
        .spawn_unit(
            UnitType::MaterialStorage,
            TeamId::RED,
            Point::new(14, 12),
            0,
        )
        .expect("MaterialStorage");
    let dump_site = state.unit(dump).expect("dump").grid;

    // A unit on the search origin: the early "the origin itself is free" return
    // must not short-circuit the scored search.
    state
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(12, 12), 0)
        .expect("Tank");

    let site = find_build_site_for_task(
        &state,
        TeamId::RED,
        UnitType::Radar,
        Point::new(12, 12),
        &[],
        &[],
        &[],
        crate::team::Cargo::init(),
    )
    .expect("a free site inside the radius");

    assert_eq!(
        site,
        Point::new(13, 12),
        "the equidistant connected site must win over the first free cell"
    );
    assert_eq!(
        footprint_distance(UnitType::Radar, site, dump_site),
        1,
        "the plan must touch the complex (site {site:?}, dump {dump_site:?})"
    );
}

/// The bonus is scaled below one resource unit: a mining station still follows
/// the deposit even when a connected site is free
/// (`EvaluateSiteValue` is resource-only, `taskmanagebuildings.cpp:593`).
#[test]
fn a_mining_station_still_follows_the_deposit_over_connectivity() {
    let mut state = red_state();
    state
        .spawn_unit(
            UnitType::MaterialStorage,
            TeamId::RED,
            Point::new(14, 14),
            0,
        )
        .expect("MaterialStorage");
    state
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("Tank");

    state.map.resources.set(
        26,
        26,
        ResourceMapEntry::new(20, Some(ResourceKind::Raw), 0x0F),
    );

    let site = find_build_site_for_task(
        &state,
        TeamId::RED,
        UnitType::MiningStation,
        Point::new(20, 20),
        &[],
        &[],
        &[],
        crate::team::Cargo::init(),
    )
    .expect("a free site inside the radius");

    assert_eq!(
        ore_around(&state, site),
        20,
        "the mining station must stand on the deposit (site {site:?})"
    );
}

/// Owner defect (2026-12-17): the construction site must be placed next to the
/// constructor, not at the base while the constructor stands elsewhere. The old
/// search always anchored on the manager's base (`origin`), so a builder that was
/// not at the base was sent across the map to the site. With the builder in
/// `allowed` the search is anchored on its cell, and the unmarked fallback lets
/// the site cover the constructor when no placement band is nearby.
#[test]
fn a_build_site_is_placed_at_the_assigned_constructor() {
    let mut state = red_state();
    state
        .spawn_unit(
            UnitType::MaterialStorage,
            TeamId::RED,
            Point::new(14, 12),
            0,
        )
        .expect("MaterialStorage");
    let builder = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(40, 40), 0)
        .expect("Constructor");

    let site = find_build_site_for_task(
        &state,
        TeamId::RED,
        UnitType::LightVehiclePlant,
        Point::new(14, 12),
        &[],
        &[],
        &[builder],
        crate::team::Cargo::init(),
    )
    .expect("a free site near the constructor");

    assert!(
        footprint_distance(UnitType::LightVehiclePlant, site, Point::new(40, 40)) <= 2,
        "the site must be at the constructor (site {site:?})"
    );
    assert!(
        footprint_distance(UnitType::LightVehiclePlant, site, Point::new(14, 12)) > 8,
        "the site must not stay at the base (site {site:?})"
    );
}

/// The mine's own 2×2 footprint is the surveyed area
/// (`Survey_GetTotalResourcesInArea(site, 1)`): ore one cell outside the footprint
/// does not make the site favorable.
#[test]
fn a_barren_2x2_footprint_is_not_saved_by_ore_in_the_border() {
    let mut state = red_state();
    state.map.resources.set(
        30,
        20,
        ResourceMapEntry::new(20, Some(ResourceKind::Raw), 0x0F),
    );

    assert!(
        !super::super::create_building_site::is_favorable_mining_site(
            &state,
            Point::new(28, 20),
            crate::team::Cargo::init(),
        ),
        "a mine footprint of 0 resources is rejected even with ore in its border"
    );
}

/// Regression for the 4×4 score: a deposit of 8 inside the footprint plus a rich
/// deposit one cell beyond it used to make the edge candidate win. The oracle
/// requires `raw + gold + fuel >= 10` in the footprint itself, so the mining-site
/// search finds no site instead of anchoring on the 8-unit footprint.
#[test]
fn a_mine_site_with_only_eight_footprint_units_is_rejected() {
    let mut state = red_state();
    state.map.resources.set(
        29,
        20,
        ResourceMapEntry::new(8, Some(ResourceKind::Raw), 0x0F),
    );
    state.map.resources.set(
        30,
        20,
        ResourceMapEntry::new(20, Some(ResourceKind::Raw), 0x0F),
    );

    let site = find_build_site_for_task(
        &state,
        TeamId::RED,
        UnitType::MiningStation,
        Point::new(20, 20),
        &[],
        &[],
        &[],
        crate::team::Cargo::init(),
    );

    assert!(
        site.is_none(),
        "a candidate whose own footprint holds 8 units must be rejected: {site:?}"
    );
}

/// S1: a connector whose exact cell is occupied when the builder arrives must not
/// abort — the plan waits and the builder retries (`ai-disconnected-base-oracle.md`
/// §3.3). Aborting dropped the connection and the detached building stayed in its own
/// complex; the replacement could only be planned a turn later and could hit the same
/// obstacle.
#[test]
fn a_blocked_connector_keeps_its_plan_and_retries() {
    use crate::enums::VictoryType;

    let mut state = red_state();
    crate::ai::ai_init(&mut state);
    state.victory_type = VictoryType::Duration;
    state.victory_limit = 200;

    let site = Point::new(12, 12);
    let builder = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, site, 0)
        .expect("engineer");
    state.unit_mut(builder).expect("engineer").storage = 60;

    // Another unit stands on the exact cell: `site_is_free_except` rejects the site.
    state
        .spawn_unit(UnitType::Tank, TeamId::RED, site, 0)
        .expect("occupant");

    let manager = state.ai_append_task(
        TeamId::RED,
        None,
        crate::ai::task::TASK_PRIORITY_MANAGE_BUILDINGS,
        TaskKind::manage_buildings(Point::new(10, 10)),
    );
    let task_id = state.ai_append_task(
        TeamId::RED,
        Some(manager),
        crate::ai::task::TASK_PRIORITY_BUILDING_CONNECTOR,
        TaskKind::create_building(UnitType::Connector, site, Some(manager)),
    );

    let (exists, op_state) = state.with_task_manager(|tm, world| {
        let header = tm.task(task_id).expect("connector task").header();
        let mut kind = tm.task(task_id).expect("connector task").kind.clone();

        if let TaskKind::CreateBuilding {
            builder: task_builder,
            op_state,
            ..
        } = &mut kind
        {
            *task_builder = Some(builder);
            *op_state = create_building_state::BUILDING;
        }

        let mut ctx = TaskCtx::new(tm, world);
        ctx.attach(task_id, builder);
        create_building_begin(&mut kind, &mut ctx, header, builder);

        let exists = ctx.tm.has_task(task_id);
        let op_state = match &kind {
            TaskKind::CreateBuilding { op_state, .. } => *op_state,
            _ => u8::MAX,
        };

        if let Some(task) = ctx.tm.task_mut(task_id) {
            task.kind = kind;
        }

        (exists, op_state)
    });

    assert!(exists, "the connector plan must not be aborted");
    assert_eq!(
        op_state,
        create_building_state::MOVING_TO_SITE,
        "the plan must wait and retry at the occupied cell"
    );
}
