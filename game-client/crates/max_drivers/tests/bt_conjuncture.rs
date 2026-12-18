//! The conjuncture-driven per-type branches of the training tree
//! (`docs/ai/defense-conjuncture-strategy.md` §4, §5, §8.3).
//!
//! These tests pin the wired behavior through the public driver:
//!
//! * the defense `UtilitySelector` dispatches on `defense_weight(T)` and breaks
//!   ties in declaration order;
//! * each threat type orders its real countermeasure — a turret/anti-air/training
//!   hall, a type-matched reserve, or the infiltration perimeter patrol;
//! * each threat type's searcher takes a `Move` into its search domain (sea, sky,
//!   land, own perimeter) even with no enemy visible;
//! * two runs of one seed and one event sequence produce the same commands and the
//!   same conjuncture posture (the two-run pin).
//!
//! Test placement: `docs/development/test-organization.md` — integration through
//! the public API lives in `tests/`, not in `src/`.

use max_core::enums::{GameStateType, PlayMode, Surface, UnitOrder, UnitType};
use max_core::geo::{Point, MAP_TILES, MAP_WIDTH};
use max_core::input::{Command, OrderPayload, Packet08Order};
use max_core::map::{Map, ResourceMap, SurfaceMap};
use max_core::observer::events::AiVisibleEvent;
use max_core::observer::{PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;

use max_drivers::bt::{heuristics, AiBlackboard, BtDriver};
use max_drivers::event::DriverEngine;
use max_drivers::{driver_seed, ThreatType, DRIVER_API_VERSION};

fn land_world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        Map::from_parts(
            SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
            ResourceMap::new(),
        ),
        [
            TeamKind::Computer,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_network_game(false);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::GREEN);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_rng_seed(0x5EED_0A11);

    universe
}

fn water_world() -> GameUniverse {
    let mut map = Map::from_parts(
        SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
        ResourceMap::new(),
    );

    for y in 18..=30 {
        for x in 0..MAP_WIDTH {
            map.surface.set(x, y, Surface::WATER);
        }
    }

    let mut universe = GameUniverse::with_setup(
        map,
        [
            TeamKind::Computer,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_network_game(false);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::GREEN);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_rng_seed(0x5EED_0A11);

    universe
}

fn spawn(universe: &mut GameUniverse, unit_type: UnitType, team: TeamId, cell: Point) -> UnitId {
    universe
        .spawn_unit(unit_type, team, cell, 0)
        .unwrap_or_else(|| panic!("spawn {unit_type:?} at {cell:?}"))
}

fn view_of(universe: &GameUniverse) -> PlayerView {
    PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::Full)
        .expect("dev full observation")
}

fn blackboard_of(universe: &GameUniverse) -> AiBlackboard {
    let mut blackboard = AiBlackboard::new(TeamId::RED, max_drivers::DriverRng::from_seed(7), 32);

    blackboard.observe(view_of(universe), false, 0, 1);

    blackboard
}

fn spotted(seq: u64, unit_type: UnitType, grid: Point) -> AiVisibleEvent {
    AiVisibleEvent::EnemySpotted {
        seq,
        unit: UnitId(900),
        unit_type,
        team: TeamId::GREEN,
        grid,
        hits: Some(100),
        order: None,
    }
}

fn sabotage(seq: u64) -> AiVisibleEvent {
    AiVisibleEvent::Sabotage {
        seq,
        unit: UnitId(5),
        unit_type: UnitType::Tank,
        captured: false,
        turns: 1,
    }
}

/// One decoded `08` order as the tests consume it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Decoded {
    unit: u16,
    order: Option<UnitOrder>,
    target: Point,
    build_list: Vec<UnitType>,
}

fn decode(commands: &[Command]) -> Vec<Decoded> {
    let mut decoded = Vec::new();

    for command in commands {
        let Command::Order(Packet08Order { unit, payload }) = command else {
            continue;
        };

        let mut entry = Decoded {
            unit: unit.0,
            order: None,
            target: Point::ZERO,
            build_list: Vec::new(),
        };

        match payload {
            OrderPayload::P1(p1) => entry.order = Some(p1.order),
            OrderPayload::P2(p2) => entry.order = Some(p2.p1.order),
            OrderPayload::P3(p3) => {
                entry.order = Some(p3.p2.p1.order);
                entry.target = p3.move_to;
            }
            OrderPayload::P4(p4) => {
                entry.order = Some(p4.p3.p2.p1.order);
                entry.target = p4.p3.move_to;
                entry.build_list = p4.build_list.clone();
            }
            OrderPayload::P5(p5) => {
                entry.order = Some(p5.p3.p2.p1.order);
                entry.target = p5.p3.move_to;
            }
            OrderPayload::Empty => {}
        }

        decoded.push(entry);
    }

    decoded
}

/// Drives the tree until `builder` receives a `Build` order for `unit_type`.
///
/// The driver is ticked like the harness: the builder is teleported to each `Move`
/// destination (the focused tests have no path machine) and the per-turn issued memory
/// is cleared between decisions. The event is folded on the first tick only.
fn walk_to_build(
    universe: &mut GameUniverse,
    blackboard: &mut AiBlackboard,
    driver: &mut BtDriver,
    builder: UnitId,
    unit_type: UnitType,
    event: AiVisibleEvent,
) -> Point {
    let mut grid = universe.snapshot().unit(builder).expect("builder").grid;

    for step in 0..24u64 {
        blackboard.observe(view_of(universe), false, 0, step + 1);

        if step == 0 {
            blackboard.push_event(event.clone());
        }

        let output = driver.tick(blackboard);

        for entry in decode(&output.orders) {
            if entry.unit != builder.0 {
                continue;
            }

            match entry.order {
                Some(UnitOrder::Build) => {
                    assert_eq!(
                        entry.build_list,
                        vec![unit_type],
                        "the build queue carries the countermeasure type"
                    );
                    assert!(
                        heuristics::footprint_cells(
                            entry.target,
                            heuristics::unit_footprint(unit_type)
                        )
                        .contains(&grid),
                        "the site covers the builder: site={:?} builder={grid:?}",
                        entry.target
                    );

                    return entry.target;
                }
                Some(UnitOrder::Move) => {
                    grid = entry.target;
                    universe.unit_mut(builder).expect("builder").grid = grid;
                }
                _ => {}
            }
        }

        blackboard.clear_issued();
    }

    panic!("the builder did not start {unit_type:?} within 24 decisions");
}

/// A ground threat (an enemy tank) makes the ground branch raise `GunTurret` with the
/// engineer: the countermeasure is a real `ORDER_BUILD`, not a read-only indicator.
#[test]
fn the_ground_threat_raises_a_gun_turret_with_the_engineer() {
    let mut universe = land_world();
    let engineer = spawn(
        &mut universe,
        UnitType::Engineer,
        TeamId::RED,
        Point::new(20, 20),
    );
    universe.unit_mut(engineer).expect("engineer").storage = 100;
    spawn(
        &mut universe,
        UnitType::PowerGenerator,
        TeamId::RED,
        Point::new(18, 20),
    );
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(40, 40),
    );

    let mut blackboard = blackboard_of(&universe);
    let mut driver = BtDriver::training();

    let site = walk_to_build(
        &mut universe,
        &mut blackboard,
        &mut driver,
        engineer,
        UnitType::GunTurret,
        spotted(1, UnitType::Tank, Point::new(40, 40)),
    );

    assert!(
        cheb(site, Point::new(20, 20)) <= 12,
        "the turret site stands next to the engineer: {site:?}"
    );
}

fn cheb(left: Point, right: Point) -> i16 {
    (left.x - right.x).abs().max((left.y - right.y).abs())
}

/// A naval threat raises the coastal `GunTurret` with the engineer: the Naval branch's
/// first countermeasure structure, with the sea reserve on the same roster.
#[test]
fn the_naval_threat_raises_a_gun_turret_with_the_engineer() {
    let mut universe = water_world();
    let engineer = spawn(
        &mut universe,
        UnitType::Engineer,
        TeamId::RED,
        Point::new(20, 10),
    );
    universe.unit_mut(engineer).expect("engineer").storage = 100;
    spawn(
        &mut universe,
        UnitType::PowerGenerator,
        TeamId::RED,
        Point::new(18, 10),
    );
    spawn(
        &mut universe,
        UnitType::Escort,
        TeamId::GREEN,
        Point::new(20, 24),
    );

    let mut blackboard = blackboard_of(&universe);
    let mut driver = BtDriver::training();
    let site = walk_to_build(
        &mut universe,
        &mut blackboard,
        &mut driver,
        engineer,
        UnitType::GunTurret,
        spotted(1, UnitType::Escort, Point::new(20, 24)),
    );

    assert!(
        cheb(site, Point::new(20, 10)) <= 12,
        "the coastal turret site stands next to the engineer: {site:?}"
    );
}

/// Equal Air and Ground defense weights dispatch the Air branch: the `UtilitySelector`
/// tie order is the declaration order of `ThreatType` (Air before Ground).
#[test]
fn equal_air_and_ground_weights_dispatch_the_air_countermeasure() {
    let mut universe = land_world();
    let engineer = spawn(
        &mut universe,
        UnitType::Engineer,
        TeamId::RED,
        Point::new(20, 20),
    );
    universe.unit_mut(engineer).expect("engineer").storage = 100;
    spawn(
        &mut universe,
        UnitType::PowerGenerator,
        TeamId::RED,
        Point::new(18, 20),
    );
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(40, 40),
    );
    spawn(
        &mut universe,
        UnitType::Fighter,
        TeamId::GREEN,
        Point::new(42, 40),
    );

    let mut blackboard = blackboard_of(&universe);
    let mut driver = BtDriver::training();
    // Both spotted events fold on the same tick: threat(Air) = threat(Ground) = 2,
    // suspicion(Air) = suspicion(Ground) = 1, and both countermeasure rosters are absent.
    let events = vec![
        spotted(1, UnitType::Tank, Point::new(40, 40)),
        spotted(2, UnitType::Fighter, Point::new(42, 40)),
    ];

    let mut built = None;

    for step in 0..24u64 {
        blackboard.observe(view_of(&universe), false, 0, step + 1);

        if step == 0 {
            for event in &events {
                blackboard.push_event(event.clone());
            }
        }

        let output = driver.tick(&mut blackboard);

        for entry in decode(&output.orders) {
            if entry.unit != engineer.0 {
                continue;
            }

            if entry.order == Some(UnitOrder::Build) {
                built = Some(entry.build_list.clone());
                break;
            }

            if entry.order == Some(UnitOrder::Move) {
                universe.unit_mut(engineer).expect("engineer").grid = entry.target;
            }
        }

        if built.is_some() {
            break;
        }

        blackboard.clear_issued();
    }

    assert_eq!(
        built,
        Some(vec![UnitType::AntiAir]),
        "the equal weights must resolve to the Air countermeasure in declaration order"
    );
}

/// An infiltration threat turns a TrainingHall into the infiltration countermeasure:
/// the factory queues the own `Infiltrator`/`Infantry` guard, not a radar unit.
#[test]
fn the_infiltration_threat_queues_an_infiltration_guard() {
    let mut universe = land_world();
    let hall = spawn(
        &mut universe,
        UnitType::TrainingHall,
        TeamId::RED,
        Point::new(30, 30),
    );
    let material = spawn(
        &mut universe,
        UnitType::MaterialStorage,
        TeamId::RED,
        Point::new(31, 30),
    );
    let fuel = spawn(
        &mut universe,
        UnitType::FuelStorage,
        TeamId::RED,
        Point::new(31, 31),
    );
    universe.unit_mut(material).expect("material").storage = 100;
    universe.unit_mut(fuel).expect("fuel").storage = 100;

    let complex = universe
        .snapshot()
        .unit(hall)
        .and_then(|unit| unit.complex)
        .expect("the hall joins the complex");
    universe.update_resources_total(TeamId::RED, complex);

    let mut blackboard = blackboard_of(&universe);
    let mut driver = BtDriver::training();
    blackboard.push_event(sabotage(1));

    let output = driver.tick(&mut blackboard);
    let decoded = decode(&output.orders);
    let queued = decoded
        .iter()
        .find(|entry| entry.unit == hall.0 && entry.order == Some(UnitOrder::Build));

    assert!(
        matches!(
            queued.map(|entry| entry.build_list.first().copied()),
            Some(Some(UnitType::Infiltrator)) | Some(Some(UnitType::Infantry))
        ),
        "the TrainingHall must queue the own infiltration guard: {decoded:?}"
    );
    assert!(
        blackboard.dominant_threat() == Some(ThreatType::Infiltration),
        "the sabotage raised the infiltration defense weight above every other type"
    );
}

/// The Infiltration searcher is an infantry unit on the own perimeter, never radar.
#[test]
fn the_infiltration_guard_patrols_the_own_perimeter() {
    let mut universe = land_world();
    let infantry = spawn(
        &mut universe,
        UnitType::Infantry,
        TeamId::RED,
        Point::new(20, 20),
    );

    let mut blackboard = blackboard_of(&universe);
    let mut driver = BtDriver::training();
    let output = driver.tick(&mut blackboard);
    let decoded = decode(&output.orders);
    let patrol = decoded
        .iter()
        .find(|entry| entry.unit == infantry.0 && entry.order == Some(UnitOrder::Move))
        .unwrap_or_else(|| panic!("the infantry guard must receive a perimeter Move: {decoded:?}"));
    let view = view_of(&universe);

    assert!(
        heuristics::is_land(&view, patrol.target),
        "the guard walks the land perimeter: {:?}",
        patrol.target
    );
    assert!(
        cheb(patrol.target, Point::new(20, 20)) <= 4,
        "the guard stays on the base perimeter: {:?}",
        patrol.target
    );
}

/// The Ground searcher takes its frontier `Move` into an unscouted land cell.
#[test]
fn the_ground_searcher_explores_the_land_frontier() {
    let mut universe = land_world();
    let scout = spawn(
        &mut universe,
        UnitType::Scout,
        TeamId::RED,
        Point::new(20, 20),
    );

    let mut blackboard = blackboard_of(&universe);
    let mut driver = BtDriver::training();
    let output = driver.tick(&mut blackboard);
    let decoded = decode(&output.orders);
    let probe = decoded
        .iter()
        .find(|entry| entry.unit == scout.0 && entry.order == Some(UnitOrder::Move))
        .unwrap_or_else(|| panic!("the scout must receive a frontier Move: {decoded:?}"));

    assert!(!blackboard.is_scouted(probe.target));
    assert!(heuristics::is_land(&view_of(&universe), probe.target));
}

/// The Air searcher (AWAC) sweeps the sky: any unscouted cell is a legal frontier.
#[test]
fn the_air_searcher_explores_the_sky() {
    let mut universe = land_world();
    let awac = spawn(
        &mut universe,
        UnitType::Awac,
        TeamId::RED,
        Point::new(20, 20),
    );

    let mut blackboard = blackboard_of(&universe);
    let mut driver = BtDriver::training();
    let output = driver.tick(&mut blackboard);
    let decoded = decode(&output.orders);
    let probe = decoded
        .iter()
        .find(|entry| entry.unit == awac.0 && entry.order == Some(UnitOrder::Move))
        .unwrap_or_else(|| panic!("the AWAC must receive a frontier Move: {decoded:?}"));

    assert!(!blackboard.is_scouted(probe.target));
}

/// The Naval searcher (FASTBOAT) sweeps the unscouted sea.
#[test]
fn the_naval_searcher_explores_the_sea() {
    let mut universe = water_world();
    let escort = spawn(
        &mut universe,
        UnitType::Escort,
        TeamId::RED,
        Point::new(20, 24),
    );

    let mut blackboard = blackboard_of(&universe);
    let mut driver = BtDriver::training();
    let output = driver.tick(&mut blackboard);
    let decoded = decode(&output.orders);
    let probe = decoded
        .iter()
        .find(|entry| entry.unit == escort.0 && entry.order == Some(UnitOrder::Move))
        .unwrap_or_else(|| panic!("the FASTBOAT must receive a frontier Move: {decoded:?}"));

    assert!(
        heuristics::is_water(&view_of(&universe), probe.target),
        "the sea probe target is a water cell: {:?}",
        probe.target
    );
    assert!(!blackboard.is_scouted(probe.target));
}

/// One seed, one event sequence and one view sequence produce the same commands and
/// the same conjuncture posture on two runs.
#[test]
fn the_conjuncture_defense_branch_is_deterministic_for_one_seed() {
    let first = run_seeded_defense();
    let second = run_seeded_defense();

    assert!(!first.is_empty());
    assert_eq!(
        first, second,
        "gate: the certified conjectural branch must be identical on two runs"
    );
}

/// The logged commands, defense weights and conjuncture state of the defense branch.
fn run_seeded_defense() -> Vec<String> {
    let mut universe = land_world();
    let engineer = spawn(
        &mut universe,
        UnitType::Engineer,
        TeamId::RED,
        Point::new(20, 20),
    );
    universe.unit_mut(engineer).expect("engineer").storage = 100;
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(40, 40),
    );

    let seed = driver_seed(7, "plugin.bt-tree.test", TeamId::RED, DRIVER_API_VERSION);
    let mut blackboard =
        AiBlackboard::new(TeamId::RED, max_drivers::DriverRng::from_seed(seed), 32);
    let mut driver = BtDriver::training();
    let mut log = Vec::new();

    for step in 0..3u64 {
        blackboard.observe(view_of(&universe), false, 0, step + 1);

        if step == 0 {
            blackboard.push_event(spotted(1, UnitType::Tank, Point::new(40, 40)));
        }

        let output = driver.tick(&mut blackboard);

        log.push(format!(
            "{:?}|{:?}|{:?}|{:?}",
            output.orders,
            blackboard.defense_weights(),
            blackboard.dominant_threat(),
            blackboard.threat_conjuncture()
        ));
        blackboard.clear_issued();
    }

    log
}
