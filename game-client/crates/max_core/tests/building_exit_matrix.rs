//! QA matrix: every 2×2 building × every constructor exit direction.
//!
//! Scenario (owner defect family "the building moves instead of the constructor"):
//! a mobile constructor builds a 2×2 building, the building completes on its
//! construction site (tape/slab), then the player orders the constructor to leave
//! toward one of the cells of the 4×4 click ring around the building. The
//! building must stay on its site (tape anchor, the slab remains under it) and
//! the constructor must leave the footprint and reach the clicked cell.
//!
//! Covered:
//! * the 15 constructor-buildable 2×2 buildings (`max_builder_capability_list`
//!   row `CONSTRCT`);
//! * the three alien 2×2 buildings (`SupportPlant`, `RecreationCenter`,
//!   `MonopoleMine`), which are **not** constructor-buildable by the game rules:
//!   their completion/exit path is exercised through a forced QA build order and
//!   marked `forced` in the diagnostics;
//! * all four start corners of the builder inside the 2×2 footprint;
//! * all twelve clickable cells of the 4×4 ring (four diagonal corners, two
//!   orthogonal side cells per side);
//! * the player's exit order (`ORDER_ACTIVATE`/`IN_TRANSITION`, `move_to` = the
//!   clicked cell, `target_grid` mirrored as in packet 08/P3) and the AI path
//!   (`issue_builder_exit`).

use max_core::enums::{unit_flags, Surface, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::production;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::UnitId;

/// Every 2×2 building type of `SC_UNITS` (`BUILDING` flag = 0x10), in the
/// owner's list order: the fifteen constructor-buildable types first, then the
/// three alien buildings.
const QUAD_BUILDINGS: [UnitType; 18] = [
    UnitType::GoldRefinery,
    UnitType::PowerStation,
    UnitType::Barracks,
    UnitType::Depot,
    UnitType::Hangar,
    UnitType::Dock,
    UnitType::Shipyard,
    UnitType::LightVehiclePlant,
    UnitType::HeavyVehiclePlant,
    UnitType::AirUnitsPlant,
    UnitType::Habitat,
    UnitType::ResearchCentre,
    UnitType::EcoSphere,
    UnitType::TrainingHall,
    UnitType::MiningStation,
    UnitType::SupportPlant,
    UnitType::RecreationCenter,
    UnitType::MonopoleMine,
];

/// The 12 clickable cells of the 4×4 ring around a 2×2 building at `site` —
/// `GameManager_IsUnitNextToPosition` bounds `grid-1..=grid+2`: four diagonal
/// corners and two orthogonal cells per side. The label is the direction
/// (diagonal or orthogonal) used by the QA matrix.
fn ring_targets(site: Point) -> Vec<(&'static str, Point)> {
    vec![
        ("diag-NW", Point::new(site.x - 1, site.y - 1)),
        ("ortho-N1", Point::new(site.x, site.y - 1)),
        ("ortho-N2", Point::new(site.x + 1, site.y - 1)),
        ("diag-NE", Point::new(site.x + 2, site.y - 1)),
        ("ortho-E1", Point::new(site.x + 2, site.y)),
        ("ortho-E2", Point::new(site.x + 2, site.y + 1)),
        ("diag-SE", Point::new(site.x + 2, site.y + 2)),
        ("ortho-S1", Point::new(site.x + 1, site.y + 2)),
        ("ortho-S2", Point::new(site.x, site.y + 2)),
        ("diag-SW", Point::new(site.x - 1, site.y + 2)),
        ("ortho-W1", Point::new(site.x - 1, site.y + 1)),
        ("ortho-W2", Point::new(site.x - 1, site.y)),
    ]
}

fn is_water_only(unit_type: UnitType) -> bool {
    max_core::access::unit_type_land_type(unit_type) == max_core::access::SURFACE_TYPE_WATER
}

/// A fresh game: one player team, uniform terrain (land, or water for the
/// water-only `Dock`/`Shipyard`), a constructor with ample storage.
fn fresh_state(unit_type: UnitType) -> (GameUniverse, UnitId) {
    let mut state = GameUniverse::default();
    state.teams_mut()[0].team_type = TeamKind::Player;
    state.team_units_table_mut()[0] = max_core::TeamUnits::with_clan(max_core::TeamClan::Random);
    state.team_units_table_mut()[0].set_gold(100);
    let surface = if is_water_only(unit_type) {
        Surface::WATER
    } else {
        Surface::LAND
    };
    for y in 0..MAP_HEIGHT {
        for x in 0..MAP_WIDTH {
            let _ = state.map_mut().surface.set(x, y, surface);
        }
    }
    let constructor = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(20, 20), 0)
        .expect("constructor");
    state.unit_mut(constructor).expect("constructor").storage = 30000;
    (state, constructor)
}

fn find_type(state: &GameUniverse, unit_type: UnitType) -> Option<UnitId> {
    state.snapshot().unit_ids_in_order().into_iter().find(|id| {
        state
            .snapshot()
            .unit(*id)
            .is_some_and(|unit| unit.unit_type == unit_type)
    })
}

fn production_turn(state: &mut GameUniverse) {
    state.manage_economy(TeamId::RED);
    state.progress_build_state(TeamId::RED);
}

/// A completed building on its site, the constructor waiting on the site in
/// `ORDER_BUILD`/`ORDER_STATE_UNIT_READY` at the corner `start` `(dx, dy)` of
/// the 2×2. `forced` bypasses the constructor capability (`BUILDABLE`) only for
/// the three alien buildings, which the game rules do not let a constructor build.
fn build_to_completion(
    unit_type: UnitType,
    start: Point,
    forced: bool,
) -> (GameUniverse, UnitId, UnitId, Point) {
    let (mut state, constructor) = fresh_state(unit_type);
    let site = if forced {
        // A site covering the builder (the player's site-selection cursor picks
        // one of the four anchors covering the builder).
        let site = Point::new(20, 20);
        state
            .deploy_construction_site(constructor, unit_type, site)
            .expect("forced construction site");
        let turns = {
            let manager = state.production_manager(TeamId::RED);
            manager.turns_to_build(unit_type)
        };
        {
            let unit = state.unit_mut(constructor).expect("constructor");
            unit.build_list = vec![unit_type];
            unit.build_rate = 1;
            unit.build_time = turns.clamp(1, i32::from(u8::MAX)) as u8;
            unit.target_grid = site;
            unit.orders = UnitOrder::Build;
            unit.state = UnitOrderState::Init;
            unit.build_paused = false;
        }
        let mut data = state.snapshot().order_data(constructor);
        data.move_to = site;
        state.set_order_data(constructor, data);
        site
    } else {
        let mut manager = state.production_manager(TeamId::RED);
        manager
            .enqueue(constructor, unit_type)
            .expect("constructor must be able to build the type");
        let report = manager.commit(constructor).expect("site");
        report.site
    };

    // The builder stands on one of the four cells of the 2×2 site
    // (`site_anchor_for_cursor` / `PositionInTape` ENTER); the build order keeps
    // the site cell as its target.
    let start_cell = Point::new(site.x + start.x, site.y + start.y);
    if let Some(mut unit) = state.snapshot().unit(constructor).cloned() {
        unit.grid = start_cell;
        unit.target_grid = site;
        state.write_unit(constructor, unit);
    }

    for _ in 0..400 {
        production_turn(&mut state);
        if find_type(&state, unit_type).is_some() {
            break;
        }
    }

    let building_id = find_type(&state, unit_type)
        .unwrap_or_else(|| panic!("{unit_type:?} was not completed by the constructor"));
    (state, constructor, building_id, site)
}

/// Leave through `target` (the player's `ORDER_ACTIVATE`/`IN_TRANSITION` with
/// `move_to` = clicked cell; packet 08/P3 also mirrors `target_grid`) and check
/// the whole sequence.
fn run_exit(unit_type: UnitType, start: Point, start_label: &str, target_label: &str) {
    let forced = !production::can_build(UnitType::Constructor, unit_type);
    let (mut state, constructor, building_id, site) = build_to_completion(unit_type, start, forced);
    let target = ring_targets(site)
        .into_iter()
        .find_map(|(label, point)| (label == target_label).then_some(point))
        .expect("known ring cell");
    let forced_note = if forced {
        " (forced: not constructor-buildable)"
    } else {
        ""
    };
    let label = format!("{unit_type:?}/{start_label}/{target_label}{forced_note}");

    let building = state.snapshot().unit(building_id).expect("building");
    assert_eq!(
        building.grid, site,
        "{label}: the building is not on its site at completion"
    );
    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, site)
            .is_some(),
        "{label}: the site tape is gone before the exit"
    );

    if let Some(mut unit) = state.snapshot().unit(constructor).cloned() {
        unit.target_grid = target;
        state.write_unit(constructor, unit);
    }
    let mut data = state.snapshot().order_data(constructor);
    data.move_to = target;
    state.set_order_data(constructor, data);
    state.set_order(
        constructor,
        UnitOrder::Activate,
        UnitOrderState::InTransition,
    );

    let mut left = false;
    let mut unfolded = false;
    let mut parked = None;
    for _ in 0..400 {
        state.tick();
        let building = state.snapshot().unit(building_id).expect("building alive");
        let builder = state.snapshot().unit(constructor).expect("builder alive");
        // `PositionInTape` LEAVE restores `ORDER_ACTIVATE`/`BUILD_IN_PROGRESS`
        // after its four 8 px steps: the builder has just parked on the
        // footprint corner facing the clicked cell (`GetTargetUnitAngle` is
        // measured from the tape-centre pixel, not from the builder's corner):
        if parked.is_none()
            && builder.orders == UnitOrder::Activate
            && builder.state == UnitOrderState::BuildInProgress
        {
            parked = Some(builder.grid);
        }
        left |= !production::unit_bounds_contains(building, builder.grid);
        unfolded |=
            building.orders != UnitOrder::Idle || building.state != UnitOrderState::BuildingReady;
        if left && unfolded {
            break;
        }
    }

    let expected_park = Point::new(
        site.x + if target.x > site.x { 1 } else { 0 },
        site.y + if target.y > site.y { 1 } else { 0 },
    );
    assert_eq!(
        parked,
        Some(expected_park),
        "{label}: the constructor parked on the wrong footprint corner after the tape leave"
    );

    let building = state.snapshot().unit(building_id).expect("building alive");
    let builder = state.snapshot().unit(constructor).expect("builder alive");

    assert_eq!(
        building.grid, site,
        "{label}: the BUILDING moved off its site (to {:?})",
        building.grid
    );
    assert!(
        left,
        "{label}: the constructor did not leave the footprint (orders {:?}/{:?}, grid {:?}, target {:?})",
        builder.orders, builder.state, builder.grid, target
    );
    assert!(
        unfolded,
        "{label}: the building did not unfold after the exit"
    );
    assert_eq!(
        builder.grid, target,
        "{label}: the constructor did not reach the clicked cell"
    );
    assert_eq!(
        find_type(&state, unit_type),
        Some(building_id),
        "{label}: exactly one completed building"
    );
    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, site)
            .is_none(),
        "{label}: the tape must be removed"
    );

    let slab = state
        .snapshot()
        .units_at(site)
        .iter()
        .filter_map(|id| state.snapshot().unit(*id))
        .any(|unit| unit.unit_type == UnitType::LargeSlab);
    if max_core::access::unit_type_flags(unit_type) & unit_flags::REQUIRES_SLAB != 0 {
        assert!(slab, "{label}: the slab must stay under the building");
    } else {
        assert!(!slab, "{label}: a type without REQUIRES_SLAB has no slab");
    }
}

/// The constructor's capability set is exactly the fifteen non-alien 2×2
/// buildings; the three alien buildings are not buildable by any builder in
/// `default.game_rules.lua` (`max_builder_capability_list`).
#[test]
fn constructor_capability_is_the_fifteen_non_alien_quad_buildings() {
    let buildable: Vec<UnitType> = QUAD_BUILDINGS
        .iter()
        .copied()
        .filter(|unit_type| production::can_build(UnitType::Constructor, *unit_type))
        .collect();
    assert_eq!(buildable.len(), 15, "CONSTRCT builds fifteen 2×2 types");

    for alien in [
        UnitType::SupportPlant,
        UnitType::RecreationCenter,
        UnitType::MonopoleMine,
    ] {
        assert!(
            !production::can_build(UnitType::Constructor, alien),
            "{alien:?} must not be constructor-buildable"
        );
        assert!(
            production::builder_type(alien).is_none(),
            "{alien:?} is an alien building and has no builder capability row"
        );
    }
}

/// The inventory of 2×2 **buildings** in `SC_UNITS` is exactly the 18 listed
/// types (the other 2×2-flagged types are the large decorations: slab, tape,
/// cones and large rubble).
#[test]
fn quad_building_inventory_matches_unit_types() {
    for unit_type in QUAD_BUILDINGS {
        assert_eq!(
            production::footprint(unit_type),
            2,
            "{unit_type:?} must be 2×2"
        );
        assert_eq!(
            max_core::classification::ObjectKind::classify(unit_type),
            max_core::classification::ObjectKind::Unit,
            "{unit_type:?} must be a unit type"
        );
    }

    let quad_buildings: Vec<UnitType> = UnitType::ALL
        .iter()
        .copied()
        .filter(|unit_type| {
            production::footprint(*unit_type) == 2
                && max_core::classification::ObjectKind::classify(*unit_type)
                    == max_core::classification::ObjectKind::Unit
        })
        .collect();
    assert_eq!(
        quad_buildings.len(),
        18,
        "eighteen 2×2 buildings in SC_UNITS"
    );
    for unit_type in QUAD_BUILDINGS {
        assert!(
            quad_buildings.contains(&unit_type),
            "{unit_type:?} is missing from the 2×2 building inventory"
        );
    }
}

/// The 18 × 4 × 12 matrix (building × start corner × exit ring cell).
///
/// Every entry must satisfy: building stays at `site`, constructor leaves the
/// footprint and reaches the clicked cell, the building unfolds, the tape is
/// removed, the slab (when `REQUIRES_SLAB`) stays.
#[test]
fn all_2x2_buildings_keep_their_site_for_every_exit_direction() {
    let corners = [
        ("builder@NW", Point::new(0, 0)),
        ("builder@NE", Point::new(1, 0)),
        ("builder@SW", Point::new(0, 1)),
        ("builder@SE", Point::new(1, 1)),
    ];
    let mut failures = Vec::new();

    for unit_type in QUAD_BUILDINGS {
        for (corner_label, start) in corners {
            for target_label in [
                "diag-NW", "ortho-N1", "ortho-N2", "diag-NE", "ortho-E1", "ortho-E2", "diag-SE",
                "ortho-S1", "ortho-S2", "diag-SW", "ortho-W1", "ortho-W2",
            ] {
                // The target cell is resolved from the site the build order
                // picked inside `run_exit`.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run_exit(unit_type, start, corner_label, target_label);
                }));
                if let Err(payload) = result {
                    let message = payload
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_else(|| "panic".to_string());
                    failures.push(format!(
                        "{unit_type:?}/{corner_label}/{target_label}: {message}"
                    ));
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "2×2 building exit matrix failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The AI exit path — `issue_builder_exit` (`TaskActivate::Activate`): the same
/// invariant for every building and every builder start corner. The AI chooses
/// its own cell (`builder_exit_cell`); the building must still stay on its site
/// and the constructor must still leave.
#[test]
fn ai_builder_exit_keeps_the_building_on_its_site() {
    let corners = [
        ("builder@NW", Point::new(0, 0)),
        ("builder@NE", Point::new(1, 0)),
        ("builder@SW", Point::new(0, 1)),
        ("builder@SE", Point::new(1, 1)),
    ];
    let mut failures = Vec::new();

    for unit_type in QUAD_BUILDINGS {
        for (corner_label, start) in corners {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let forced = !production::can_build(UnitType::Constructor, unit_type);
                let (mut state, constructor, building_id, site) =
                    build_to_completion(unit_type, start, forced);

                assert!(
                    state.issue_builder_exit(constructor),
                    "{unit_type:?}/{corner_label}: the AI exit order was not issued"
                );

                let mut unfolded = false;
                for _ in 0..400 {
                    state.tick();
                    let building = state.snapshot().unit(building_id).expect("building alive");
                    if building.orders != UnitOrder::Idle
                        || building.state != UnitOrderState::BuildingReady
                    {
                        unfolded = true;
                        break;
                    }
                }

                let building = state.snapshot().unit(building_id).expect("building alive");
                let builder = state.snapshot().unit(constructor).expect("builder alive");
                assert_eq!(
                    building.grid, site,
                    "{unit_type:?}/{corner_label}: the AI exit moved the building"
                );
                assert!(
                    unfolded,
                    "{unit_type:?}/{corner_label}: the building did not unfold after the AI exit"
                );
                assert!(
                    !production::unit_bounds_contains(building, builder.grid),
                    "{unit_type:?}/{corner_label}: the constructor stayed in the footprint"
                );
                assert!(
                    state
                        .snapshot()
                        .construction_utility(TeamId::RED, site)
                        .is_none(),
                    "{unit_type:?}/{corner_label}: the tape must be removed"
                );
            }));
            if let Err(payload) = result {
                let message = payload
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "panic".to_string());
                failures.push(format!("{unit_type:?}/{corner_label}: {message}"));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "AI exit failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The real player order flow: the site covers the builder (cursor-selected
/// anchor), `ORDER_BUILD`/`INIT` goes through the order machine
/// (`StartBuilding` → `PositionInTape` ENTER → `BuildInProgress`), production
/// turns advance the construction, then the exit click reveals the building.
/// This guards the path that the QA `commit` helper bypasses by teleporting the
/// builder onto the site.
#[test]
fn player_order_flow_completes_and_exits_with_the_building_in_place() {
    for unit_type in QUAD_BUILDINGS
        .iter()
        .copied()
        .filter(|unit_type| production::can_build(UnitType::Constructor, *unit_type))
    {
        let (mut state, constructor) = fresh_state(unit_type);
        let site = Point::new(20, 20);
        let turns = {
            let manager = state.production_manager(TeamId::RED);
            manager.turns_to_build(unit_type)
        };
        {
            let unit = state.unit_mut(constructor).expect("constructor");
            unit.build_list = vec![unit_type];
            unit.build_rate = 1;
            unit.build_time = turns.clamp(1, i32::from(u8::MAX)) as u8;
            unit.target_grid = site;
            unit.orders = UnitOrder::Build;
            unit.state = UnitOrderState::Init;
            unit.build_paused = false;
        }
        let mut data = state.snapshot().order_data(constructor);
        data.move_to = site;
        state.set_order_data(constructor, data);
        state
            .deploy_construction_site(constructor, unit_type, site)
            .expect("site on the builder's cell");

        for _ in 0..400 {
            for _ in 0..8 {
                state.tick();
            }
            production_turn(&mut state);
            if find_type(&state, unit_type).is_some() {
                break;
            }
        }

        let building_id =
            find_type(&state, unit_type).unwrap_or_else(|| panic!("{unit_type:?} not completed"));
        let building = state.snapshot().unit(building_id).expect("building");
        assert_eq!(
            building.grid, site,
            "{unit_type:?}: the building is not on the site chosen in site selection"
        );
        assert_eq!(
            (building.orders, building.state),
            (UnitOrder::Idle, UnitOrderState::BuildingReady),
            "{unit_type:?}: the building waits for the builder"
        );
        let builder = state.snapshot().unit(constructor).expect("builder");
        assert!(
            production::unit_bounds_contains(building, builder.grid),
            "{unit_type:?}: the builder must wait inside the 2×2 (started at the site anchor)"
        );

        // Leave toward the SE diagonal ring cell.
        let target = Point::new(site.x + 2, site.y + 2);
        if let Some(mut unit) = state.snapshot().unit(constructor).cloned() {
            unit.target_grid = target;
            state.write_unit(constructor, unit);
        }
        let mut data = state.snapshot().order_data(constructor);
        data.move_to = target;
        state.set_order_data(constructor, data);
        state.set_order(
            constructor,
            UnitOrder::Activate,
            UnitOrderState::InTransition,
        );

        let mut unfolded = false;
        for _ in 0..400 {
            state.tick();
            let building = state.snapshot().unit(building_id).expect("building alive");
            if building.orders != UnitOrder::Idle || building.state != UnitOrderState::BuildingReady
            {
                unfolded = true;
                break;
            }
        }

        let building = state.snapshot().unit(building_id).expect("building alive");
        let builder = state.snapshot().unit(constructor).expect("builder alive");
        assert_eq!(
            building.grid, site,
            "{unit_type:?}: the player exit moved the building"
        );
        assert!(unfolded, "{unit_type:?}: the building did not unfold");
        assert_eq!(
            builder.grid, target,
            "{unit_type:?}: the constructor did not reach the exit cell"
        );
    }
}
