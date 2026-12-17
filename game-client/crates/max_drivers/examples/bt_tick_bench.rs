//! Micro-benchmark of one `BtDriver::tick` over a populated training world.
//!
//! `playact-adoption.md` §3 phase 6 / HR-5.3: the perf measurement of the driver
//! tick, before and after the playact migration. The same example compiles against
//! the pre-migration hand-rolled engine (the `BtDriver`/`AiBlackboard` public API is
//! the same), so one harness gives comparable numbers for both engines.
//!
//! ```sh
//! cargo run --release -p max_drivers --example bt_tick_bench
//! ```
//!
//! The example builds one deterministic mid-game world (a constructor, a surveyor,
//! a light plant, a mine, storages, generators, visible resources, a dozen spare
//! tanks and eight spotted enemies), observes it with the honest `FogOfWar`
//! projection, and times
//! `BtDriver::tick` alone: the blackboard is rebuilt and observed outside the timed
//! region, so the numbers are the tree tick, not the projection clone. The
//! reference tree and the training tree of the default `CombinedArms` profile are
//! measured separately. `BT_TICK_BENCH_ITERS` overrides the sample count.

use std::hint::black_box;
use std::time::Instant;

use max_core::enums::{GameStateType, PlayMode, Surface, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::map::{
    team_visibility_bit, Map, ResourceKind, ResourceMap, ResourceMapEntry, SurfaceMap,
};
use max_core::observer::{PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;
use max_core::MAP_TILES;

use max_drivers::bt::{AiBlackboard, BtDriver, StrategyProfile};
use max_drivers::event::DriverEngine;
use max_drivers::DriverRng;

/// Reads the observed world as the reference slot (`RED`).
const SLOT: TeamId = TeamId::RED;
/// The driver seed of the benchmark (not a game seed: the tree's domain dice).
const DRIVER_SEED: u64 = 0x5EED_0A11;
/// The history window the training harness uses.
const HISTORY_WINDOW: u32 = 32;
/// Samples per driver; the first `WARMUP` ticks of each driver are not reported.
const DEFAULT_ITERS: usize = 2000;
const WARMUP: usize = 200;

/// A land world with one RED economy base, visible resources, a mid-game army and
/// spotted enemies.
fn scenario() -> GameUniverse {
    let mut map = Map::from_parts(
        SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
        ResourceMap::new(),
    );
    let both = team_visibility_bit(TeamId::RED.0) | team_visibility_bit(TeamId::GREEN.0);

    for (x, y, kind, amount) in [
        (23i16, 24i16, ResourceKind::Raw, 20u8),
        (23, 21, ResourceKind::Fuel, 20),
        (27, 24, ResourceKind::Raw, 20),
        (27, 25, ResourceKind::Raw, 20),
        (40, 40, ResourceKind::Raw, 20),
    ] {
        map.resources
            .set(x, y, ResourceMapEntry::new(amount, Some(kind), both));
    }

    let mut universe = GameUniverse::with_setup(
        map,
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_network_game(false);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::RED);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_rng_seed(0x5EED_0A11);

    let constructor = spawn(&mut universe, UnitType::Constructor, TeamId::RED, (20, 20));
    let surveyor = spawn(&mut universe, UnitType::Surveyor, TeamId::RED, (22, 20));
    let _tank = spawn(&mut universe, UnitType::Tank, TeamId::RED, (24, 20));
    let _far_tank = spawn(&mut universe, UnitType::Tank, TeamId::RED, (42, 30));
    let _scout = spawn(&mut universe, UnitType::Scout, TeamId::RED, (44, 30));
    let plant = spawn(
        &mut universe,
        UnitType::LightVehiclePlant,
        TeamId::RED,
        (18, 22),
    );
    let material = spawn(
        &mut universe,
        UnitType::MaterialStorage,
        TeamId::RED,
        (20, 22),
    );
    let mine = spawn(
        &mut universe,
        UnitType::MiningStation,
        TeamId::RED,
        (21, 22),
    );
    let fuel = spawn(&mut universe, UnitType::FuelStorage, TeamId::RED, (18, 23));

    universe.unit_mut(constructor).expect("constructor").storage = 60;
    universe.unit_mut(material).expect("material dump").storage = 100;
    universe.unit_mut(fuel).expect("fuel dump").storage = 100;

    let mut generators = Vec::new();

    for cell in [(18, 24), (19, 24)] {
        generators.push(spawn(
            &mut universe,
            UnitType::PowerGenerator,
            TeamId::RED,
            cell,
        ));
    }

    let complex = universe
        .snapshot()
        .unit(plant)
        .and_then(|unit| unit.complex)
        .expect("the plant joins the base complex");
    universe.update_resources_total(TeamId::RED, complex);

    power_on(&mut universe, plant);
    power_on(&mut universe, mine);

    for generator in generators {
        power_on(&mut universe, generator);
    }

    let _ = (surveyor, mine, fuel);

    // A mid-game army: a dozen extra tanks on a 4x3 grid away from the base.
    for index in 0..12 {
        let cell = (50 + (index % 4) * 4, 30 + (index / 4) * 4);

        spawn(&mut universe, UnitType::Tank, TeamId::RED, cell);
    }

    // Two spotted enemies in sight of the base and a six-tank strike group: the
    // engagement and the retreat branches both have work.
    let mut enemies = vec![(26, 20), (31, 23)];

    for index in 0..6 {
        enemies.push((70 + (index % 3) * 4, 30 + (index / 3) * 4));
    }

    for cell in enemies {
        let enemy = spawn(&mut universe, UnitType::Tank, TeamId::GREEN, cell);
        let unit = universe.unit_mut(enemy).expect("green tank");

        unit.visible_to_team[TeamId::RED.0 as usize] = true;
        unit.spotted_by_team[TeamId::RED.0 as usize] = true;
    }

    universe
}

/// Spawns a unit at `(x, y)` and panics with context when the cell is occupied.
fn spawn(
    universe: &mut GameUniverse,
    unit_type: UnitType,
    team: TeamId,
    cell: (i16, i16),
) -> UnitId {
    universe
        .spawn_unit(unit_type, team, Point::new(cell.0, cell.1), 0)
        .unwrap_or_else(|| panic!("spawn {unit_type:?} for {team:?} at {cell:?}"))
}

/// Puts a building in the state the order machine processes (`ORDER_POWER_ON`).
fn power_on(universe: &mut GameUniverse, id: UnitId) {
    let unit = universe.unit_mut(id).expect("building");

    unit.orders = UnitOrder::PowerOn;
    unit.state = UnitOrderState::ExecutingOrder;
}

/// A fresh blackboard over one observed view.
fn blackboard(view: &PlayerView, seq: u64) -> AiBlackboard {
    let mut blackboard = AiBlackboard::new(SLOT, DriverRng::from_seed(DRIVER_SEED), HISTORY_WINDOW);
    blackboard.observe(view.clone(), false, 0, seq);

    blackboard
}

/// The measured numbers of one driver.
struct Report {
    name: &'static str,
    min_ns: u128,
    median_ns: u128,
    mean_ns: f64,
    p95_ns: u128,
    ticks: usize,
    commands: usize,
}

impl Report {
    fn print(&self) {
        println!(
            "{}: min={} ns median={} ns mean={:.0} ns p95={} ns ticks={} commands/tick={:.2}",
            self.name,
            self.min_ns,
            self.median_ns,
            self.mean_ns,
            self.p95_ns,
            self.ticks,
            self.commands as f64 / self.ticks as f64,
        );
    }
}

/// Times `iters` ticks of `driver`, rebuilding the observation outside the timed region.
fn measure(name: &'static str, driver: &mut BtDriver, view: &PlayerView, iters: usize) -> Report {
    for index in 0..WARMUP {
        let mut board = blackboard(view, index as u64 + 1);
        let output = driver.tick(&mut board);

        black_box(&output);
    }

    let mut samples = Vec::with_capacity(iters);
    let mut commands = 0usize;

    for index in 0..iters {
        let mut board = blackboard(view, (WARMUP + index) as u64 + 1);
        let started = Instant::now();
        let output = driver.tick(&mut board);
        let elapsed = started.elapsed();

        commands += output.orders.len();
        black_box(&output);
        samples.push(elapsed.as_nanos());
    }

    samples.sort_unstable();

    let first = samples[0];
    let median = samples[samples.len() / 2];
    let p95 = samples[samples.len() * 95 / 100];
    let mean = samples.iter().sum::<u128>() as f64 / samples.len() as f64;

    Report {
        name,
        min_ns: first,
        median_ns: median,
        mean_ns: mean,
        p95_ns: p95,
        ticks: iters,
        commands,
    }
}

fn main() {
    let iters = std::env::var("BT_TICK_BENCH_ITERS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_ITERS);
    let universe = scenario();
    let view = PlayerView::observe(universe.snapshot(), SLOT, Visibility::FogOfWar)
        .expect("the RED FogOfWar projection");

    println!("bt_tick_bench: iters={iters} warmup={WARMUP} driver_seed={DRIVER_SEED:#x}");

    let mut reference = BtDriver::new();
    let report = measure("reference", &mut reference, &view, iters);

    report.print();

    let mut training = BtDriver::training_with(StrategyProfile::default());
    let report = measure("training", &mut training, &view, iters);

    report.print();
}
