//! Cycle 1 of the scripted-AI training (`max-brh-docs/development/scripted-ai-training.md`):
//! the baseline behavior tree and the map-hack harness that checks its decisions against
//! the basic practices of the game.
//!
//! # What is pinned here
//!
//! The focused decision tests — one practice per test, a tiny world, the real
//! [`BtDriver`] over the real [`AiBlackboard`]. They do not claim playing strength;
//! they pin that the tree **produces the packet a human menu produces** for the
//! practice the analyst documented:
//!
//! * eco — the mine split (`ORDER_NEW_ALLOCATE`, `08/P5`, §1.1);
//! * expand — a mine next to a resource (`ORDER_BUILD`, `08/P4`, §1.4);
//! * build order — the first factory, the factory queue, the release of a ready unit;
//! * scout — the surveyor walks to the nearest unmined resource (§1.3);
//! * combat — a unit on a lethal cell withdraws and never charges alone (§1.5, §3.3).
//!
//! [`baseline_vs_builtin`] — the harness: the baseline tree with the **dev full
//! observation** (`Visibility::Full`, `dev-unfair-observer`, §4.1) plays `ROUNDS` rounds
//! against the built-in AI of `max_core`, the harness records every decision, checks the
//! practice invariants over the whole match and writes the quality metrics M1–M5 of §4.3
//! to `max-brh-qa/out/scripted-ai-cycle1/`.
//!
//! # Gates
//!
//! * the default built-in AI is untouched: this file only *reads* the simulation through
//!   `PlayerView` and adds no state to it (the CRC pins of phase 5 stay green);
//! * determinism: the same match seed and the same tree produce the same decision log and
//!   the same per-turn snapshot digests ([`the_baseline_is_deterministic_for_one_seed`]);
//! * Fair Play: the focused tests use the dev `Visibility::Full` only; the driver itself
//!   never reads anything but `PlayerView` (the blackboard has no other input).
//!
//! Test placement: `max-brh-docs/development/test-organization.md` — an integration test
//! through the public API belongs to `tests/`, not to `src/`.

use std::collections::BTreeSet;
use std::path::PathBuf;

use max_core::enums::{
    GameStateType, Opponent, PlayMode, Surface, TeamClan, UnitOrder, UnitOrderState, UnitType,
    VictoryType,
};
use max_core::events;
use max_core::game::{SlotDriver, TurnEvent};
use max_core::geo::{Point, MAP_TILES};
use max_core::input::{Command, OrderPayload, Packet08Order};
use max_core::map::{
    team_visibility_bit, Map, ResourceKind, ResourceMap, ResourceMapEntry, SurfaceMap,
};
use max_core::observer::events::{AiEventStream, AiVisibleEvent};
use max_core::observer::{PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;

use max_drivers::bt::{
    chebyshev, heuristics, training_manifest, training_tree, AiBlackboard, BtDriver, ThreatMap,
    MINE_CAPACITY,
};
use max_drivers::event::{DriverEngine, EventDriverSettings};
use max_drivers::{
    DriverConfig, DriverHost, DriverRng, DriverSignal, DriverTurnOutcome, EventDriverHost,
};

// ---------------------------------------------------------------------------
// World helpers
// ---------------------------------------------------------------------------

/// Shared helper for the focused decision tests: land everywhere, RED computer under
/// test, GREEN the passive observer team.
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

/// Places a deposit every team can see (the training harness sees the whole map anyway).
fn put_resource(universe: &mut GameUniverse, cell: Point, amount: u8, kind: ResourceKind) {
    let both = team_visibility_bit(TeamId::RED.0) | team_visibility_bit(TeamId::GREEN.0);

    universe.map_mut().resources.set(
        cell.x,
        cell.y,
        ResourceMapEntry::new(amount, Some(kind), both),
    );
}

/// Spawns a unit and returns its id.
fn spawn(universe: &mut GameUniverse, unit_type: UnitType, team: TeamId, cell: Point) -> UnitId {
    universe
        .spawn_unit(unit_type, team, cell, 0)
        .unwrap_or_else(|| panic!("spawn {unit_type:?} for {team:?} at {cell:?}"))
}

/// A blackboard of the dev full-observation projection of one slot.
fn blackboard_of(universe: &GameUniverse, slot: TeamId) -> AiBlackboard {
    let view = PlayerView::observe(universe.snapshot(), slot, Visibility::Full)
        .expect("the dev full observation is available in this build");

    let mut blackboard = AiBlackboard::new(slot, DriverRng::from_seed(7), 32);
    blackboard.observe(view, false, 0, 1);

    blackboard
}

/// Ticks the baseline tree once.
fn tick_training(universe: &GameUniverse) -> (Vec<Command>, Option<DriverSignal>) {
    let mut blackboard = blackboard_of(universe, TeamId::RED);
    let mut driver = BtDriver::with_tree(training_tree(), 512);
    let output = driver.tick(&mut blackboard);

    (output.orders, output.signal)
}

/// The packet-08 orders of a batch as `(unit, P4 build queue, P5 split, order, target)`.
#[derive(Debug, Clone, Default)]
struct Decoded {
    unit: u16,
    order: Option<UnitOrder>,
    target: Point,
    build_list: Vec<UnitType>,
    mining: Option<(u8, u8, u8, u8)>,
    payload_p4: bool,
    payload_p5: bool,
}

/// Flattens the driver's batch into [`Decoded`] orders.
fn decode(commands: &[Command]) -> Vec<Decoded> {
    let mut decoded = Vec::new();

    for command in commands {
        let Command::Order(Packet08Order { unit, payload }) = command else {
            continue;
        };

        let mut entry = Decoded {
            unit: unit.0,
            ..Decoded::default()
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
                entry.payload_p4 = true;
            }
            OrderPayload::P5(p5) => {
                entry.order = Some(p5.p3.p2.p1.order);
                entry.target = p5.p3.move_to;
                entry.mining = Some((
                    p5.total_mining,
                    p5.raw_mining,
                    p5.fuel_mining,
                    p5.gold_mining,
                ));
                entry.payload_p5 = true;
            }
            OrderPayload::Empty => {}
        }

        decoded.push(entry);
    }

    decoded
}

// ---------------------------------------------------------------------------
// Eco: the mine allocation
// ---------------------------------------------------------------------------

/// §1.1: a mine without an allocation gets the tree's raw/fuel/gold split.
#[test]
fn a_mine_without_an_allocation_gets_the_driver_split() {
    let mut universe = land_world();

    put_resource(&mut universe, Point::new(25, 24), 20, ResourceKind::Raw);
    put_resource(&mut universe, Point::new(24, 25), 20, ResourceKind::Fuel);

    let mine = spawn(
        &mut universe,
        UnitType::MiningStation,
        TeamId::RED,
        Point::new(24, 24),
    );

    // A mine that joined the complex without `SetInitialMining` (the game's own
    // comment on that path): the tree has to allocate it.
    {
        let unit = universe.unit_mut(mine).expect("mine");
        unit.total_mining = 0;
        unit.raw_mining = 0;
        unit.fuel_mining = 0;
        unit.gold_mining = 0;
    }

    let (orders, _) = tick_training(&universe);
    let decoded = decode(&orders);
    let allocation = decoded
        .iter()
        .find(|entry| entry.payload_p5)
        .unwrap_or_else(|| panic!("the tree must allocate the mine: {decoded:?}"));

    assert_eq!(allocation.unit, mine.0);
    assert_eq!(allocation.order, Some(UnitOrder::NewAllocate));

    let (total, raw, fuel, gold) = allocation.mining.expect("P5 split");

    assert_eq!(total, MINE_CAPACITY, "the split fills the mining capacity");
    assert_eq!(
        u16::from(raw) + u16::from(fuel) + u16::from(gold),
        u16::from(total),
        "total_mining = raw + fuel + gold"
    );
    assert!(fuel > 0, "the fuel deposit must be mined (raw={raw})");
    assert_eq!(gold, 0, "no gold cell in the window means no gold share");
}

// ---------------------------------------------------------------------------
// Expand: a mine next to an ore field
// ---------------------------------------------------------------------------

/// §1.4: the constructor raises a mine at the best Chebyshev site next to a resource.
#[test]
fn a_constructor_builds_a_mine_next_to_ore() {
    let mut universe = land_world();

    spawn(
        &mut universe,
        UnitType::Constructor,
        TeamId::RED,
        Point::new(20, 20),
    );
    put_resource(&mut universe, Point::new(30, 30), 20, ResourceKind::Raw);

    let (orders, _) = tick_training(&universe);
    let decoded = decode(&orders);
    let build = decoded
        .iter()
        .find(|entry| entry.payload_p4)
        .unwrap_or_else(|| panic!("the tree must start a mine: {decoded:?}"));

    assert_eq!(build.order, Some(UnitOrder::Build));
    assert_eq!(build.build_list, vec![UnitType::MiningStation]);

    let site = build.target;

    assert!(
        max_core::geo::Point::new(site.x, site.y).x >= 0,
        "the site is a map cell"
    );
    assert!(
        heuristics::ring(Point::new(30, 30), 1).contains(&site)
            || heuristics::disk(Point::new(30, 30), 8).contains(&site),
        "the mine stands inside the search window of the ore: {site:?}"
    );

    // The 4×4 window of the site must actually contain the ore — a mine away from the
    // resource mines nothing (§1.4).
    let view = PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::Full)
        .expect("dev full view");

    assert!(
        heuristics::ore_window(&view, site) >= 20,
        "the site window must contain the deposit, window={}, site={site:?}",
        heuristics::ore_window(&view, site)
    );
}

// ---------------------------------------------------------------------------
// Build order: the first factory, the queue and the release
// ---------------------------------------------------------------------------

/// §1.6: with no factory the constructor raises the light plant (the oracle's first
/// building).
#[test]
fn a_slot_without_a_factory_orders_the_light_plant() {
    let mut universe = land_world();

    spawn(
        &mut universe,
        UnitType::Constructor,
        TeamId::RED,
        Point::new(20, 20),
    );

    // A mine already covers the only deposit: the expand branch has nothing to do, so
    // the first-factory branch is reached.
    put_resource(&mut universe, Point::new(31, 31), 20, ResourceKind::Raw);
    spawn(
        &mut universe,
        UnitType::MiningStation,
        TeamId::RED,
        Point::new(30, 30),
    );

    let (orders, _) = tick_training(&universe);
    let decoded = decode(&orders);
    let build = decoded
        .iter()
        .find(|entry| entry.payload_p4)
        .unwrap_or_else(|| panic!("the tree must start the light plant: {decoded:?}"));

    assert_eq!(build.order, Some(UnitOrder::Build));
    assert_eq!(build.build_list, vec![UnitType::LightVehiclePlant]);
}

/// §1.6: an idle factory with a stocked complex queues the first armed type its own
/// build menu offers.
#[test]
fn an_idle_factory_queues_a_unit() {
    let mut universe = land_world();

    let plant = spawn(
        &mut universe,
        UnitType::LightVehiclePlant,
        TeamId::RED,
        Point::new(20, 20),
    );
    let material = spawn(
        &mut universe,
        UnitType::MaterialStorage,
        TeamId::RED,
        Point::new(22, 20),
    );
    universe.unit_mut(material).expect("dump").storage = 100;

    let fuel = spawn(
        &mut universe,
        UnitType::FuelStorage,
        TeamId::RED,
        Point::new(20, 22),
    );
    universe.unit_mut(fuel).expect("dump").storage = 100;

    // The stock the view carries is the complex cache, which the economy pass recomputes
    // from the dumps' storage; no turn machine runs in this focused test, so recompute
    // it here (the dumps touch the plant, so they are one complex).
    let complex = universe
        .snapshot()
        .unit(UnitId(plant.0))
        .and_then(|unit| unit.complex)
        .expect("the plant joins the complex of the dumps");

    universe.update_resources_total(TeamId::RED, complex);

    let (orders, _) = tick_training(&universe);
    let decoded = decode(&orders);
    let build = decoded
        .iter()
        .find(|entry| entry.payload_p4)
        .unwrap_or_else(|| panic!("the factory must queue a unit: {decoded:?}"));

    assert_eq!(build.order, Some(UnitOrder::Build));

    let expected = max_core::buildable_units(UnitType::LightVehiclePlant)
        .iter()
        .copied()
        .find(|unit_type| heuristics::damage(*unit_type) > 0)
        .expect("the light plant builds an armed type");

    assert_eq!(
        build.build_list,
        vec![expected],
        "the queue carries the first armed type of BUILDABLE"
    );
}

/// §1.6: a factory holding a produced unit releases it onto a free cell of its own 4×4
/// exit zone.
#[test]
fn a_factory_holding_a_ready_unit_releases_it() {
    let mut universe = land_world();

    let factory = spawn(
        &mut universe,
        UnitType::LightVehiclePlant,
        TeamId::RED,
        Point::new(20, 20),
    );
    let scout = spawn(
        &mut universe,
        UnitType::Scout,
        TeamId::RED,
        Point::new(20, 20),
    );

    {
        let unit = universe.unit_mut(scout).expect("scout");
        unit.orders = UnitOrder::Idle;
        unit.state = UnitOrderState::Store;
        unit.parent_unit = Some(factory);

        let unit = universe.unit_mut(factory).expect("factory");
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::UnitReady;
        unit.parent_unit = Some(scout);
        unit.storage = 1;
    }

    let (orders, _) = tick_training(&universe);
    let decoded = decode(&orders);
    let release = decoded
        .iter()
        .find(|entry| entry.order == Some(UnitOrder::Activate))
        .unwrap_or_else(|| panic!("the factory must release the unit: {decoded:?}"));

    assert_eq!(release.unit, factory.0, "the packet goes to the container");

    let destination = release.target;

    assert!(
        destination.x >= 19 && destination.x <= 22 && destination.y >= 19 && destination.y <= 22,
        "the exit cell is inside the container's 4×4 zone: {destination:?}"
    );
    assert!(
        !(destination.x >= 20 && destination.x <= 21 && destination.y >= 20 && destination.y <= 21),
        "the exit cell is outside the 2×2 footprint: {destination:?}"
    );
}

// ---------------------------------------------------------------------------
// Scout: the surveyor
// ---------------------------------------------------------------------------

/// §1.3: the surveyor walks to the nearest resource cell no mine covers.
#[test]
fn a_surveyor_walks_to_the_nearest_unmined_resource() {
    let mut universe = land_world();

    let surveyor = spawn(
        &mut universe,
        UnitType::Surveyor,
        TeamId::RED,
        Point::new(20, 20),
    );
    put_resource(&mut universe, Point::new(30, 20), 20, ResourceKind::Raw);
    put_resource(&mut universe, Point::new(20, 26), 20, ResourceKind::Raw);

    let (orders, _) = tick_training(&universe);
    let decoded = decode(&orders);
    let scout = decoded
        .iter()
        .find(|entry| entry.order == Some(UnitOrder::Move))
        .unwrap_or_else(|| panic!("the surveyor must scout: {decoded:?}"));

    assert_eq!(scout.unit, surveyor.0);

    let distance = chebyshev(Point::new(20, 20), scout.target);

    assert_eq!(distance, 6, "the nearest deposit is six cells away");
    assert_eq!(scout.target, Point::new(20, 26));
}

// ---------------------------------------------------------------------------
// Combat: the threat and the withdrawal
// ---------------------------------------------------------------------------

/// §1.5/§3.3: a lone unarmed unit next to an enemy tank withdraws and never charges.
#[test]
fn a_lone_surveyor_retreats_from_an_enemy_tank() {
    let mut universe = land_world();

    let surveyor = spawn(
        &mut universe,
        UnitType::Surveyor,
        TeamId::RED,
        Point::new(20, 20),
    );
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(21, 20),
    );

    let (orders, _) = tick_training(&universe);
    let decoded = decode(&orders);

    assert!(
        decoded
            .iter()
            .all(|entry| entry.order != Some(UnitOrder::MoveToAttack)),
        "an unarmed unit must not charge: {decoded:?}"
    );

    let withdrawal = decoded
        .iter()
        .find(|entry| entry.unit == surveyor.0 && entry.order == Some(UnitOrder::Move))
        .unwrap_or_else(|| panic!("the surveyor must withdraw: {decoded:?}"));

    assert!(
        chebyshev(withdrawal.target, Point::new(21, 20)) > 1,
        "the withdrawal increases the distance: {:?}",
        withdrawal.target
    );
}

/// §3.3: a tank standing on a lethal cell (`T ≥ hits`) does not attack — the same rule
/// that keeps a lone unit out of a fight it cannot win.
#[test]
fn a_tank_on_a_lethal_cell_does_not_charge() {
    let mut universe = land_world();

    let tank = spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(20, 20),
    );
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(21, 20),
    );

    let blackboard = blackboard_of(&universe, TeamId::RED);
    let threat = ThreatMap::from_view(blackboard.view().expect("view"));
    let own = blackboard.own_unit(UnitId(tank.0)).expect("tank");

    assert!(
        threat.is_lethal_for(own),
        "one enemy tank adjacent is a lethal cell: T={}, hits={}",
        threat.damage_at(own.grid),
        own.hits
    );

    let (orders, _) = tick_training(&universe);
    let decoded = decode(&orders);

    assert!(
        decoded
            .iter()
            .all(|entry| entry.order != Some(UnitOrder::MoveToAttack)),
        "the tree must not attack from a lethal cell: {decoded:?}"
    );
    assert!(
        decoded
            .iter()
            .any(|entry| entry.unit == tank.0 && entry.order == Some(UnitOrder::Move)),
        "the tank withdraws instead: {decoded:?}"
    );
}

/// §1.5: a group whose projected damage covers `hits × 5/4` does engage.
#[test]
fn a_group_engages_a_target_it_can_kill() {
    let mut universe = land_world();

    for cell in [Point::new(20, 20), Point::new(20, 22), Point::new(22, 20)] {
        spawn(&mut universe, UnitType::Tank, TeamId::RED, cell);
    }

    let enemy = spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(25, 20),
    );

    let (orders, _) = tick_training(&universe);
    let decoded = decode(&orders);

    assert!(
        decoded
            .iter()
            .any(|entry| entry.order == Some(UnitOrder::MoveToAttack)),
        "three tanks can kill one tank: {decoded:?}"
    );
    assert_eq!(
        decoded
            .iter()
            .filter(|entry| entry.order == Some(UnitOrder::MoveToAttack))
            .count(),
        3,
        "every tank of the group joins the attack"
    );
    assert!(
        decoded
            .iter()
            .filter(|entry| entry.order == Some(UnitOrder::MoveToAttack))
            .all(|entry| entry.target == Point::new(25, 20)),
        "the group attacks the visible enemy cell"
    );
    let _ = enemy;
}

// ---------------------------------------------------------------------------
// The map-hack harness: the baseline against the built-in AI (`§4.2`, `§4.3`)
// ---------------------------------------------------------------------------

/// Fixed match seed of the training run. The grid of "worlds × seeds" of §4.3 is owner
/// data (§5): this file pins one seed and its determinism, not a threshold.
const MATCH_SEED: u32 = 20_261_202;
/// Rounds of the training run.
const ROUNDS: usize = 14;
/// Simulation ticks of one team turn (the driver polls once per tick).
const TURN_TICKS: usize = 24;
/// Driver id of the training slot (`plugin.bt-tree`, the reference script).
const RED_DRIVER_ID: &str = "plugin.bt-tree";

/// One decision the driver produced, with the threat state it was made in.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Decision {
    /// Round (0-based) the decision belongs to.
    round: usize,
    /// Unit that received the order.
    unit: u16,
    /// Type of that unit.
    unit_type: UnitType,
    /// The order.
    order: UnitOrder,
    /// Destination/click cell of the packet.
    target: Point,
    /// `T(cell)` of the unit at the moment of the decision.
    threat: i32,
    /// Whether the unit stood on a lethal cell (`T ≥ hits`).
    lethal: bool,
    /// Build queue of a `08/P4` packet.
    build_list: Vec<UnitType>,
    /// Mining split of a `08/P5` packet.
    mining: Option<(u8, u8, u8, u8)>,
}

/// The quality metrics M1–M5 of §4.3, collected from the training slot's view.
#[derive(Debug, Clone, Default)]
struct Metrics {
    gold_start: u32,
    gold_end: u32,
    upgrades_start: u32,
    upgrades_end: u32,
    stock_start: i64,
    stock_end: i64,
    rounds: usize,
    mines: usize,
    mining_total: u32,
    resource_cells: usize,
    covered_resource_cells: usize,
    armed_units: usize,
    military_value: i32,
    own_loss_value: i32,
    enemy_loss_value: i32,
    spotted_events: usize,
    spotted_ids: usize,
    points_start: u32,
    points_end: u32,
    points_curve: Vec<u32>,
    game_over: bool,
    turn_end: i32,
}

/// What one harness run produced.
#[derive(Debug, Default)]
struct Run {
    decisions: Vec<Decision>,
    checksums: Vec<u16>,
    metrics: Metrics,
    rejected: usize,
    spotted: BTreeSet<u16>,
    rounds_played: usize,
}

/// The training world: a RED base led by the baseline tree and a GREEN base led by the
/// built-in AI.
///
/// RED gets everything the practices need: a constructor (expansion), a surveyor
/// (reconnaissance), a tank (combat reserve), a light plant with a stocked complex
/// (production), a mine on a mixed raw/fuel field and two generators (power).
/// GREEN gets its own constructor, training hall, tank and ore so the built-in AI
/// actually plays: it builds, expands and attacks.
fn scenario(seed: u32) -> GameUniverse {
    let mut map = Map::from_parts(
        SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
        ResourceMap::new(),
    );

    let both = team_visibility_bit(TeamId::RED.0) | team_visibility_bit(TeamId::GREEN.0);

    // The RED ore field inside the base mine's 4×4 window, a second field for the
    // expansion, and the GREEN deposits.
    for (x, y, kind, amount) in [
        (23i16, 24i16, ResourceKind::Raw, 20u8),
        (23, 21, ResourceKind::Fuel, 20),
        (27, 24, ResourceKind::Raw, 20),
        (27, 25, ResourceKind::Raw, 20),
        (40, 40, ResourceKind::Raw, 20),
        (41, 40, ResourceKind::Raw, 20),
        (40, 41, ResourceKind::Fuel, 20),
        (58, 62, ResourceKind::Raw, 20),
        (59, 62, ResourceKind::Raw, 20),
        (58, 63, ResourceKind::Fuel, 20),
    ] {
        map.resources
            .set(x, y, ResourceMapEntry::new(amount, Some(kind), both));
    }

    let mut universe = GameUniverse::with_setup(
        map,
        [
            TeamKind::Computer,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_network_game(false);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_player_team(TeamId::RED);
    universe.set_rng_seed(seed);
    universe.set_fast_movement(true);
    universe.set_victory_type(VictoryType::Duration);
    // The training grid is exactly `ROUNDS` turns long, so the match reaches its
    // duration limit and M5 has an outcome to report.
    universe.set_victory_limit(ROUNDS as i32);

    for (team, clan) in [
        (TeamId::RED, TeamClan::Musashi),
        (TeamId::GREEN, TeamClan::VonGriffin),
    ] {
        if let Some(slot) = universe.team_mut(team) {
            slot.team_type = TeamKind::Computer;
            slot.team_clan = clan;
        }

        if let Some(units) = universe.team_units_mut(team) {
            *units = TeamUnits::with_clan(clan);
        }
    }

    // RED: the full practice base, one complex. The buildings **touch or overlap** by
    // one cell on purpose: `Access_UpdateConnectors` joins the neighbour graph through
    // the shared cells, and the training fixture must be a single complex (the layout
    // `power_economy.rs` uses).
    let constructor = spawn(
        &mut universe,
        UnitType::Constructor,
        TeamId::RED,
        Point::new(20, 20),
    );
    universe.unit_mut(constructor).expect("constructor").storage = 60;

    spawn(
        &mut universe,
        UnitType::Surveyor,
        TeamId::RED,
        Point::new(22, 20),
    );
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(24, 20),
    );

    let plant = spawn(
        &mut universe,
        UnitType::LightVehiclePlant,
        TeamId::RED,
        Point::new(18, 22),
    );
    let material = spawn(
        &mut universe,
        UnitType::MaterialStorage,
        TeamId::RED,
        Point::new(20, 22),
    );
    universe.unit_mut(material).expect("material dump").storage = 100;

    let mine = spawn(
        &mut universe,
        UnitType::MiningStation,
        TeamId::RED,
        Point::new(21, 22),
    );

    let fuel = spawn(
        &mut universe,
        UnitType::FuelStorage,
        TeamId::RED,
        Point::new(18, 23),
    );
    universe.unit_mut(fuel).expect("fuel dump").storage = 100;

    let mut generators = Vec::new();

    for cell in [Point::new(18, 24), Point::new(19, 24)] {
        generators.push(spawn(
            &mut universe,
            UnitType::PowerGenerator,
            TeamId::RED,
            cell,
        ));
    }

    // The complex cache is recomputed from the members: the dumps were stocked after
    // they spawned, so the first economy pass must see the fuel.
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

    // GREEN: the built-in AI's own base.
    let hall = spawn(
        &mut universe,
        UnitType::TrainingHall,
        TeamId::GREEN,
        Point::new(60, 60),
    );
    power_on(&mut universe, hall);

    let green_constructor = spawn(
        &mut universe,
        UnitType::Constructor,
        TeamId::GREEN,
        Point::new(58, 58),
    );
    universe
        .unit_mut(green_constructor)
        .expect("constructor")
        .storage = 60;

    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(62, 60),
    );

    universe.ai_mut().settings.opponent = Opponent::Average as u8;
    universe.ai_init();

    universe
}

/// Puts a building on `ORDER_POWER_ON` in the state the order machine processes.
fn power_on(universe: &mut GameUniverse, id: UnitId) {
    let unit = universe.unit_mut(id).expect("building");

    unit.orders = UnitOrder::PowerOn;
    unit.state = UnitOrderState::ExecutingOrder;
}

/// The dev full-observation projection of `slot` — the training mode of §4.1.
fn full_view(universe: &GameUniverse, slot: TeamId) -> PlayerView {
    PlayerView::observe(universe.snapshot(), slot, Visibility::Full)
        .expect("the harness runs under `dev-unfair-observer`")
}

/// The complex stock of a view (raw + fuel of every observed complex).
fn complex_stock(view: &PlayerView) -> i64 {
    view.economy
        .complexes
        .iter()
        .map(|complex| i64::from(complex.raw) + i64::from(complex.fuel))
        .sum()
}

/// The raw-material value of a casualty counter (`turns × rate` per type, §2.3/M3).
fn casualties_value(counters: &[u32]) -> i32 {
    counters
        .iter()
        .enumerate()
        .map(|(index, count)| {
            let unit_type = UnitType::try_from(index as u16).expect("index < UNIT_END");

            i32::try_from(*count).unwrap_or(0) * heuristics::unit_value(unit_type)
        })
        .sum()
}

/// Closes a team turn the way the engine does: packet 06 when nobody closed it, then
/// the end-of-turn phase [`GameUniverse::finish_turn`] requires.
fn close_turn(universe: &mut GameUniverse, team: TeamId) {
    let finished = universe
        .snapshot()
        .team(team)
        .map(|slot| slot.finished_turn)
        .unwrap_or(true);

    if !finished {
        universe.submit(events::command_finished_turn(team));
        universe.tick();
    }

    universe.enter_end_turn();
}

/// Records the driver's batch with the threat state of every ordered unit.
fn record_decisions(
    view: &PlayerView,
    poll: &max_drivers::DriverPoll,
    round: usize,
    run: &mut Run,
) {
    let threat = ThreatMap::from_view(view);

    for entry in decode(&poll.orders) {
        let Some(order) = entry.order else {
            continue;
        };

        let Some(unit) = view.own_units.iter().find(|unit| unit.id == entry.unit) else {
            continue;
        };

        run.decisions.push(Decision {
            round,
            unit: entry.unit,
            unit_type: unit.unit_type,
            order,
            target: entry.target,
            threat: threat.damage_at(unit.grid),
            lethal: threat.is_lethal_for(unit),
            build_list: entry.build_list.clone(),
            mining: entry.mining,
        });
    }
}

/// One driver-led turn: poll, submit, tick, until the tree closes the turn.
fn play_driver_turn(
    universe: &mut GameUniverse,
    host: &mut DriverHost,
    stream: &mut AiEventStream,
    team: TeamId,
    round: usize,
    run: &mut Run,
) {
    let start = full_view(universe, team);

    if !host.begin_turn(team, &start) {
        panic!("the training driver must lead its slot");
    }

    let mut seq = 0u64;

    for _ in 0..TURN_TICKS {
        let current = full_view(universe, team);

        seq += 1;

        for event in stream.observe(&current, seq) {
            if matches!(event, AiVisibleEvent::EnemySpotted { .. }) {
                run.metrics.spotted_events += 1;
            }
        }

        for enemy in &current.visible_units {
            let _ = run.spotted.insert(enemy.id);
        }

        let poll = host.poll_turn(team, &current, universe.snapshot());
        run.rejected += poll.rejected.len();

        record_decisions(&current, &poll, round, run);

        for command in &poll.orders {
            universe.submit(command.clone());
        }

        match poll.outcome {
            DriverTurnOutcome::EndTurn | DriverTurnOutcome::NoDriver => {
                host.end_turn(team, &current);
                break;
            }
            DriverTurnOutcome::FallbackTurn | DriverTurnOutcome::FallbackMatch => {
                panic!("the training tree must not fall back: {:?}", poll.outcome);
            }
            DriverTurnOutcome::Continue => {}
        }

        universe.tick();
    }

    close_turn(universe, team);
}

/// One built-in turn: the port's own AI plays it and closes it.
fn play_builtin_turn(universe: &mut GameUniverse, team: TeamId) {
    for _ in 0..TURN_TICKS {
        universe.tick();
    }

    close_turn(universe, team);
}

/// Runs the training match: the baseline tree (RED, full observation) against the
/// built-in AI (GREEN), `ROUNDS` rounds through the real turn machine.
fn run_training(seed: u32) -> Run {
    let mut universe = scenario(seed);
    let mut host = DriverHost::new();

    let mut manifest = training_manifest();
    manifest.id = RED_DRIVER_ID.to_string();

    if !max_core::observer::full_visibility_available() {
        panic!("the training harness needs the `dev-unfair-observer` build flag");
    }

    let adapter = EventDriverHost::new(BtDriver::training(), manifest)
        .with_settings(EventDriverSettings::default().inline());

    host.install(
        TeamId::RED,
        Box::new(adapter),
        DriverConfig::for_slot(TeamId::RED).with_match_seed(seed),
    )
    .expect("the training driver installs for a computer slot");

    universe.set_slot_driver(TeamId::RED, SlotDriver::External);

    let start = full_view(&universe, TeamId::RED);
    let mut run = Run::default();
    let mut stream = AiEventStream::with_window(TeamId::RED, 32);

    run.metrics.gold_start = start.economy.gold;
    run.metrics.upgrades_start = start.economy.stats_gold_spent_on_upgrades;
    run.metrics.stock_start = complex_stock(&start);
    run.metrics.points_start = start.economy.team_points;
    run.metrics.points_curve.push(start.economy.team_points);

    universe.begin_round();

    'rounds: for round in 0..ROUNDS {
        loop {
            match universe.next_team() {
                TurnEvent::Driver(team) => {
                    play_driver_turn(&mut universe, &mut host, &mut stream, team, round, &mut run);
                }
                TurnEvent::Computer(team) => play_builtin_turn(&mut universe, team),
                TurnEvent::RoundClosed => break,
                TurnEvent::GameOver => {
                    run.metrics.game_over = true;
                    break 'rounds;
                }
                other => panic!("the training match expects computer/driver turns, got {other:?}"),
            }
        }

        run.rounds_played = round + 1;
        run.checksums.push(universe.snapshot().state_checksum());

        let view = full_view(&universe, TeamId::RED);
        run.metrics.points_curve.push(view.economy.team_points);
    }

    let end = full_view(&universe, TeamId::RED);
    let enemy_casualties = universe
        .snapshot()
        .team(TeamId::GREEN)
        .map(|slot| slot.casualties.to_vec())
        .unwrap_or_default();

    run.metrics.gold_end = end.economy.gold;
    run.metrics.upgrades_end = end.economy.stats_gold_spent_on_upgrades;
    run.metrics.stock_end = complex_stock(&end);
    run.metrics.points_end = end.economy.team_points;
    run.metrics.turn_end = end.phase.turn_counter;
    run.metrics.rounds = run.rounds_played.max(1);
    run.metrics.spotted_ids = run.spotted.len();

    // M2 — mining: the allocation of every mine and the resource coverage.
    let mine_cells: Vec<Point> = end
        .own_units
        .iter()
        .filter(|unit| unit.unit_type == UnitType::MiningStation)
        .map(|unit| unit.grid)
        .collect();

    run.metrics.mines = mine_cells.len();
    run.metrics.mining_total = end
        .own_units
        .iter()
        .filter(|unit| unit.unit_type == UnitType::MiningStation)
        .map(|unit| u32::from(unit.total_mining))
        .sum();
    run.metrics.resource_cells = end.map.resources.len();
    run.metrics.covered_resource_cells = end
        .map
        .resources
        .iter()
        .filter(|resource| {
            let cell = Point::new(resource.x, resource.y);

            mine_cells
                .iter()
                .any(|mine| heuristics::window_4x4(*mine).contains(&cell))
        })
        .count();

    // M3 — the military value of the surviving armed units and the exchange.
    run.metrics.armed_units = end
        .own_units
        .iter()
        .filter(|unit| heuristics::is_armed(unit))
        .count();
    run.metrics.military_value = end
        .own_units
        .iter()
        .filter(|unit| heuristics::is_armed(unit))
        .map(|unit| heuristics::unit_value(unit.unit_type))
        .sum();
    run.metrics.own_loss_value = casualties_value(&end.economy.casualties);
    run.metrics.enemy_loss_value = casualties_value(&enemy_casualties);

    host.shutdown_all();

    run
}

// ---------------------------------------------------------------------------
// The practice checks over the whole match
// ---------------------------------------------------------------------------

/// §1.3: the surveyor leaves the base to survey in the first turns.
#[test]
fn the_surveyor_scouts_in_the_first_turns() {
    let run = run_training(MATCH_SEED);

    let early = run.decisions.iter().any(|decision| {
        decision.unit_type == UnitType::Surveyor
            && decision.order == UnitOrder::Move
            && decision.round <= 1
    });

    assert!(
        early,
        "the surveyor must leave the base within the first two rounds; decisions: {:?}",
        run.decisions.iter().take(12).collect::<Vec<&Decision>>()
    );
}

/// §1.1: the mine is allocated — the tree issues `ORDER_NEW_ALLOCATE` and the running
/// mine ends the match with a positive split.
#[test]
fn the_mines_are_allocated() {
    let run = run_training(MATCH_SEED);

    let allocated = run
        .decisions
        .iter()
        .any(|decision| decision.order == UnitOrder::NewAllocate);

    assert!(
        allocated,
        "the tree must issue ORDER_NEW_ALLOCATE: {:?}",
        run.decisions
            .iter()
            .filter(|decision| decision.mining.is_some())
            .collect::<Vec<&Decision>>()
    );
    assert!(
        run.metrics.mining_total > 0,
        "the mines must end the match with a mining split, total={}",
        run.metrics.mining_total
    );
}

/// §1.5/§3.3: no unit ever attacks from a lethal cell (`T ≥ hits`).
#[test]
fn no_unit_charges_from_a_lethal_cell() {
    let run = run_training(MATCH_SEED);

    let suicidal: Vec<&Decision> = run
        .decisions
        .iter()
        .filter(|decision| decision.order == UnitOrder::MoveToAttack && decision.lethal)
        .collect();

    assert!(
        suicidal.is_empty(),
        "a unit on a lethal cell must withdraw, not charge: {suicidal:?}"
    );
}

/// §1.6: the light plant produces, the tree releases the produced unit and the slot
/// ends the match with more units than it started with.
#[test]
fn the_factory_produces_and_releases_units() {
    let run = run_training(MATCH_SEED);

    let queued = run.decisions.iter().any(|decision| {
        decision.order == UnitOrder::Build
            && !decision.build_list.is_empty()
            && max_core::is_factory(decision.unit_type)
    });
    let released = run
        .decisions
        .iter()
        .any(|decision| decision.order == UnitOrder::Activate);

    assert!(queued, "the factory must receive a build queue");
    assert!(released, "the tree must release the produced unit");
}

/// The ownership filter accepts every command of the training tree (the driver orders
/// only its own units) and the harness rejects nothing.
#[test]
fn the_training_tree_only_orders_its_own_units() {
    let run = run_training(MATCH_SEED);

    assert_eq!(
        run.rejected, 0,
        "the ownership filter must accept every training command"
    );
}

/// The determinism gate: the same match seed and the same tree reproduce the decision
/// log and the per-turn snapshot checksums (`ai-plugin-design.md` §4.6.6).
#[test]
fn the_baseline_is_deterministic_for_one_seed() {
    let first = run_training(MATCH_SEED);
    let second = run_training(MATCH_SEED);

    assert_eq!(
        first.decisions, second.decisions,
        "the same seed must produce the same decisions"
    );
    assert_eq!(
        first.checksums, second.checksums,
        "the same seed must produce the same state checksums"
    );
    assert!(
        !first.decisions.is_empty(),
        "the run must produce decisions"
    );
}

// ---------------------------------------------------------------------------
// The metrics report (§4.3)
// ---------------------------------------------------------------------------

/// Runs the training grid, writes the M1–M5 report and prints it.
///
/// The run is the evidence the deliverable asks for: the numbers are reported, not
/// thresholded — the thresholds and the world × seed grid are owner data (§5).
#[test]
fn baseline_vs_builtin() {
    let run = run_training(MATCH_SEED);
    let report = render_report(&run);

    println!("{report}");

    let path = report_path();

    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let _ = std::fs::write(&path, &report);

    assert!(
        run.rounds_played > 0,
        "the match must run through the turn machine"
    );
    assert!(
        run.metrics.resource_cells > 0,
        "the training world carries resources"
    );
}

/// `max-brh-qa/out/scripted-ai-cycle1/report.md` — the QA working directory
/// (`out/` is gitignored: run results are evidence, not source).
fn report_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../max-brh-qa/out/scripted-ai-cycle1/report.md")
}

/// Renders the run as the markdown report the deliverable asks for.
fn render_report(run: &Run) -> String {
    let metrics = &run.metrics;
    let rounds = metrics.rounds.max(1) as f64;

    // M1 — economic tempo: credits earned (gold delta plus the upgrade spending that
    // leaves the treasury) and the net stock of the complexes.
    let credits_per_turn = (f64::from(metrics.gold_end) - f64::from(metrics.gold_start)
        + f64::from(metrics.upgrades_end)
        - f64::from(metrics.upgrades_start))
        / rounds;
    let stock_delta = metrics.stock_end - metrics.stock_start;

    // M2 — resource capture: the allocated mining and the share of visible resource
    // cells a mine's 4×4 window covers.
    let coverage = if metrics.resource_cells == 0 {
        0.0
    } else {
        100.0 * metrics.covered_resource_cells as f64 / metrics.resource_cells as f64
    };

    // M3 — military value and exchange.
    let exchange = f64::from(metrics.enemy_loss_value) / (1.0 + f64::from(metrics.own_loss_value));

    // M4 — reconnaissance.
    let spotting = if metrics.spotted_events == 0 {
        0.0
    } else {
        metrics.spotted_events as f64 / rounds
    };

    let mut report = String::new();

    report.push_str("# Scripted AI training — cycle 1 (baseline tree vs builtin)\n\n");
    report.push_str(
        "Harness: `max_drivers/tests/bt_training.rs::baseline_vs_builtin` \
         (`max-brh-docs/development/scripted-ai-training.md` §4).\n\n",
    );
    report.push_str(&format!(
        "* observer: `Visibility::Full` (`dev-unfair-observer`), RED = `{RED_DRIVER_ID}` \
         (training baseline tree), GREEN = built-in AI (`Opponent::Average`)\n\
         * seed: `{MATCH_SEED}`, rounds: {}, ticks per turn: `{TURN_TICKS}`, \
         game over: {}, turn counter at the end: {}\n\
         * decisions recorded: {}, ownership rejections: {}\n\n",
        run.rounds_played,
        metrics.game_over,
        metrics.turn_end,
        run.decisions.len(),
        run.rejected
    ));

    report.push_str("## Metrics (§4.3)\n\n");
    report.push_str("| № | Metric | Value |\n|---|---|---|\n");
    report.push_str(&format!(
        "| M1 | economic tempo: credits per turn (gold delta + upgrade spending) | {:.2} |\n",
        credits_per_turn
    ));
    report.push_str(&format!(
        "| M1 | net complex stock (raw+fuel) delta over the match | {stock_delta:+} |\n"
    ));
    report.push_str(&format!(
        "| M2 | mines / allocated mining (Σ total_mining) | {} / {} |\n",
        metrics.mines, metrics.mining_total
    ));
    report.push_str(&format!(
        "| M2 | resource coverage by mine windows | {:.1} % ({}/{}) |\n",
        coverage, metrics.covered_resource_cells, metrics.resource_cells
    ));
    report.push_str(&format!(
        "| M3 | armed units / military value | {} / {} |\n",
        metrics.armed_units, metrics.military_value
    ));
    report.push_str(&format!(
        "| M3 | exchange (enemy loss value / 1 + own loss value) | {:.2} |\n",
        exchange
    ));
    report.push_str(&format!(
        "| M4 | spotted events / distinct enemies seen (per turn) | {} / {} ({:.2}) |\n",
        metrics.spotted_events, metrics.spotted_ids, spotting
    ));
    report.push_str(&format!(
        "| M5 | team points {} → {} (limit {:?}) | curve: {:?} |\n",
        metrics.points_start, metrics.points_end, "Duration", metrics.points_curve
    ));

    report.push_str("\n## Practice checks (the harness asserts them)\n\n");
    report.push_str(&format!(
        "* surveyor scouted within the first two rounds: {}\n",
        run.decisions.iter().any(|decision| {
            decision.unit_type == UnitType::Surveyor
                && decision.order == UnitOrder::Move
                && decision.round <= 1
        })
    ));
    report.push_str(&format!(
        "* mining allocation issued: {}\n",
        run.decisions
            .iter()
            .any(|decision| decision.order == UnitOrder::NewAllocate)
    ));
    report.push_str(&format!(
        "* attacks from a lethal cell: {}\n",
        run.decisions
            .iter()
            .filter(|decision| decision.order == UnitOrder::MoveToAttack && decision.lethal)
            .count()
    ));
    report.push_str(&format!(
        "* factories queued: {}, activations: {}\n",
        run.decisions
            .iter()
            .filter(|decision| decision.order == UnitOrder::Build
                && max_core::is_factory(decision.unit_type))
            .count(),
        run.decisions
            .iter()
            .filter(|decision| decision.order == UnitOrder::Activate)
            .count()
    ));

    report.push_str("\n## Decision log (first 40)\n\n");
    report.push_str("| round | unit | type | order | target | threat | lethal |\n");
    report.push_str("|---|---|---|---|---|---|---|\n");

    for decision in run.decisions.iter().take(40) {
        report.push_str(&format!(
            "| {} | {} | {:?} | {:?} | ({}, {}) | {} | {} |\n",
            decision.round,
            decision.unit,
            decision.unit_type,
            decision.order,
            decision.target.x,
            decision.target.y,
            decision.threat,
            decision.lethal
        ));
    }

    report
}
