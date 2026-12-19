//! AI connectors — the connection assistant pulls a detached base building into
//! the base complex.
//!
//! # The defect
//!
//! QA-4AI-01 (`docs/qa/four-ai-match-observation-2026-12-08.md` §3.2): the AI
//! completed a `LightVehiclePlant` one cell away from its base buildings, the
//! two sides did not touch, so the factory formed its **own 1-member complex**
//! with `material = 0`; a production order started against the team stock and
//! then waited forever for raw material its own complex never had.
//!
//! The oracle does not leave the building detached: `TaskConnectionAssistant`
//! calls `TaskManageBuildings::ReconnectBuildings` every turn
//! (`taskmanagebuildings.cpp:2441`), which orders `CNCT_4W` connectors along the
//! straight orthogonal path from a disconnected building to the connected base
//! (`MakeConnectors`, `:1352`). A finished connector joins the complexes
//! (`UnitsManager_UpdateConnectors`), so the factory starts sharing the base
//! stock. The port did not port that path (`MakeConnectors` was listed as
//! "P7 not ported"), which is why the four-AI match stalls.
//!
//! These scenarios use the real turn machine (`next_team` → economy +
//! `Ai_BeginTurn` → packet 06 → `finish_turn`), see `support/phase5.rs`.

mod support;

use max_core::enums::{AiStrategy, Opponent, UnitOrder, UnitType};
use max_core::geo::Point;
use max_core::team::TeamId;
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;
use support::phase5::{green_base, play_rounds, put_ore, spawn, strategy_state, ROUND_TICKS};

/// The raw material the base dump holds before the connector is built.
const BASE_RAW: i16 = 200;

/// Marks a unit as powered on — a complex member in the oracle's sense.
fn power_on(universe: &mut GameUniverse, unit: UnitId) {
    universe.unit_mut(unit).expect("unit").orders = UnitOrder::PowerOn;
}

/// A RED base with a connected complex (mine + material dump + power generator),
/// an idle engineer that can build connectors, and a **detached**
/// `LightVehiclePlant` one cell east of the power generator.
///
/// The one-cell gap is deliberately narrow: a 2×2 AI plan cannot be placed in
/// it, while a 1×1 connector can — the same shape as the QA-4AI-01 factory.
/// `wall` fills the gap with `SmallRubble`: a connector cannot be ordered on an
/// occupied cell, so the route search has to go around the blocked line (the
/// QA-4AI-01 tank wall).
fn base_with_a_detached_factory(wall: bool) -> (GameUniverse, UnitId, UnitId) {
    let mut state = strategy_state(AiStrategy::TankHorde, Opponent::Average);
    // The one-shot builder search and the committed-builder slot make the single
    // engineer finish the manager's earlier plans before the connector gets it; the
    // scenarios therefore run longer than the default 50-round duration.
    state.set_victory_limit(200);
    green_base(&mut state, Point::new(30, 30));

    put_ore(&mut state, Point::new(8, 8), 60);

    // The base complex: mine → material dump → power generator, all adjacent.
    let mine = spawn(
        &mut state,
        UnitType::MiningStation,
        TeamId::RED,
        Point::new(8, 8),
    );
    power_on(&mut state, mine);

    let dump = spawn(
        &mut state,
        UnitType::MaterialStorage,
        TeamId::RED,
        Point::new(8, 10),
    );
    state.unit_mut(dump).expect("dump").storage = BASE_RAW;

    let generator = spawn(
        &mut state,
        UnitType::PowerGenerator,
        TeamId::RED,
        Point::new(10, 8),
    );
    power_on(&mut state, generator);

    // The detached production building: `(13, 8)..(14, 9)`; the base ends at
    // `x = 11`, so column 12 is a one-cell gap — not adjacent to the complex.
    let factory = spawn(
        &mut state,
        UnitType::LightVehiclePlant,
        TeamId::RED,
        Point::new(13, 8),
    );
    power_on(&mut state, factory);

    // The blocked variant: a connector cannot be ordered on an occupied cell.
    if wall {
        for y in [8, 9] {
            spawn(
                &mut state,
                UnitType::SmallRubble,
                TeamId::RED,
                Point::new(12, y),
            );
        }
    }

    // The builder for the connectors (the oracle's `CNCT_4W` builder is the
    // engineer) and a combat unit so the victory check does not close the match.
    let engineer = spawn(
        &mut state,
        UnitType::Engineer,
        TeamId::RED,
        Point::new(16, 10),
    );
    state.unit_mut(engineer).expect("engineer").storage = 20;

    spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(20, 20));

    (state, factory, mine)
}

/// The complex of a unit, as the snapshot sees it.
fn complex_of(universe: &GameUniverse, unit: UnitId) -> Option<max_core::team::ComplexId> {
    universe.snapshot().unit(unit).and_then(|unit| unit.complex)
}

/// The raw material of a unit's complex.
fn complex_raw(universe: &GameUniverse, unit: UnitId) -> i32 {
    let state = universe.snapshot();
    let Some(complex) = state.unit(unit).and_then(|unit| unit.complex) else {
        return 0;
    };
    state.get_cargo_info(TeamId::RED, complex).0.raw
}

/// The red team's connector units.
fn red_connectors(universe: &GameUniverse) -> Vec<UnitId> {
    let snapshot = universe.snapshot();
    snapshot
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            snapshot.unit(*id).is_some_and(|unit| {
                unit.team == TeamId::RED && unit.unit_type == UnitType::Connector
            })
        })
        .collect()
}

/// The sites of the team's ordered connector constructions (`MakeConnectors`).
fn planned_connector_sites(universe: &GameUniverse) -> Vec<Point> {
    use max_core::ai::TaskKind;

    universe
        .snapshot()
        .ai()
        .task_manager
        .tasks()
        .iter()
        .filter_map(|task| match &task.kind {
            TaskKind::CreateBuilding {
                unit_type: UnitType::Connector,
                site,
                ..
            } => Some(*site),
            _ => None,
        })
        .collect()
}

/// S2/S3 contract: after one AI turn, **every** detached non-ignored building of
/// the base has a `CNCT_4W` plan on its own ring. The connection assistant iterates
/// the manager's units (`ReconnectBuildings`, `taskmanagebuildings.cpp:2441`); an
/// uncommitted building plan must not suppress the connector (S2), and a building
/// whose order is `ORDER_IDLE` after a load must still be registered (S3).
#[test]
fn every_detached_building_gets_a_connector_plan() {
    let (mut state, _factory, mine) = base_with_a_detached_factory(false);

    // A second detached building (its own 2×2 complex) that the manager learns on
    // the first turn.
    let refinery = spawn(
        &mut state,
        UnitType::GoldRefinery,
        TeamId::RED,
        Point::new(13, 12),
    );
    power_on(&mut state, refinery);

    let (_, over) = play_rounds(&mut state, 1, ROUND_TICKS);
    assert!(!over, "the match must stay open");

    let snapshot = state.snapshot();
    let base_complex = complex_of(&state, mine);
    let plans = planned_connector_sites(&state);
    let ignored = [
        UnitType::Connector,
        UnitType::WaterPlatform,
        UnitType::Bridge,
        UnitType::GunTurret,
        UnitType::Artillery,
        UnitType::MissileLauncher,
        UnitType::AntiAir,
        UnitType::Radar,
    ];

    let mut detached = 0usize;

    for id in snapshot.unit_ids_in_order() {
        let Some(unit) = snapshot.unit(id) else {
            continue;
        };

        if unit.team != TeamId::RED
            || ignored.contains(&unit.unit_type)
            || unit.complex == base_complex
            || unit.complex.is_none()
        {
            continue;
        }

        detached += 1;

        let size = if unit.is_quad() { 2 } else { 1 };
        let mut touches_plan = false;

        for dy in 0..size {
            for dx in 0..size {
                let cell = Point::new(unit.grid.x + dx, unit.grid.y + dy);

                for neighbour in [
                    Point::new(cell.x - 1, cell.y),
                    Point::new(cell.x + 1, cell.y),
                    Point::new(cell.x, cell.y - 1),
                    Point::new(cell.x, cell.y + 1),
                ] {
                    let inside_footprint = neighbour.x >= unit.grid.x
                        && neighbour.x < unit.grid.x + size
                        && neighbour.y >= unit.grid.y
                        && neighbour.y < unit.grid.y + size;

                    if !inside_footprint && plans.contains(&neighbour) {
                        touches_plan = true;
                    }
                }
            }
        }

        assert!(
            touches_plan,
            "the detached {:?} at {:?} must have a CNCT_4W plan on its ring, plans: {plans:?}",
            unit.unit_type, unit.grid
        );
    }

    assert_eq!(
        detached, 2,
        "the factory and the refinery are the detached buildings"
    );
}

/// QA-4AI-01: a finished factory outside the base complex gets a connector chain
/// from the connection assistant, the complexes merge and the factory sees the
/// base raw material.
#[test]
fn the_connection_assistant_merges_a_detached_factory_into_the_base_complex() {
    let (mut state, factory, mine) = base_with_a_detached_factory(false);

    // Before the fix the factory is a separate 1-member complex with no stock.
    let factory_complex = complex_of(&state, factory).expect("the factory has a complex");
    let base_complex = complex_of(&state, mine).expect("the mine has a complex");
    assert_ne!(
        factory_complex, base_complex,
        "the scenario must start with the factory outside the base complex"
    );
    assert_eq!(
        complex_raw(&state, factory),
        0,
        "the detached factory must start with no material of its own"
    );

    let (_, over) = play_rounds(&mut state, 42, ROUND_TICKS);
    assert!(!over, "the match must stay open");

    let snapshot = state.snapshot();

    // A connector was built between the factory and the base.
    let connectors: Vec<UnitId> = snapshot
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            snapshot
                .unit(*id)
                .map(|unit| unit.team == TeamId::RED && unit.unit_type == UnitType::Connector)
                .unwrap_or(false)
        })
        .collect();

    assert!(
        !connectors.is_empty(),
        "the AI must build a connector to the detached factory"
    );

    // The connector stands in the one-cell gap between the factory and the base
    // (column 12), so the merge below is the connector's doing and not the side
    // effect of another building.
    let gap = [Point::new(12, 8), Point::new(12, 9)];
    assert!(
        connectors.iter().any(|id| snapshot
            .unit(*id)
            .map(|unit| gap.contains(&unit.grid))
            .unwrap_or(false)),
        "the connector must fill the gap between the factory and the base"
    );

    // The complexes merged: the factory left its 1-member complex.
    let factory_complex = snapshot
        .unit(factory)
        .and_then(|unit| unit.complex)
        .expect("the factory still has a complex");
    let base_complex = snapshot
        .unit(mine)
        .and_then(|unit| unit.complex)
        .expect("the mine still has a complex");

    assert_eq!(
        factory_complex, base_complex,
        "the connector must merge the factory into the base complex"
    );

    assert!(
        snapshot
            .unit(factory)
            .map(|unit| unit.connectors != 0)
            .unwrap_or(false),
        "the factory must carry a CONNECTOR_* bit after the merge"
    );

    // The merged complex carries the base raw material, so a production order
    // can be paid from the factory's own complex.
    assert!(
        snapshot.get_cargo_info(TeamId::RED, factory_complex).0.raw > 0,
        "the factory complex must see the base raw material after the merge"
    );
}

/// QA-4AI-01 with the straight line blocked: the gap cells carry rubble, so no
/// connector can be ordered on them (the GRAY factory behind its own tanks).
/// The connection assistant must route around the blocked cells and still merge
/// the factory with the base.
#[test]
fn the_connection_route_goes_around_a_blocked_gap() {
    let (mut state, factory, mine) = base_with_a_detached_factory(true);

    assert_ne!(
        complex_of(&state, factory),
        complex_of(&state, mine),
        "the scenario must start with the factory outside the base complex"
    );

    let (_, over) = play_rounds(&mut state, 42, ROUND_TICKS);
    assert!(!over, "the match must stay open");

    let snapshot = state.snapshot();

    let connectors: Vec<UnitId> = snapshot
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            snapshot
                .unit(*id)
                .map(|unit| unit.team == TeamId::RED && unit.unit_type == UnitType::Connector)
                .unwrap_or(false)
        })
        .collect();

    assert!(
        !connectors.is_empty(),
        "the AI must route the connector around the blocked gap"
    );

    // The blocked cells stay empty: the route went around them.
    let blocked = [Point::new(12, 8), Point::new(12, 9)];
    assert!(
        connectors.iter().all(|id| snapshot
            .unit(*id)
            .map(|unit| !blocked.contains(&unit.grid))
            .unwrap_or(false)),
        "no connector may stand on a blocked cell"
    );

    let factory_complex = snapshot
        .unit(factory)
        .and_then(|unit| unit.complex)
        .expect("the factory still has a complex");
    let base_complex = snapshot
        .unit(mine)
        .and_then(|unit| unit.complex)
        .expect("the mine still has a complex");

    assert_eq!(
        factory_complex, base_complex,
        "the routed connector chain must merge the factory into the base complex"
    );

    assert!(
        snapshot.get_cargo_info(TeamId::RED, factory_complex).0.raw > 0,
        "the merged factory complex must see the base raw material"
    );
}

/// The destruction repair: a destroyed connector splits the complex
/// (`UnitsManager_RemoveConnections` → `DetachComplex`), and the next AI turn
/// orders a replacement `CNCT_4W` at the lost cell, which merges the two
/// components again.
///
/// `TaskConnectionAssistant::BeginTurn` calls `ReconnectBuildings` every turn
/// (`taskconnectionassistant.cpp:37`) and that pass is a whole-board recompute,
/// so no special split event is needed: the detached building fails the
/// "already connected" early-out and `ConnectBuilding` orders the new chain
/// (`taskmanagebuildings.cpp:2441-2519`, `docs/ai/connected-sites-oracle.md`
/// §3.2). The repair is ordered at the START of the next turn, not at the moment
/// of destruction (`TaskManageBuildings::RemoveUnit` only forgets the unit).
#[test]
fn a_destroyed_connector_splits_the_complex_and_is_replaced_on_the_next_turn() {
    let (mut state, factory, mine) = base_with_a_detached_factory(false);

    // The first chain: the connection assistant merges the factory into the base.
    let (_, over) = play_rounds(&mut state, 42, ROUND_TICKS);
    assert!(!over, "the match must stay open");
    assert_eq!(
        complex_of(&state, factory),
        complex_of(&state, mine),
        "the scenario must start from a merged complex"
    );

    // The link that closes the one-cell gap: a connector in column 12.
    let gap = [Point::new(12, 8), Point::new(12, 9)];
    let (bridge, bridge_site) = red_connectors(&state)
        .into_iter()
        .find_map(|id| {
            let site = state.snapshot().unit(id).map(|unit| unit.grid)?;
            gap.contains(&site).then_some((id, site))
        })
        .expect("the connector stands in the gap between the base and the factory");

    // The builder may still stand on the connector cell after the long walk; move it
    // aside so the repair can be ordered at the destroyed cell (as it would once the
    // builder has left in the normal flow).
    for id in state.snapshot().unit_ids_in_order() {
        if id == bridge {
            continue;
        }

        let Some(unit) = state.snapshot().unit(id).cloned() else {
            continue;
        };

        if unit.team == TeamId::RED
            && unit.unit_type == UnitType::Engineer
            && unit.grid == bridge_site
        {
            let mut moved = unit;
            moved.grid = Point::new(16, 10);
            moved.target_grid = moved.grid;
            moved.path = None;
            moved.orders = UnitOrder::Await;
            moved.state = max_core::enums::UnitOrderState::ExecutingOrder;
            state.write_unit(id, moved);
        }
    }

    // Destruction: the connected graph loses its link and splits in two.
    state.destroy_unit(bridge);
    assert_ne!(
        complex_of(&state, factory),
        complex_of(&state, mine),
        "destroying the only connector must split the complex"
    );

    // The next AI turn orders the repair at the destroyed cell.
    let (_, over) = play_rounds(&mut state, 1, ROUND_TICKS);
    assert!(!over, "the match must stay open");
    let plans = planned_connector_sites(&state);
    assert!(
        plans.contains(&bridge_site),
        "the connection assistant must order a replacement connector at {bridge_site:?} on the next turn, plans: {plans:?}"
    );

    // The replacement is built and the two components are one complex again.
    let (_, over) = play_rounds(&mut state, 24, ROUND_TICKS);
    assert!(!over, "the match must stay open");
    assert_eq!(
        complex_of(&state, factory),
        complex_of(&state, mine),
        "the replacement connector must merge the complexes again"
    );
    // The id of the destroyed connector may be reused by the new unit; the cell is
    // the identity of the repair.
    assert!(
        red_connectors(&state).into_iter().any(|id| state
            .snapshot()
            .unit(id)
            .map(|unit| unit.grid)
            == Some(bridge_site)),
        "the replacement connector must be built at the destroyed cell {bridge_site:?}"
    );
}
