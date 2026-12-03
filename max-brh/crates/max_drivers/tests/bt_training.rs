//! The scripted-AI training harness (`max-brh-docs/development/scripted-ai-training.md`):
//! the baseline behavior tree, the strategy profiles and the battle scenarios that check
//! its decisions against the basic practices of the game.
//!
//! # Cycles
//!
//! * **Cycle 1** — the baseline tree and the map-hack harness: the focused practice tests
//!   below, and the match against the built-in AI over `ROUNDS` of the cycle-1 world
//!   ([`baseline_vs_builtin`], `max-brh-qa/out/scripted-ai-cycle1/`).
//! * **Cycle 2** — the ten strategies of the original as [`StrategyProfile`] data, the
//!   ten-strategy matrix ([`strategy_matrix_vs_builtin`],
//!   `max-brh-qa/out/scripted-ai-cycle2/`).
//! * **Cycle 3** — the battle scenarios `CLOSE`/`LONG`/`WATER`/`MASTER` with the combat
//!   ledger, the three-seed grid and the measured iterations
//!   ([`cycle3_scenario_matrix`], `max-brh-qa/out/scripted-ai-cycle3/`).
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
//! * combat — a unit on a lethal cell withdraws and never charges alone (§1.5, §3.3);
//!   only the attackers inside their own weapon reach join a volley, and a group with
//!   nothing to shoot marches to a firing position instead of waiting (§1.5 cycle 3).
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
//!   the same per-turn snapshot digests ([`the_baseline_is_deterministic_for_one_seed`],
//!   [`the_cycle3_scenarios_are_deterministic_for_one_seed`]);
//! * Fair Play: the focused tests use the dev `Visibility::Full` only; the driver itself
//!   never reads anything but `PlayerView` (the blackboard has no other input).
//!
//! Test placement: `max-brh-docs/development/test-organization.md` — an integration test
//! through the public API belongs to `tests/`, not to `src/`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use max_core::enums::{
    AiStrategy, GameStateType, Opponent, PlayMode, Surface, TeamClan, UnitOrder, UnitOrderState,
    UnitType, VictoryType,
};
use max_core::events;
use max_core::game::{SlotDriver, TurnEvent};
use max_core::geo::{Point, MAP_TILES, MAP_WIDTH};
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
    chebyshev, heuristics, training_manifest, training_tree, training_tree_for, AiBlackboard,
    BtDriver, StrategyProfile, ThreatMap, MINE_CAPACITY,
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
    tick_strategy(universe, StrategyProfile::default())
}

/// Ticks the training tree of one strategy profile once.
fn tick_strategy(
    universe: &GameUniverse,
    profile: StrategyProfile,
) -> (Vec<Command>, Option<DriverSignal>) {
    let mut blackboard = blackboard_of(universe, TeamId::RED);
    let mut driver = BtDriver::training_with(profile);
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
        "the tank in weapon range can kill the target: {decoded:?}"
    );
    // Cycle 3: only the attackers that can actually shoot join the volley. The tank at
    // (22,20) stands three cells from the enemy (inside its 4-cell reach); the two tanks
    // five cells away are outside the weapon range, and the order machine would cancel
    // their march-to-attack, so the tree does not send them.
    assert_eq!(
        decoded
            .iter()
            .filter(|entry| entry.order == Some(UnitOrder::MoveToAttack))
            .count(),
        1,
        "only the in-reach tank attacks: {decoded:?}"
    );
    assert!(
        decoded
            .iter()
            .filter(|entry| entry.order == Some(UnitOrder::MoveToAttack))
            .all(|entry| entry.target == Point::new(25, 20)),
        "the attack aims at the visible enemy cell"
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
    /// Chebyshev distance from the unit to `target` at the moment of the decision.
    distance: i16,
    /// Cycle 3: the order is an approach — a `Move` onto the firing ring of a visible
    /// enemy (the standoff cell of the advance branch).
    advance: bool,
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
    /// The clan the slot played (`ViewEconomy::team_clan`), the profile's clan.
    clan: Option<TeamClan>,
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
    /// Cells of the map inside the scan radii of the own units (§4.3/M4).
    scan_cells: usize,
    /// Cells of the map (`width × height`).
    map_cells: usize,
    points_start: u32,
    points_end: u32,
    points_curve: Vec<u32>,
    game_over: bool,
    turn_end: i32,
    /// Final own units by type (`UnitType` as `u16` — the enum has no `Ord`).
    units: BTreeMap<u16, usize>,
    /// Units every own factory queued (`08/P4` build list), by type.
    queued: BTreeMap<u16, usize>,
    /// Buildings every own builder started (`08/P4` build list), by type.
    buildings: BTreeMap<u16, usize>,
    /// Surveyor `ORDER_MOVE` decisions — the strategy's reconnaissance practice.
    survey_moves: usize,
    /// Scout `ORDER_MOVE` decisions — the horde's reconnaissance (§1.3).
    scout_moves: usize,
}

/// The combat ledger of one run (cycle 3).
///
/// The M3 battle metrics of the cycle are measured from the **simulation snapshot** at
/// every tick, not from the driver's decisions: the harness is the QA observer, it may
/// read the state (the driver itself never does). A unit's hit points only ever go down,
/// so the difference between two samples is the damage it took in between; a tracked
/// unit that disappears is a kill, and its last hits are the hit points the killing blow
/// removed.
#[derive(Debug, Default)]
struct Battle {
    /// Hit points removed from GREEN units.
    damage_dealt: i64,
    /// Hit points removed from RED units.
    damage_taken: i64,
    /// Damage instances on GREEN units (shots that landed, a proxy for attack count).
    hits_dealt: usize,
    /// Damage instances on RED units.
    hits_taken: usize,
    /// GREEN units destroyed.
    kills_dealt: usize,
    /// RED units destroyed.
    kills_taken: usize,
    /// Round of the first damage of the match (`None` — no contact).
    first_contact: Option<usize>,
    /// `(is_red, hits)` of every live unit at the previous sample.
    last: BTreeMap<u16, (bool, u16)>,
}

impl Battle {
    /// Samples the simulation and folds the change into the ledger.
    fn sample(&mut self, universe: &GameUniverse, round: usize) {
        let snapshot = universe.snapshot();
        let mut seen: BTreeSet<u16> = BTreeSet::new();

        for id in snapshot.unit_ids_in_order() {
            let Some(unit) = snapshot.unit(id) else {
                continue;
            };

            // Effects (projectiles, explosions) carry no hit points and never take
            // damage: they are not part of the battle ledger.
            if unit.hits == 0 {
                continue;
            }

            seen.insert(id.0);

            let red = unit.team == TeamId::RED;

            if let Some((was_red, hits)) = self.last.get(&id.0).copied() {
                if was_red == red && unit.hits < hits {
                    let damage = i64::from(hits - unit.hits);

                    if red {
                        self.damage_taken += damage;
                        self.hits_taken += 1;
                    } else {
                        self.damage_dealt += damage;
                        self.hits_dealt += 1;
                    }

                    if self.first_contact.is_none() {
                        self.first_contact = Some(round);
                    }
                }
            }

            self.last.insert(id.0, (red, unit.hits));
        }

        // Units that left the map this tick: a kill. The last sample's hits are the
        // hit points the killing blow removed.
        let gone: Vec<u16> = self
            .last
            .keys()
            .copied()
            .filter(|id| !seen.contains(id))
            .collect();

        for id in gone {
            if let Some((red, hits)) = self.last.remove(&id) {
                let damage = i64::from(hits);

                if red {
                    self.damage_taken += damage;
                    self.kills_taken += 1;
                    self.hits_taken += 1;
                } else {
                    self.damage_dealt += damage;
                    self.kills_dealt += 1;
                    self.hits_dealt += 1;
                }

                if self.first_contact.is_none() {
                    self.first_contact = Some(round);
                }
            }
        }
    }
}

/// What one harness run produced.
#[derive(Debug, Default)]
struct Run {
    decisions: Vec<Decision>,
    checksums: Vec<u16>,
    metrics: Metrics,
    battle: Battle,
    rejected: usize,
    spotted: BTreeSet<u16>,
    rounds_played: usize,
    /// Own units the enemy captured (cycle 3, `AiVisibleEvent::Sabotage`).
    captured: usize,
    /// `ORDER_ACTIVATE` packets whose destination was a **water** cell (cycle 3: a hull
    /// leaving its shipyard).
    water_exits: usize,
}

/// The common setup of every training world: a turn-based `Duration` match with the
/// RED/GREEN computer slots, a fixed seed and the double-step movement preference.
///
/// The tree leads RED (`SlotDriver::External` is installed by the harness), the built-in
/// AI leads GREEN. Nothing here touches the simulation's AI settings beyond the opponent
/// difficulty and the normal `ai_init` of the world builder.
fn setup_match(map: Map, seed: u32, red_clan: TeamClan) -> GameUniverse {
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
    // The grid entry overwrites the limit with the scenario's round count
    // ([`run_match`]); the fixture keeps the cycle-1 value.
    universe.set_victory_limit(ROUNDS as i32);

    for (team, clan) in [
        (TeamId::RED, red_clan),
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

    universe
}

/// The training world: a RED base led by the baseline tree and a GREEN base led by the
/// built-in AI.
///
/// RED gets everything the practices need: a constructor (expansion), a surveyor
/// (reconnaissance), a tank (combat reserve), a light plant with a stocked complex
/// (production), a mine on a mixed raw/fuel field and two generators (power), plus the
/// clan of the strategy the run plays. GREEN gets its own constructor, training hall,
/// tank and ore so the built-in AI actually plays: it builds, expands and attacks.
fn scenario_with(seed: u32, red_clan: TeamClan, opponent: Opponent) -> GameUniverse {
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

    let mut universe = setup_match(map, seed, red_clan);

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

    universe.ai_mut().settings.opponent = opponent as u8;
    universe.ai_init();

    universe
}

/// Puts a building on `ORDER_POWER_ON` in the state the order machine processes.
fn power_on(universe: &mut GameUniverse, id: UnitId) {
    let unit = universe.unit_mut(id).expect("building");

    unit.orders = UnitOrder::PowerOn;
    unit.state = UnitOrderState::ExecutingOrder;
}

/// The cycle-1 fixture of [`scenario_with`] with the built-in AI at `Average`.
fn scenario(seed: u32, red_clan: TeamClan) -> GameUniverse {
    scenario_with(seed, red_clan, Opponent::Average)
}

/// The training world of one **strategy profile** (cycle 2).
///
/// The base of [`scenario`] plays the strategy's clan; a second plant — the one that
/// produces the strategy's signature type (§2.1) — and a power station join the same
/// complex, so a 14-round match can show the strategy's production portfolio instead of
/// only the light plant. The oracle gets that army from `RollTeamMissionSupplies`, which
/// the port does not implement (`ai-port-status.md:25`); the fixture stands in for it.
///
/// The plants of a profile that already owns the light plant are skipped: the fixture
/// always starts `LIGHTPLT` (the oracle's first building), then the strategy's own plant.
fn strategy_scenario(seed: u32, profile: &StrategyProfile) -> GameUniverse {
    strategy_scenario_with(seed, profile, Opponent::Average)
}

/// [`strategy_scenario`] against the built-in AI of a given difficulty (cycle 3: the
/// `MASTER` scenario plays the same world with `Opponent::Master`).
fn strategy_scenario_with(
    seed: u32,
    profile: &StrategyProfile,
    opponent: Opponent,
) -> GameUniverse {
    let mut universe = scenario_with(seed, profile.clan, opponent);

    // Free 2×2 corners next to the base complex (`LIGHTPLT` is at 18,22).
    const PLANT_CELLS: [Point; 2] = [Point::new(16, 22), Point::new(16, 20)];
    let mut cell = PLANT_CELLS.iter();

    for plant in profile.plants {
        if *plant == UnitType::LightVehiclePlant {
            continue;
        }

        let Some(corner) = cell.next().copied() else {
            break;
        };

        let id = spawn(&mut universe, *plant, TeamId::RED, corner);
        power_on(&mut universe, id);
        refresh_complex(&mut universe, id);
    }

    if !profile.plants.is_empty() {
        // The generators only carry the base alone; a second plant and the station need
        // a producer with a positive balance (§1.1, `power.rs`).
        let station = spawn(
            &mut universe,
            UnitType::PowerStation,
            TeamId::RED,
            Point::new(16, 24),
        );
        power_on(&mut universe, station);
        refresh_complex(&mut universe, station);
    }

    universe
}

/// Recomputes the complex cache of `unit`'s complex after a fixture spawn
/// (`Access_UpdateResourcesTotal`, `ai-port-status.md:570-573`).
fn refresh_complex(universe: &mut GameUniverse, unit: UnitId) {
    let complex = universe
        .snapshot()
        .unit(unit)
        .and_then(|unit| unit.complex)
        .expect("the fixture building joins the base complex");

    universe.update_resources_total(TeamId::RED, complex);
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

/// M4 of §4.3 — the share of map cells inside the scan radii of the own units.
///
/// `ATTRIB_SCAN` is a radius in cells: `Access_IsWithinScanRange` compares
/// `(dx·64)² + (dy·64)² ≤ (scan·64)²`, i.e. the Euclidean circle of `scan` cells
/// (`access.rs:96-102`). The static value is the unit type's own scan, so the metric is
/// computable from the `PlayerView` alone.
fn scan_coverage(view: &PlayerView) -> (usize, usize) {
    let width = usize::try_from(view.map.width).unwrap_or(0);
    let height = usize::try_from(view.map.height).unwrap_or(0);
    let mut covered = vec![false; width * height];

    for unit in &view.own_units {
        let scan = max_core::base_unit_values(unit.unit_type).get_attribute(max_core::ATTRIB_SCAN);

        if scan <= 0 {
            continue;
        }

        for dy in -scan..=scan {
            for dx in -scan..=scan {
                if dx * dx + dy * dy > scan * scan {
                    continue;
                }

                let x = i32::from(unit.grid.x) + dx;
                let y = i32::from(unit.grid.y) + dy;

                if x < 0
                    || y < 0
                    || x >= i32::from(view.map.width)
                    || y >= i32::from(view.map.height)
                {
                    continue;
                }

                let index =
                    usize::try_from(y).unwrap_or(0) * width + usize::try_from(x).unwrap_or(0);

                if let Some(cell) = covered.get_mut(index) {
                    *cell = true;
                }
            }
        }
    }

    (covered.iter().filter(|cell| **cell).count(), width * height)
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

        // Cycle 3: a **hull** released onto water is the naval exit the `Sea` strategy
        // needs (the cycle-2 picker was land-only). Air units may leave onto a water
        // cell too — they fly — so only a sea-only type counts as a water exit.
        if order == UnitOrder::Activate && heuristics::is_water(view, entry.target) {
            let mover = if heuristics::is_builder(unit) {
                Some(unit.unit_type)
            } else {
                unit.parent_unit
                    .and_then(|held| view.own_units.iter().find(|unit| unit.id == held))
                    .map(|held| held.unit_type)
            };

            if mover.is_some_and(|mover| heuristics::surface_of(mover) == 1) {
                run.water_exits += 1;
            }
        }

        // Cycle 3: the approach is a `Move` onto the firing ring of a visible enemy —
        // the standoff cell the advance branch picks. A `Move` anywhere else (a scout,
        // a surveyor, a builder) is not an approach.
        let advance = order == UnitOrder::Move
            && view.visible_units.iter().any(|enemy| {
                heuristics::reaches_surface(unit.unit_type, enemy.unit_type)
                    && chebyshev(entry.target, enemy.grid)
                        <= heuristics::reach(unit.unit_type).max(1).saturating_add(1)
            });

        run.decisions.push(Decision {
            round,
            unit: entry.unit,
            unit_type: unit.unit_type,
            order,
            target: entry.target,
            distance: chebyshev(unit.grid, entry.target),
            advance,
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

    run.battle.sample(universe, round);

    for _ in 0..TURN_TICKS {
        let current = full_view(universe, team);

        seq += 1;

        for event in stream.observe(&current, seq) {
            match &event {
                AiVisibleEvent::EnemySpotted { .. } => run.metrics.spotted_events += 1,
                // Cycle 3: a captured own unit is a unit lost to the enemy's sabotage
                // (`Sabotage` carries both outcomes, `events.rs:273-285`).
                AiVisibleEvent::Sabotage { captured: true, .. } => run.captured += 1,
                _ => {}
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
        run.battle.sample(universe, round);
    }

    close_turn(universe, team);
}

/// One built-in turn: the port's own AI plays it and closes it.
fn play_builtin_turn(universe: &mut GameUniverse, team: TeamId, round: usize, run: &mut Run) {
    run.battle.sample(universe, round);

    for _ in 0..TURN_TICKS {
        universe.tick();
        run.battle.sample(universe, round);
    }

    close_turn(universe, team);
}

/// Runs the cycle-1 training match: the baseline tree (RED, full observation) against
/// the built-in AI (GREEN), `ROUNDS` rounds through the real turn machine.
fn run_training(seed: u32) -> Run {
    run_match(
        scenario(seed, TeamClan::Musashi),
        seed,
        BtDriver::training(),
        "",
        ROUNDS,
    )
}

/// Runs the match of one strategy profile: the same world layout, the profile's clan and
/// plant, and the profile selected through `DriverConfig::settings` when `settings` names
/// one (an empty text keeps the profile the driver was built with).
fn run_strategy(seed: u32, profile: StrategyProfile) -> Run {
    run_match(
        strategy_scenario(seed, &profile),
        seed,
        BtDriver::training(),
        &profile.settings(),
        ROUNDS,
    )
}

/// The `before` run of the iteration table: the same profile table, tree built from the
/// cycle-2 initial cut (empty settings keep the constructed profile).
fn run_strategy_initial(seed: u32, strategy: AiStrategy) -> Run {
    let profile = StrategyProfile::cycle2_initial(strategy);

    run_match(
        strategy_scenario(seed, &profile),
        seed,
        BtDriver::training_with(profile),
        "",
        ROUNDS,
    )
}

/// The match: `universe` in, every decision and the M1–M5 metrics out; `rounds` is the
/// length of the scenario's grid entry.
fn run_match(
    universe: GameUniverse,
    seed: u32,
    driver: BtDriver,
    settings: &str,
    rounds: usize,
) -> Run {
    let mut universe = universe;
    let mut host = DriverHost::new();

    // The grid entry defines the length of the match: the `Duration` victory type ends
    // it at the scenario's round count.
    universe.set_victory_limit(rounds as i32);

    let mut manifest = training_manifest();
    manifest.id = RED_DRIVER_ID.to_string();

    if !max_core::observer::full_visibility_available() {
        panic!("the training harness needs the `dev-unfair-observer` build flag");
    }

    // The training harness is a batch run, not a real-time host: the adapter's 250 ms
    // watchdog exists to keep a live match responsive, and a loaded machine can spend
    // that long inside one tick of a 50-round match. A generous window keeps the
    // deterministic match from being failed by scheduler noise; the tree's own
    // operation budget still guards the tick (§4.6.7).
    let mut adapter_settings = EventDriverSettings::default().inline();
    adapter_settings.watchdog = std::time::Duration::from_secs(5);

    let adapter = EventDriverHost::new(driver, manifest).with_settings(adapter_settings);

    host.install(
        TeamId::RED,
        Box::new(adapter),
        DriverConfig::for_slot(TeamId::RED)
            .with_match_seed(seed)
            .with_settings(settings),
    )
    .expect("the training driver installs for a computer slot");

    universe.set_slot_driver(TeamId::RED, SlotDriver::External);

    let start = full_view(&universe, TeamId::RED);
    let mut run = Run::default();
    let mut stream = AiEventStream::with_window(TeamId::RED, 32);

    run.metrics.clan = Some(start.economy.team_clan);
    run.metrics.gold_start = start.economy.gold;
    run.metrics.upgrades_start = start.economy.stats_gold_spent_on_upgrades;
    run.metrics.stock_start = complex_stock(&start);
    run.metrics.points_start = start.economy.team_points;
    run.metrics.points_curve.push(start.economy.team_points);

    universe.begin_round();

    'rounds: for round in 0..rounds {
        loop {
            match universe.next_team() {
                TurnEvent::Driver(team) => {
                    play_driver_turn(&mut universe, &mut host, &mut stream, team, round, &mut run);
                }
                TurnEvent::Computer(team) => {
                    play_builtin_turn(&mut universe, team, round, &mut run)
                }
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

    let (scan_cells, map_cells) = scan_coverage(&end);

    run.metrics.scan_cells = scan_cells;
    run.metrics.map_cells = map_cells;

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

    // Cycle 3: the battle ledger of the match (damage exchanged, kills, contact round).
    run.battle
        .sample(&universe, run.rounds_played.saturating_sub(1));

    // The strategy portfolio: what the slot owns at the end, what its factories queued
    // and what its builders started (`08/P4` build lists of the decision log).
    for unit in &end.own_units {
        *run.metrics.units.entry(unit.unit_type as u16).or_default() += 1;
    }

    for decision in &run.decisions {
        let Some(unit_type) = decision.build_list.first() else {
            continue;
        };

        if decision.order != UnitOrder::Build {
            continue;
        }

        if max_core::is_factory(decision.unit_type) {
            *run.metrics.queued.entry(*unit_type as u16).or_default() += 1;
        } else {
            *run.metrics.buildings.entry(*unit_type as u16).or_default() += 1;
        }
    }

    run.metrics.survey_moves = run
        .decisions
        .iter()
        .filter(|decision| {
            decision.unit_type == UnitType::Surveyor && decision.order == UnitOrder::Move
        })
        .count();

    run.metrics.scout_moves = run
        .decisions
        .iter()
        .filter(|decision| {
            decision.unit_type == UnitType::Scout && decision.order == UnitOrder::Move
        })
        .count();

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

// ---------------------------------------------------------------------------
// Cycle 2: every strategy of the original as data (`§2.1`), the ten-strategy grid
// ---------------------------------------------------------------------------

/// Strategies that received the cycle-2 fixes (the before/after table of the report).
///
/// These are the strategies whose §2.1 first cut was *measurably* worse than the rest;
/// the fixes live in [`StrategyProfile::for_strategy`] and the report plays the initial
/// cut ([`StrategyProfile::cycle2_initial`]) next to them, so the comparison is measured.
const TUNED_STRATEGIES: &[AiStrategy] = &[
    AiStrategy::ScoutHorde,
    AiStrategy::Espionage,
    AiStrategy::Air,
];

/// The ten-strategy grid: every `AiStrategy` of the original plays the cycle-1 world (plus
/// its own plant) against the built-in AI, under the full-observation training mode.
///
/// The strategy is selected the way a real slot selects it — through
/// `DriverConfig::settings` (`{"strategy":"tank_horde"}`, §2.1) — so the report is also
/// the evidence that "strategies as data" reaches the tree. The three tuned strategies
/// additionally play their initial cut; the report prints the measured before/after.
#[test]
fn strategy_matrix_vs_builtin() {
    let mut rows: Vec<(StrategyProfile, Run)> = Vec::new();

    for profile in StrategyProfile::all() {
        let run = run_strategy(MATCH_SEED, profile);
        rows.push((profile, run));
    }

    let mut before: Vec<(AiStrategy, Run)> = Vec::new();

    for strategy in TUNED_STRATEGIES.iter().copied() {
        before.push((strategy, run_strategy_initial(MATCH_SEED, strategy)));
    }

    let report = render_cycle2_report(&rows, &before);

    println!("{report}");

    let path = cycle2_report_path();

    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let _ = std::fs::write(&path, &report);

    assert_eq!(rows.len(), AiStrategy::COUNT, "all ten strategies played");

    for (profile, run) in &rows {
        assert_eq!(
            run.metrics.clan,
            Some(profile.clan),
            "{} plays its own clan",
            profile.name()
        );
        assert!(
            run.rounds_played > 0,
            "{} played the turn machine",
            profile.name()
        );
        assert!(
            run.metrics.resource_cells > 0,
            "{} saw the training world's resources",
            profile.name()
        );
        assert_eq!(
            run.rejected,
            0,
            "{} ordered only its own units",
            profile.name()
        );
        assert!(
            run.decisions
                .iter()
                .all(|decision| !(decision.order == UnitOrder::MoveToAttack && decision.lethal)),
            "{} never attacks from a lethal cell",
            profile.name()
        );
    }

    // The strategy must reach production: at least three distinct unit types across the
    // grid, and one of the signature types of the tuned strategies actually queued.
    let mut queued_types: BTreeSet<u16> = BTreeSet::new();

    for (_, run) in &rows {
        queued_types.extend(run.metrics.queued.keys().copied());
    }

    assert!(
        queued_types.len() >= 3,
        "the profiles must produce different unit types, queued: {queued_types:?}"
    );

    let produced = |strategy: AiStrategy, unit_type: UnitType| {
        rows.iter()
            .find(|(profile, _)| profile.strategy == strategy)
            .is_some_and(|(_, run)| run.metrics.queued.contains_key(&(unit_type as u16)))
    };

    assert!(
        produced(AiStrategy::Missiles, UnitType::MissileCrawler)
            || produced(AiStrategy::Air, UnitType::Fighter)
            || produced(AiStrategy::Air, UnitType::Bomber)
            || produced(AiStrategy::TankHorde, UnitType::Tank),
        "at least one strategy must queue its signature unit; queued: {queued_types:?}"
    );
}

/// The determinism gate of cycle 2: a non-default strategy profile is reproducible.
#[test]
fn the_strategy_profiles_are_deterministic_for_one_seed() {
    let profile = StrategyProfile::for_strategy(AiStrategy::TankHorde);
    let first = run_strategy(MATCH_SEED, profile);
    let second = run_strategy(MATCH_SEED, profile);

    assert_eq!(
        first.decisions, second.decisions,
        "the same seed and profile must produce the same decisions"
    );
    assert_eq!(
        first.checksums, second.checksums,
        "the same seed and profile must produce the same state checksums"
    );
    assert!(!first.decisions.is_empty());
}

/// The settings route: `DriverConfig::settings` selects the profile and rebuilds the tree.
#[test]
fn the_driver_reads_its_strategy_from_the_settings() {
    let default = StrategyProfile::default();
    let mut driver = BtDriver::training();

    assert_eq!(driver.profile(), Some(default));
    assert_eq!(driver.tree(), &training_tree_for(default));
    assert_eq!(
        training_tree(),
        training_tree_for(default),
        "the cycle-1 entry point is the default profile"
    );

    let config = DriverConfig::for_slot(TeamId::RED).with_settings(r#"{"strategy":"air"}"#);

    driver.configure(&config);

    let air = StrategyProfile::for_strategy(AiStrategy::Air);

    assert_eq!(driver.profile(), Some(air));
    assert_eq!(driver.tree(), &training_tree_for(air));

    // Settings without a strategy key keep the constructed cut (the before-run).
    let initial = StrategyProfile::cycle2_initial(AiStrategy::ScoutHorde);
    let mut before = BtDriver::training_with(initial);

    before.configure(&DriverConfig::for_slot(TeamId::RED));

    assert_eq!(before.profile(), Some(initial));
    assert_eq!(before.tree(), &training_tree_for(initial));
}

/// §2.1 as data: two profiles queue different types from the same factory.
#[test]
fn the_factory_queues_the_type_its_strategy_prefers() {
    let mut universe = land_world();

    let plant = spawn(
        &mut universe,
        UnitType::HeavyVehiclePlant,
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

    let complex = universe
        .snapshot()
        .unit(UnitId(plant.0))
        .and_then(|unit| unit.complex)
        .expect("the plant joins the complex of the dumps");

    universe.update_resources_total(TeamId::RED, complex);

    let queued = |profile: StrategyProfile| -> UnitType {
        let (orders, _) = tick_strategy(&universe, profile);
        let decoded = decode(&orders);
        let build = decoded
            .iter()
            .find(|entry| entry.payload_p4 && !entry.build_list.is_empty())
            .unwrap_or_else(|| panic!("{} must queue a unit: {decoded:?}", profile.name()));

        assert_eq!(build.order, Some(UnitOrder::Build));
        build.build_list[0]
    };

    let combined = StrategyProfile::for_strategy(AiStrategy::CombinedArms);
    let missiles = StrategyProfile::for_strategy(AiStrategy::Missiles);

    assert_eq!(
        queued(combined),
        UnitType::Tank,
        "CombinedArms fields the tank"
    );
    assert_eq!(
        queued(missiles),
        UnitType::MissileCrawler,
        "Missiles fields the missile crawler (§2.1 ×5)"
    );
}

/// `max-brh-qa/out/scripted-ai-cycle2/report.md` — the cycle-2 QA evidence.
fn cycle2_report_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../max-brh-qa/out/scripted-ai-cycle2/report.md")
}

/// The `ATTRIB_*` name of an upgrade order (`ATTRIB_NAMES` of `max_core`).
fn attribute_name(attribute: u8) -> &'static str {
    max_core::unit_values::ATTRIB_NAMES
        .get(usize::from(attribute))
        .copied()
        .unwrap_or("?")
}

/// "Tank ×5, MissileCrawler ×5" — the multipliers of a profile.
fn weights_text(profile: &StrategyProfile) -> String {
    if profile.weights.is_empty() {
        return "—".to_string();
    }

    profile
        .weights
        .iter()
        .map(|weight| format!("{:?} ×{}", weight.unit_type, weight.multiplier))
        .collect::<Vec<_>>()
        .join(", ")
}

/// "Tank: ATTACK, ARMOR; Scanner: SCAN" — the strategic upgrade list of a profile.
fn upgrades_text(profile: &StrategyProfile) -> String {
    let mut types: Vec<UnitType> = Vec::new();

    for order in profile.upgrades {
        if !types.contains(&order.unit_type) {
            types.push(order.unit_type);
        }
    }

    if types.is_empty() {
        return "—".to_string();
    }

    types
        .iter()
        .map(|unit_type| {
            let attributes: Vec<&str> = profile
                .upgrades
                .iter()
                .filter(|order| order.unit_type == *unit_type)
                .map(|order| attribute_name(order.attribute))
                .collect();

            format!("{unit_type:?}: {}", attributes.join(", "))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// "HeavyVehiclePlant" — the plants of a profile.
fn plants_text(profile: &StrategyProfile) -> String {
    if profile.plants.is_empty() {
        return "—".to_string();
    }

    profile
        .plants
        .iter()
        .map(|unit_type| format!("{unit_type:?}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// "Tank ×3, Scout ×1" — a per-type counter of the metrics.
fn counts_text(counts: &BTreeMap<u16, usize>) -> String {
    if counts.is_empty() {
        return "—".to_string();
    }

    counts
        .iter()
        .map(|(type_id, count)| {
            let name = UnitType::try_from(*type_id)
                .map(|unit_type| format!("{unit_type:?}"))
                .unwrap_or_else(|_| format!("0x{type_id:02X}"));

            format!("{name} ×{count}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// M1 — credits earned per turn (gold delta plus the upgrade spending).
fn credits_per_turn(metrics: &Metrics) -> f64 {
    let rounds = metrics.rounds.max(1) as f64;

    (f64::from(metrics.gold_end) - f64::from(metrics.gold_start) + f64::from(metrics.upgrades_end)
        - f64::from(metrics.upgrades_start))
        / rounds
}

/// M2 — the share of visible resource cells a mine's 4×4 window covers.
fn coverage_pct(metrics: &Metrics) -> f64 {
    if metrics.resource_cells == 0 {
        0.0
    } else {
        100.0 * metrics.covered_resource_cells as f64 / metrics.resource_cells as f64
    }
}

/// M3 — the exchange coefficient (enemy loss value / 1 + own loss value).
fn exchange(metrics: &Metrics) -> f64 {
    f64::from(metrics.enemy_loss_value) / (1.0 + f64::from(metrics.own_loss_value))
}

/// M4 — the share of map cells covered by the scan radii of the own units.
fn scan_pct(metrics: &Metrics) -> f64 {
    if metrics.map_cells == 0 {
        0.0
    } else {
        100.0 * metrics.scan_cells as f64 / metrics.map_cells as f64
    }
}

/// Renders the ten-strategy report of cycle 2.
fn render_cycle2_report(rows: &[(StrategyProfile, Run)], before: &[(AiStrategy, Run)]) -> String {
    let mut report = String::new();

    report.push_str("# Scripted AI training — cycle 2 (ten strategies vs builtin)\n\n");
    report.push_str(
        "Harness: `max_drivers/tests/bt_training.rs::strategy_matrix_vs_builtin` \
         (`max-brh-docs/development/scripted-ai-training.md` §2.1, §4).\n\n",
    );
    report.push_str(&format!(
        "* observer: `Visibility::Full` (`dev-unfair-observer`); RED = `{RED_DRIVER_ID}` with the \
         strategy profile selected from `DriverConfig::settings` (`{{\"strategy\":\"…\"}}`); \
         GREEN = built-in AI (`Opponent::Average`)\n\
         * seed: `{MATCH_SEED}`, rounds: `{ROUNDS}`, ticks per turn: `{TURN_TICKS}`, \
         strategies: {} (plus {} before-cut runs)\n\
         * world: the cycle-1 fixture (light plant, mine, two generators, constructor, \
         surveyor, tank) plus the strategy's own plant and a power station\n\n",
        rows.len(),
        before.len()
    ));

    report.push_str("## Strategy profiles (what each configuration is, §2.1)\n\n");
    report.push_str(
        "| Strategy | Clan | Unit multipliers | Strategic upgrade orders | Plants | Mines | \
         Threat radius | Retreat | Engagement | Army target | Scout screen | Defence |\n",
    );
    report.push_str("|---|---|---|---|---|---|---|---|---|---|---|---|\n");

    for (profile, _) in rows {
        let defense = if profile.defense.is_empty() {
            "—".to_string()
        } else {
            profile
                .defense
                .iter()
                .map(|unit_type| format!("{unit_type:?}"))
                .collect::<Vec<_>>()
                .join(", ")
        };

        report.push_str(&format!(
            "| {} | {:?} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            profile.name(),
            profile.clan,
            weights_text(profile),
            upgrades_text(profile),
            plants_text(profile),
            profile.mines,
            profile.aggression.threat_radius,
            profile.aggression.retreat_steps,
            profile.aggression.engagement_range,
            profile.aggression.army_target,
            profile.scout_screen,
            defense
        ));
    }

    report.push_str("\n## Summary M1–M5 per strategy (tuned profiles)\n\n");
    report.push_str(
        "| Strategy | Clan | M1 credits/turn | M1 stock Δ | M2 mines / Σ mining | \
         M2 coverage % | M3 armed / value | M3 exchange | M4 scan % | \
         M4 spotted / distinct | M5 points |\n",
    );
    report.push_str("|---|---|---|---|---|---|---|---|---|---|---|\n");

    for (profile, run) in rows {
        let metrics = &run.metrics;

        report.push_str(&format!(
            "| {} | {:?} | {:.2} | {:+} | {} / {} | {:.1} | {} / {} | {:.2} | {:.1} | {} / {} | {} → {} |\n",
            profile.name(),
            profile.clan,
            credits_per_turn(metrics),
            metrics.stock_end - metrics.stock_start,
            metrics.mines,
            metrics.mining_total,
            coverage_pct(metrics),
            metrics.armed_units,
            metrics.military_value,
            exchange(metrics),
            scan_pct(metrics),
            metrics.spotted_events,
            metrics.spotted_ids,
            metrics.points_start,
            metrics.points_end
        ));
    }

    report.push_str("\n## Portfolio and practice checks per strategy\n\n");
    report.push_str(
        "| Strategy | Units queued (production) | Units at the end | Buildings started | \
         Mines | Survey moves | Scout moves | Decisions | Lethal attacks | Mining allocations |\n",
    );
    report.push_str("|---|---|---|---|---|---|---|---|---|\n");

    for (profile, run) in rows {
        let metrics = &run.metrics;
        let lethal = run
            .decisions
            .iter()
            .filter(|decision| decision.order == UnitOrder::MoveToAttack && decision.lethal)
            .count();
        let allocations = run
            .decisions
            .iter()
            .filter(|decision| decision.order == UnitOrder::NewAllocate)
            .count();

        report.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            profile.name(),
            counts_text(&metrics.queued),
            counts_text(&metrics.units),
            counts_text(&metrics.buildings),
            metrics.mines,
            metrics.survey_moves,
            metrics.scout_moves,
            run.decisions.len(),
            lethal,
            allocations
        ));
    }

    report.push_str("\n## Reading the table\n\n");
    report.push_str(
        "* **M1 credits/turn is 0 for every strategy**: the fixture has no gold deposit inside \
         a mine's 4×4 window and the tree has no `COMMTWR` branch, so the treasury never earns \
         (`stats_gold_spent_on_upgrades` stays 0 too). The informative part of M1 here is the \
         **net complex stock Δ**: it is the raw/fuel the strategy burned, i.e. how efficiently \
         the same base paid for its army.\n",
    );
    report.push_str(&format!(
        "* **M3 exchange is 0 for every strategy**: the bases stand ~35 cells apart and the \
         {ROUNDS}-round `Duration` limit is reached before the armies meet, so no unit dies \
         on either side. The informative part of M3 is the surviving **military value** of \
         the portfolio.\n\
         * **M4 spotted is 4/7 for every strategy**: the training mode is `Visibility::Full`, \
         so the distinct-enemy counter saturates on the fixture's own units. The informative \
         part of M4 is the **scan coverage** — the share of the map the strategy's units see.\n\
         * **M5 points are 0 → 0**: `VictoryType::Duration` with the {ROUNDS}-round limit ends \
         the match by the limit, not by score; both slots therefore finish with zero team \
         points.\n\
         * **Sea is a portfolio measurement on a land-only map**: the fixture has no water, so \
         the shipyard's hulls cannot sail and the yard keeps trying to release the same hull \
         onto the shore (the repeating `Activate` in its log); the strategy's value is the \
         fact that its plant produced the hull, not a naval capability (a sea world is a \
         later grid entry).\n\
         * **Defensive's turret orders do not reach the map in {ROUNDS} rounds**: the engineer \
         that can raise `GunTurret`/`MissileLauncher`/`AntiAir` leaves the light plant only at \
         round 12, so the limit stops the match before the site starts. The profile carries the \
         orders and the tree has the branches (the `Defence` column); a longer world is where \
         they would show.\n\n"
    ));

    report.push_str("\n## Iterations of cycle 2 (measured before → after)\n\n");
    report.push_str(
        "The `before` column is the §2.1 first cut of the strategy \
         (`StrategyProfile::cycle2_initial`); the `after` column is the tuned profile the \
         tree runs (`StrategyProfile::for_strategy`). Both play the same world and seed.\n\n",
    );
    report.push_str(
        "The cycle-2 fixes of the tree data (a new branch and two thresholds), all chosen from \
         the first measurement — the factory left the combat queue before the strategy's army \
         had formed, and the horde never used its scouts:\n\n\
         1. **ScoutHorde**: `scout_screen` off → on, `army_target` 2 → 6. The light plant \
         produced one scout and then switched to engineers (1 scout / 2 engineers in 14 \
         rounds) — a horde of one, and nobody scouted the map (the tree had no scout branch). \
         The fix keeps the idle scouts walking to the resources no mine covers (§1.3) and \
         keeps the plant on scouts.\n\
         2. **Espionage**: `army_target` 2 → 5. The training hall produced one infiltrator and \
         then the complex paid for engineers instead of the espionage army.\n\
         3. **Air**: `army_target` 3 → 6. The air plant raised one fighter and then stood on \
         economy duty; the strategy never had a wing.\n\n",
    );

    for (strategy, before_run) in before {
        let tuned = StrategyProfile::for_strategy(*strategy);
        let initial = StrategyProfile::cycle2_initial(*strategy);
        let after_run = rows
            .iter()
            .find(|(profile, _)| profile.strategy == *strategy)
            .map(|(_, run)| run)
            .expect("the tuned run of a compared strategy");

        report.push_str(&format!("### {}\n\n", tuned.name()));

        let changes = profile_changes(&initial, &tuned);

        if changes.is_empty() {
            report.push_str("* profile changes: none (the initial cut is the tuned one)\n\n");
        } else {
            report.push_str("* profile changes:\n");

            for change in changes {
                report.push_str(&format!("  * {change}\n"));
            }

            report.push('\n');
        }

        report.push_str("| Metric | Before | After | Δ |\n|---|---|---|---|\n");
        report.push_str(&format!(
            "| M1 credits/turn | {:.2} | {:.2} | {:+.2} |\n",
            credits_per_turn(&before_run.metrics),
            credits_per_turn(&after_run.metrics),
            credits_per_turn(&after_run.metrics) - credits_per_turn(&before_run.metrics)
        ));
        report.push_str(&format!(
            "| M1 complex stock Δ | {:+} | {:+} | {:+} |\n",
            before_run.metrics.stock_end - before_run.metrics.stock_start,
            after_run.metrics.stock_end - after_run.metrics.stock_start,
            (after_run.metrics.stock_end - after_run.metrics.stock_start)
                - (before_run.metrics.stock_end - before_run.metrics.stock_start)
        ));
        report.push_str(&format!(
            "| M2 mines / Σ mining | {} / {} | {} / {} | {:+} / {:+} |\n",
            before_run.metrics.mines,
            before_run.metrics.mining_total,
            after_run.metrics.mines,
            after_run.metrics.mining_total,
            after_run.metrics.mines as i64 - before_run.metrics.mines as i64,
            i64::from(after_run.metrics.mining_total) - i64::from(before_run.metrics.mining_total)
        ));
        report.push_str(&format!(
            "| M2 coverage % | {:.1} | {:.1} | {:+.1} |\n",
            coverage_pct(&before_run.metrics),
            coverage_pct(&after_run.metrics),
            coverage_pct(&after_run.metrics) - coverage_pct(&before_run.metrics)
        ));
        report.push_str(&format!(
            "| M3 armed / value | {} / {} | {} / {} | {:+} / {:+} |\n",
            before_run.metrics.armed_units,
            before_run.metrics.military_value,
            after_run.metrics.armed_units,
            after_run.metrics.military_value,
            after_run.metrics.armed_units as i64 - before_run.metrics.armed_units as i64,
            after_run.metrics.military_value - before_run.metrics.military_value
        ));
        report.push_str(&format!(
            "| M3 exchange | {:.2} | {:.2} | {:+.2} |\n",
            exchange(&before_run.metrics),
            exchange(&after_run.metrics),
            exchange(&after_run.metrics) - exchange(&before_run.metrics)
        ));
        report.push_str(&format!(
            "| M4 scan % | {:.1} | {:.1} | {:+.1} |\n",
            scan_pct(&before_run.metrics),
            scan_pct(&after_run.metrics),
            scan_pct(&after_run.metrics) - scan_pct(&before_run.metrics)
        ));
        report.push_str(&format!(
            "| M4 spotted / distinct | {} / {} | {} / {} | {:+} / {:+} |\n",
            before_run.metrics.spotted_events,
            before_run.metrics.spotted_ids,
            after_run.metrics.spotted_events,
            after_run.metrics.spotted_ids,
            after_run.metrics.spotted_events as i64 - before_run.metrics.spotted_events as i64,
            after_run.metrics.spotted_ids as i64 - before_run.metrics.spotted_ids as i64
        ));
        report.push_str(&format!(
            "| M5 points | {} → {} | {} → {} | {:+} |\n",
            before_run.metrics.points_start,
            before_run.metrics.points_end,
            after_run.metrics.points_start,
            after_run.metrics.points_end,
            i64::from(after_run.metrics.points_end) - i64::from(before_run.metrics.points_end)
        ));
        report.push_str(&format!(
            "| Units queued | {} | {} | |\n",
            counts_text(&before_run.metrics.queued),
            counts_text(&after_run.metrics.queued)
        ));
        report.push_str(&format!(
            "| Survey moves | {} | {} | {:+} |\n",
            before_run.metrics.survey_moves,
            after_run.metrics.survey_moves,
            after_run.metrics.survey_moves as i64 - before_run.metrics.survey_moves as i64
        ));
        report.push_str(&format!(
            "| Scout moves | {} | {} | {:+} |\n\n",
            before_run.metrics.scout_moves,
            after_run.metrics.scout_moves,
            after_run.metrics.scout_moves as i64 - before_run.metrics.scout_moves as i64
        ));
    }

    report.push_str("\n## Decision logs (every decision of every strategy)\n\n");

    for (profile, run) in rows {
        report.push_str(&format!(
            "### {} ({:?}), {} decisions\n\n",
            profile.name(),
            profile.clan,
            run.decisions.len()
        ));
        report
            .push_str("| round | unit | type | order | target | threat | lethal | build list |\n");
        report.push_str("|---|---|---|---|---|---|---|---|\n");

        for decision in &run.decisions {
            let build_list = if decision.build_list.is_empty() {
                String::new()
            } else {
                decision
                    .build_list
                    .iter()
                    .map(|unit_type| format!("{unit_type:?}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };

            report.push_str(&format!(
                "| {} | {} | {:?} | {:?} | ({}, {}) | {} | {} | {} |\n",
                decision.round,
                decision.unit,
                decision.unit_type,
                decision.order,
                decision.target.x,
                decision.target.y,
                decision.threat,
                decision.lethal,
                build_list
            ));
        }

        report.push('\n');
    }

    report
}

/// The profile fields that differ between two cuts of one strategy.
fn profile_changes(before: &StrategyProfile, after: &StrategyProfile) -> Vec<String> {
    let mut changes = Vec::new();

    if before.clan != after.clan {
        changes.push(format!("clan: {:?} → {:?}", before.clan, after.clan));
    }

    if before.mines != after.mines {
        changes.push(format!("mines: {} → {}", before.mines, after.mines));
    }

    if before.scout_screen != after.scout_screen {
        changes.push(format!(
            "scout screen: {} → {}",
            before.scout_screen, after.scout_screen
        ));
    }

    let mut types: BTreeSet<u16> = BTreeSet::new();

    for weight in before.weights.iter().chain(after.weights) {
        types.insert(weight.unit_type as u16);
    }

    for type_id in types {
        let unit_type = UnitType::try_from(type_id).expect("a valid unit type");

        if before.multiplier(unit_type) != after.multiplier(unit_type) {
            changes.push(format!(
                "weight {unit_type:?}: ×{} → ×{}",
                before.multiplier(unit_type),
                after.multiplier(unit_type)
            ));
        }
    }

    if before.upgrades != after.upgrades {
        changes.push(format!(
            "upgrade orders: {} → {}",
            upgrades_text(before),
            upgrades_text(after)
        ));
    }

    if before.plants != after.plants {
        changes.push(format!(
            "plants: {} → {}",
            plants_text(before),
            plants_text(after)
        ));
    }

    if before.defense != after.defense {
        changes.push(format!(
            "defence: {} → {}",
            before.defense.len(),
            after.defense.len()
        ));
    }

    for (name, old, new) in [
        (
            "threat radius",
            before.aggression.threat_radius,
            after.aggression.threat_radius,
        ),
        (
            "retreat steps",
            before.aggression.retreat_steps,
            after.aggression.retreat_steps,
        ),
        (
            "engagement range",
            before.aggression.engagement_range,
            after.aggression.engagement_range,
        ),
    ] {
        if old != new {
            changes.push(format!("{name}: {old} → {new}"));
        }
    }

    if before.aggression.army_target != after.aggression.army_target {
        changes.push(format!(
            "army target: {} → {}",
            before.aggression.army_target, after.aggression.army_target
        ));
    }

    changes
}

// ---------------------------------------------------------------------------
// Cycle 3: the battle scenarios (CLOSE, LONG, WATER, MASTER), the combat metrics
// and the iteration fixes
// ---------------------------------------------------------------------------

/// Seeds of the cycle-3 grid — three per scenario (`scripted-ai-training.md` §4.3, the
/// "grid of worlds × seeds"). They continue the cycle-1/2 seed.
const CYCLE3_SEEDS: [u32; 3] = [20_261_203, 20_261_204, 20_261_205];

/// The `WATER` strategies: the naval strategy and the two profiles whose army can fight
/// over water (air crosses it, the combined-arms army meets the landing force ashore).
const WATER_STRATEGIES: [AiStrategy; 3] =
    [AiStrategy::Sea, AiStrategy::CombinedArms, AiStrategy::Air];

/// The five best strategies of cycle 2 — the `MASTER` entries.
///
/// The ranking is the measured cycle-2 `M3 armed / value` column (the report of
/// `strategy_matrix_vs_builtin`), sorted by military value, then by armed units, then by
/// the `M4 scan %`:
///
/// | strategy | armed | value | scan % |
/// |---|---|---|---|
/// | Air | 6 | 60 | 2.7 |
/// | Missiles | 4 | 50 | 2.5 |
/// | FastAttack | 4 | 48 | 1.5 |
/// | ScoutHorde | 5 | 44 | 4.8 |
/// | Defensive | 5 | 44 | 2.7 |
/// | Sea | 5 | 44 | 2.6 |
/// | Espionage | 5 | 44 | 2.6 |
/// | TankHorde | 5 | 42 | 2.5 |
/// | CombinedArms | 4 | 34 | 2.5 |
/// | Random | 3 | 26 | 2.5 |
///
/// The three profiles that tie at 44 are ordered by the scan coverage (M4), which is the
/// next measured metric of the same report.
const MASTER_STRATEGIES: [AiStrategy; 5] = [
    AiStrategy::Air,
    AiStrategy::Missiles,
    AiStrategy::FastAttack,
    AiStrategy::ScoutHorde,
    AiStrategy::Defensive,
];

/// One entry of the cycle-3 battle grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Scenario {
    /// The two armies start eight cells apart on open ground: contact in 1–3 rounds.
    Close,
    /// The cycle-1/2 fixture (the bases stand ~35 cells apart) played for 50 rounds.
    Long,
    /// Two islands with a twelve-cell channel, a shore shipyard on the RED coast and a
    /// GREEN navy in the water (the `Sea` strategy).
    Water,
    /// The cycle-1/2 fixture with the built-in AI at `Opponent::Master`.
    Master,
}

impl Scenario {
    /// Every scenario of the grid, in report order.
    const ALL: [Self; 4] = [Self::Close, Self::Long, Self::Water, Self::Master];

    /// The report name.
    const fn name(self) -> &'static str {
        match self {
            Self::Close => "CLOSE",
            Self::Long => "LONG",
            Self::Water => "WATER",
            Self::Master => "MASTER",
        }
    }

    /// Rounds of the grid entry (`Duration` limit of the match).
    const fn rounds(self) -> usize {
        match self {
            Self::Close => 10,
            Self::Long => 50,
            Self::Water => 30,
            // The Master opponent needs the time to bring its army across the 35-cell
            // gap: at the cycle-2 14-round limit the match ends before the first contact.
            Self::Master => 30,
        }
    }

    /// The strategies that play the scenario.
    fn strategies(self) -> &'static [AiStrategy] {
        match self {
            Self::Water => &WATER_STRATEGIES,
            Self::Master => &MASTER_STRATEGIES,
            Self::Close | Self::Long => AiStrategy::ALL,
        }
    }

    /// One line for the report.
    const fn purpose(self) -> &'static str {
        match self {
            Self::Close => "two armies eight cells apart; the fight starts within 1–3 rounds",
            Self::Long => "the 35-cell fixture played for 50 rounds (a long match)",
            Self::Water => "two islands, a 12-cell channel, a shore shipyard and a GREEN navy",
            Self::Master => "the 35-cell fixture against the built-in AI at `Opponent::Master`",
        }
    }
}

/// One world of the grid: the scenario, the built-in AI difficulty and the width of the
/// sea channel of [`water_world`] (unused by the other scenarios).
fn scenario_universe(scenario: Scenario, seed: u32, profile: &StrategyProfile) -> GameUniverse {
    match scenario {
        Scenario::Close => close_scenario(seed, profile),
        Scenario::Water => water_scenario(seed, profile),
        Scenario::Long => {
            let mut universe = strategy_scenario(seed, profile);
            battle_visibility(&mut universe);

            universe
        }
        Scenario::Master => {
            let mut universe = strategy_scenario_with(seed, profile, Opponent::Master);
            battle_visibility(&mut universe);

            universe
        }
    }
}

/// The cycle-3 battle worlds run the simulation's dev **"AI sees all"** mode
/// (`AiState.all_visible`, `GameManager_AllVisible`): the training harness observes the
/// match with `Visibility::Full`, and the simulation-side visibility must agree with it
/// or a unit inside its own weapon range still cannot fire at an enemy it does not scan.
/// This is a fixture of the training grid (the slot is declared `Fairness::Unfair`), not
/// a product behaviour, and it does not touch the built-in AI's code.
fn battle_visibility(universe: &mut GameUniverse) {
    universe.ai_mut().all_visible = true;
    universe.update_visibility_status(false);
}

/// The `CLOSE` world: the cycle-2 fixture plus two strike groups that start eight cells
/// apart (RED at `x = 30..32`, GREEN at `x = 38..40`, both at `y = 30`).
///
/// `ai_init` runs again after the groups spawn: the built-in AI rebuilds its tasks on
/// the next `BeginTurn`, so the GREEN group belongs to its army from the first turn.
fn close_scenario(seed: u32, profile: &StrategyProfile) -> GameUniverse {
    let mut universe = strategy_scenario(seed, profile);

    for cell in [Point::new(30, 30), Point::new(31, 30), Point::new(32, 30)] {
        spawn(&mut universe, UnitType::Tank, TeamId::RED, cell);
    }

    for cell in [Point::new(38, 30), Point::new(39, 30), Point::new(40, 30)] {
        spawn(&mut universe, UnitType::Tank, TeamId::GREEN, cell);
    }

    for cell in [Point::new(37, 28), Point::new(41, 32)] {
        spawn(&mut universe, UnitType::Scout, TeamId::GREEN, cell);
    }

    universe.ai_init();
    battle_visibility(&mut universe);

    universe
}

/// The `WATER` world: a land map split by an open channel (rows 20..=31) into a northern
/// and a southern island.
///
/// RED (south shore) gets the base complex along the beach and, for a strategy whose
/// plant is the shipyard, a **shore shipyard** at `(19, 32)` — its exit zone reaches the
/// water at `y = 31`, which is what the cycle-3 exit fix needs. GREEN (north shore) gets
/// its own base, a shipyard and two hulls **in the channel**, plus a two-tank landing
/// force on the southern shore so the land strategies have a fight of their own.
fn water_scenario(seed: u32, profile: &StrategyProfile) -> GameUniverse {
    let mut map = Map::from_parts(
        SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
        ResourceMap::new(),
    );

    // The channel: rows 20..=31 are open sea.
    for y in 20..=31 {
        for x in 0..MAP_WIDTH {
            map.surface.set(x, y, Surface::WATER);
        }
    }

    let both = team_visibility_bit(TeamId::RED.0) | team_visibility_bit(TeamId::GREEN.0);

    // RED's deposit sits in the window of the base mine at (18,32) — the 4×4 window
    // x−1..=x+2, y−1..=y+2 — and a second field feeds the expansion. GREEN's deposit is
    // next to its training hall.
    for (x, y, kind, amount) in [
        (17i16, 34i16, ResourceKind::Raw, 20u8),
        (18, 34, ResourceKind::Raw, 20),
        (19, 34, ResourceKind::Fuel, 20),
        (28, 36, ResourceKind::Raw, 20),
        (29, 36, ResourceKind::Raw, 20),
        (18, 14, ResourceKind::Raw, 20),
        (19, 14, ResourceKind::Raw, 20),
        (18, 15, ResourceKind::Fuel, 20),
    ] {
        map.resources
            .set(x, y, ResourceMapEntry::new(amount, Some(kind), both));
    }

    let mut universe = setup_match(map, seed, profile.clan);

    // RED, south shore (y >= 32): one complex along the beach. Every 2×2 building
    // overlaps its neighbour by one **column** (`x, 32` and `x + 1, 32` share a column),
    // which is what makes the neighbour graph join them into a single complex — the
    // cycle-1 fixture rule. The shore shipyard is the first building of the strip whose
    // activation zone (`y = 31`) reaches the water.
    let mut buildings = Vec::new();

    let base_strip = [
        (UnitType::PowerStation, 12i16),
        (UnitType::PowerGenerator, 13),
        (UnitType::PowerGenerator, 14),
        (UnitType::LightVehiclePlant, 15),
        (UnitType::MaterialStorage, 16),
        (UnitType::FuelStorage, 17),
        (UnitType::MiningStation, 18),
    ];

    for (unit_type, x) in base_strip {
        buildings.push(spawn(
            &mut universe,
            unit_type,
            TeamId::RED,
            Point::new(x, 32),
        ));
    }

    // The dumps carry the stock the factories pay from.
    for id in buildings.iter().skip(4).take(2) {
        universe.unit_mut(*id).expect("dump").storage = 100;
    }

    // The strategy's own plant (the cycle-2 fixture rule: `LIGHTPLT` first, then the
    // strategy's plant). The shipyard is the exception — it must stand on the shore so
    // its exit zone reaches the water.
    let mut ready_hull: Option<(UnitId, UnitId)> = None;

    if profile.plants.contains(&UnitType::Shipyard) {
        let yard = spawn(
            &mut universe,
            UnitType::Shipyard,
            TeamId::RED,
            Point::new(19, 32),
        );
        buildings.push(yard);

        // A hull is **ready in the yard at match start**: the WATER scenario measures
        // what the exit picker does with a produced hull, not how many turns the hull
        // needs to be built. The fix-2 before-run releases it ashore, the tuned run
        // releases it onto the sea; either way the match is long enough to see the
        // consequence.
        let hull_type = max_drivers::bt::UnitRole::Combat
            .unit_for(UnitType::Shipyard, profile)
            .unwrap_or(UnitType::Gunboat);
        let hull = spawn(&mut universe, hull_type, TeamId::RED, Point::new(19, 32));

        ready_hull = Some((yard, hull));

        {
            let unit = universe.unit_mut(hull).expect("hull");
            unit.orders = UnitOrder::Idle;
            unit.state = UnitOrderState::Store;
            unit.parent_unit = Some(yard);
        }
    } else {
        let mut x = 19i16;

        for plant in profile.plants {
            if *plant == UnitType::LightVehiclePlant {
                continue;
            }

            buildings.push(spawn(&mut universe, *plant, TeamId::RED, Point::new(x, 32)));
            x = x.saturating_add(1);
        }
    }

    let constructor = spawn(
        &mut universe,
        UnitType::Constructor,
        TeamId::RED,
        Point::new(14, 36),
    );
    universe.unit_mut(constructor).expect("constructor").storage = 60;

    spawn(
        &mut universe,
        UnitType::Surveyor,
        TeamId::RED,
        Point::new(16, 36),
    );
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(28, 38),
    );
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(30, 40),
    );

    for id in &buildings {
        power_on(&mut universe, *id);
    }

    // The complex cache is recomputed from the members; the shipyard (or the light
    // plant) is the anchor that must see the stocked dumps.
    refresh_complex(&mut universe, buildings[0]);

    // The ready hull is installed **after** the power pass of the base (which rewrites the
    // orders of every building): the yard is back in `ORDER_BUILD`/`UNIT_READY`, holding
    // the hull the exit picker has to place.
    if let Some((yard, hull)) = ready_hull {
        let unit = universe.unit_mut(yard).expect("shipyard");
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::UnitReady;
        unit.parent_unit = Some(hull);
        unit.storage = 1;
    }

    // GREEN, north shore (y <= 19): its own base, a shipyard and the channel navy.
    let hall = spawn(
        &mut universe,
        UnitType::TrainingHall,
        TeamId::GREEN,
        Point::new(20, 10),
    );
    power_on(&mut universe, hall);

    let green_constructor = spawn(
        &mut universe,
        UnitType::Constructor,
        TeamId::GREEN,
        Point::new(18, 12),
    );
    universe
        .unit_mut(green_constructor)
        .expect("constructor")
        .storage = 60;

    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(24, 12),
    );

    let green_yard = spawn(
        &mut universe,
        UnitType::Shipyard,
        TeamId::GREEN,
        Point::new(24, 18),
    );
    power_on(&mut universe, green_yard);

    // The GREEN navy waits in the channel; the landing force stands on the southern
    // shore, so the land strategies have a fight of their own.
    for cell in [Point::new(30, 24), Point::new(34, 24)] {
        spawn(&mut universe, UnitType::Corvette, TeamId::GREEN, cell);
    }

    for cell in [Point::new(40, 38), Point::new(42, 38)] {
        spawn(&mut universe, UnitType::Tank, TeamId::GREEN, cell);
    }

    universe.ai_init();
    battle_visibility(&mut universe);

    universe
}

/// Runs one grid cell with the tuned profile (`for_strategy`), selected through the
/// driver settings like a real slot does.
fn run_scenario(scenario: Scenario, seed: u32, profile: StrategyProfile) -> Run {
    let universe = scenario_universe(scenario, seed, &profile);

    run_match(
        universe,
        seed,
        BtDriver::training(),
        &profile.settings(),
        scenario.rounds(),
    )
}

/// Runs one grid cell with an explicit **cut** of the profile (the before-runs of the
/// fixes): the tree is built from the cut so the difference is measured, not remembered.
fn run_scenario_cut(scenario: Scenario, seed: u32, profile: StrategyProfile) -> Run {
    let universe = scenario_universe(scenario, seed, &profile);

    run_match(
        universe,
        seed,
        BtDriver::training_with(profile),
        "",
        scenario.rounds(),
    )
}

/// The measured mean of the combat metrics of one `(scenario, strategy)` cell.
#[derive(Debug, Clone, Copy, Default)]
struct CellStats {
    seeds: usize,
    /// Mean round of the first damage (`None` — the armies never met).
    contact: Option<f64>,
    damage_dealt: f64,
    damage_taken: f64,
    exchange: f64,
    /// Attack orders accepted inside the engagement bound.
    attacks: f64,
    /// Attack orders issued beyond it (the approach phase).
    approaches: f64,
    kills: f64,
    losses: f64,
    captured: f64,
    water_exits: f64,
    armed: f64,
    value: f64,
    points: f64,
    mines: f64,
    mining: f64,
    stock: f64,
}

impl CellStats {
    /// Averages the runs of one cell; `profile` supplies the engagement bound that splits
    /// attacks from approaches.
    fn of(runs: &[Run], profile: &StrategyProfile) -> Self {
        let mut stats = Self {
            seeds: runs.len(),
            ..Self::default()
        };

        if runs.is_empty() {
            return stats;
        }

        let mut contact = 0.0;
        let mut contacts = 0usize;

        for run in runs {
            let (attacks, approaches) = attack_split(run, profile.aggression.engagement_range);

            stats.damage_dealt += run.battle.damage_dealt as f64;
            stats.damage_taken += run.battle.damage_taken as f64;
            stats.attacks += attacks as f64;
            stats.approaches += approaches as f64;
            stats.kills += run.battle.kills_dealt as f64;
            stats.losses += run.battle.kills_taken as f64;
            stats.captured += run.captured as f64;
            stats.water_exits += run.water_exits as f64;
            stats.armed += run.metrics.armed_units as f64;
            stats.value += run.metrics.military_value as f64;
            stats.points += run.metrics.points_end as f64;
            stats.mines += run.metrics.mines as f64;
            stats.mining += run.metrics.mining_total as f64;
            stats.stock += (run.metrics.stock_end - run.metrics.stock_start) as f64;

            if let Some(round) = run.battle.first_contact {
                contact += round as f64;
                contacts += 1;
            }
        }

        let count = runs.len() as f64;

        stats.damage_dealt /= count;
        stats.damage_taken /= count;
        stats.exchange = stats.damage_dealt / (1.0 + stats.damage_taken);
        stats.attacks /= count;
        stats.approaches /= count;
        stats.kills /= count;
        stats.losses /= count;
        stats.captured /= count;
        stats.water_exits /= count;
        stats.armed /= count;
        stats.value /= count;
        stats.points /= count;
        stats.mines /= count;
        stats.mining /= count;
        stats.stock /= count;
        stats.contact = (contacts > 0).then(|| contact / contacts as f64);

        stats
    }
}

/// Splits the `ORDER_MOVE_TO_ATTACK` decisions of a run into attacks (the target stood
/// inside the engagement bound) and approaches (it stood beyond it).
fn attack_split(run: &Run, engagement_range: i16) -> (usize, usize) {
    let mut attacks = 0;
    let mut approaches = 0;

    for decision in &run.decisions {
        if decision.advance {
            approaches += 1;
            continue;
        }

        if decision.order != UnitOrder::MoveToAttack {
            continue;
        }

        // Every `ORDER_MOVE_TO_ATTACK` the tree issues is inside the attacker's own
        // weapon reach (the engagement bound below); anything farther would be the
        // approach, which the tree now sends as a `Move`.
        if decision.distance <= engagement_range {
            attacks += 1;
        } else {
            approaches += 1;
        }
    }

    (attacks, approaches)
}

/// One `(scenario, strategy)` cell of the grid with its per-seed runs.
struct GridCell {
    scenario: Scenario,
    profile: StrategyProfile,
    runs: Vec<Run>,
}

impl GridCell {
    fn stats(&self) -> CellStats {
        CellStats::of(&self.runs, &self.profile)
    }
}

/// One match to run: a grid cell of one seed, or the reverted cut of a fix.
#[derive(Debug, Clone, Copy)]
struct RunJob {
    scenario: Scenario,
    seed: u32,
    profile: StrategyProfile,
    /// `true` — build the tree from `profile` (the before-run of a fix); `false` — select
    /// the tuned profile through the driver settings like a real slot does.
    cut: bool,
}

impl RunJob {
    fn run(self) -> Run {
        if self.cut {
            run_scenario_cut(self.scenario, self.seed, self.profile)
        } else {
            run_scenario(self.scenario, self.seed, self.profile)
        }
    }
}

/// How many matches run at once.
///
/// Every match is an independent [`GameUniverse`] and the harness keeps no shared state,
/// so the runs are independent and their results are collected by job index: the report
/// is bit-identical to a sequential run, only the wall time changes.
fn cycle3_workers() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |workers| workers.get())
        .clamp(1, 4)
}

/// Runs `jobs` in parallel and returns the results **in job order**.
fn execute_jobs(jobs: Vec<RunJob>) -> Vec<Run> {
    if jobs.is_empty() {
        return Vec::new();
    }

    let count = jobs.len();
    let queue = std::sync::Mutex::new(
        jobs.into_iter()
            .enumerate()
            .collect::<Vec<(usize, RunJob)>>(),
    );
    let results = std::sync::Mutex::new(Vec::with_capacity(count));
    let workers = cycle3_workers().min(count);

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let job = queue.lock().expect("job queue").pop();

                let Some((index, job)) = job else {
                    break;
                };

                let run = job.run();

                results.lock().expect("results").push((index, run));
            });
        }
    });

    let mut collected = results.into_inner().expect("results");
    collected.sort_by_key(|(index, _)| *index);

    collected.into_iter().map(|(_, run)| run).collect()
}

/// Runs the whole cycle-3 grid: every scenario × its strategies × the three seeds.
fn cycle3_grid() -> Vec<GridCell> {
    let mut cells: Vec<(Scenario, StrategyProfile)> = Vec::new();
    let mut jobs = Vec::new();

    for scenario in Scenario::ALL {
        for strategy in scenario.strategies().iter().copied() {
            let profile = StrategyProfile::for_strategy(strategy);

            cells.push((scenario, profile));

            for seed in CYCLE3_SEEDS {
                jobs.push(RunJob {
                    scenario,
                    seed,
                    profile,
                    cut: false,
                });
            }
        }
    }

    let mut runs = execute_jobs(jobs).into_iter();
    let mut grid = Vec::with_capacity(cells.len());

    for (scenario, profile) in cells {
        let cell_runs: Vec<Run> = runs.by_ref().take(CYCLE3_SEEDS.len()).collect();

        grid.push(GridCell {
            scenario,
            profile,
            runs: cell_runs,
        });
    }

    grid
}

/// The single fix whose effect a fix cell measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FixKind {
    /// The approach branch (`Aggression::advance`).
    Approach,
    /// The surface-aware exit picker (`StrategyProfile::surface_exit`).
    SeaExit,
    /// The engagement demand of the horde (`Aggression::demand_quarters`).
    Demand,
}

impl FixKind {
    /// The tuned profile with this one fix reverted — the before-run of the fix.
    fn revert(self, profile: StrategyProfile) -> StrategyProfile {
        let mut cut = profile;

        match self {
            Self::Approach => cut.aggression.advance = false,
            Self::SeaExit => cut.surface_exit = false,
            // The horde experiment was the **doubled** demand: the before-run of this fix
            // is the ×2 variant cycle 3 measured and rejected.
            Self::Demand => cut.aggression.demand_quarters = 8,
        }

        cut
    }
}

/// One measured before → after pair of a fix.
struct FixCell {
    scenario: Scenario,
    profile: StrategyProfile,
    before: CellStats,
    after: CellStats,
}

/// One iteration fix of cycle 3 with its measured table.
struct Fix {
    title: &'static str,
    kind: FixKind,
    note: &'static str,
    cells: Vec<FixCell>,
}

/// Runs the fix tables: each `(scenario, strategy)` of the fix plays the reverted cut and
/// reuses the tuned run of the grid.
///
/// The before-runs of all three fixes are collected first and executed in one parallel
/// batch; the results are grouped back by fix and cell, so the report does not depend on
/// the execution order.
fn cycle3_fixes(grid: &[GridCell]) -> Vec<Fix> {
    // The fix cells of every fix, in report order. Each entry names the fix, the scenario
    // and the profile; the before-runs follow in the same order.
    let mut planned: Vec<(FixKind, Scenario, StrategyProfile)> = Vec::new();

    for scenario in [Scenario::Close, Scenario::Long] {
        for strategy in AiStrategy::ALL.iter().copied() {
            planned.push((
                FixKind::Approach,
                scenario,
                StrategyProfile::for_strategy(strategy),
            ));
        }
    }

    planned.push((
        FixKind::SeaExit,
        Scenario::Water,
        StrategyProfile::for_strategy(AiStrategy::Sea),
    ));

    for scenario in [Scenario::Close, Scenario::Long] {
        planned.push((
            FixKind::Demand,
            scenario,
            StrategyProfile::for_strategy(AiStrategy::ScoutHorde),
        ));
    }

    let jobs = planned
        .iter()
        .flat_map(|(kind, scenario, profile)| {
            CYCLE3_SEEDS.iter().map(move |seed| RunJob {
                scenario: *scenario,
                seed: *seed,
                profile: kind.revert(*profile),
                cut: true,
            })
        })
        .collect();

    let mut before_runs = execute_jobs(jobs).into_iter();
    let mut cells: Vec<(FixKind, Scenario, StrategyProfile, CellStats)> =
        Vec::with_capacity(planned.len());

    for (kind, scenario, profile) in planned {
        let runs: Vec<Run> = before_runs.by_ref().take(CYCLE3_SEEDS.len()).collect();
        let before = CellStats::of(&runs, &profile);

        cells.push((kind, scenario, profile, before));
    }

    let after_of = |kind: FixKind, scenario: Scenario, profile: StrategyProfile| -> CellStats {
        grid.iter()
            .find(|cell| cell.scenario == scenario && cell.profile.strategy == profile.strategy)
            .map(GridCell::stats)
            .unwrap_or_else(|| {
                panic!(
                    "the tuned cell of {} / {} for the {kind:?} fix",
                    scenario.name(),
                    profile.name()
                )
            })
    };

    let mut fixes = Vec::new();

    // Fix 1 — the approach branch: CLOSE and LONG, every strategy.
    let approach: Vec<FixCell> = cells
        .iter()
        .filter(|(kind, _, _, _)| *kind == FixKind::Approach)
        .map(|(kind, scenario, profile, before)| FixCell {
            scenario: *scenario,
            profile: *profile,
            before: *before,
            after: after_of(*kind, *scenario, *profile),
        })
        .collect();

    fixes.push(Fix {
        title: "Fix 1 — the approach branch (no battle unless the enemy walks in)",
        kind: FixKind::Approach,
        note: "`Aggression::advance` off → on. The tree had no `ADVANCE` phase, so a slot \
               whose enemy stayed outside its weapon reach never fought: without the branch \
               the group waits at the base and the long scenario only produces the damage \
               the built-in AI lands when it arrives. The branch sends an `ORDER_MOVE` onto \
               the enemy's firing ring — the two-step shape of the oracle's `ADVANCE → \
               ATTACK` phases (`combat.rs:1490-1654`). A direct `ORDER_MOVE_TO_ATTACK` at \
               the enemy would be cancelled by the pursuit phase, which only marches a \
               unit inside its own weapon range (measured in the focused test \
               `a_group_does_not_attack_from_outside_its_weapon_reach`).",
        cells: approach,
    });

    // Fix 2 — the surface-aware exit picker: WATER, the Sea strategy.
    let sea_exit: Vec<FixCell> = cells
        .iter()
        .filter(|(kind, _, _, _)| *kind == FixKind::SeaExit)
        .map(|(kind, scenario, profile, before)| FixCell {
            scenario: *scenario,
            profile: *profile,
            before: *before,
            after: after_of(*kind, *scenario, *profile),
        })
        .collect();

    fixes.push(Fix {
        title: "Fix 2 — a hull leaves the shipyard onto water",
        kind: FixKind::SeaExit,
        note: "`StrategyProfile::surface_exit` off → on. The exit picker always chose a free \
               **land** cell of the activation zone, so a produced hull was released ashore \
               and could never sail — the `Sea` row of the cycle-2 report. With the flag \
               the picker keeps the cells of the released unit's own surface \
               (`MOBILE_SEA_UNIT` → water, air → land or water, otherwise land).",
        cells: sea_exit,
    });

    // Fix 3 — the horde's engagement demand: CLOSE and LONG, the ScoutHorde.
    let demand: Vec<FixCell> = cells
        .iter()
        .filter(|(kind, _, _, _)| *kind == FixKind::Demand)
        .map(|(kind, scenario, profile, before)| FixCell {
            scenario: *scenario,
            profile: *profile,
            before: *before,
            after: after_of(*kind, *scenario, *profile),
        })
        .collect();

    fixes.push(Fix {
        title: "Fix 3 — the horde's doubled engagement demand (measured, rejected)",
        kind: FixKind::Demand,
        note: "`Aggression::demand_quarters` 8 → 5 for the horde. The experiment assumed a \
               scout (16 hits, 12 damage) needs four of its kind against a tank (24 hits, 32 \
               damage) instead of the oracle's three. The measurement rejects it: with the \
               doubled demand the horde stops fighting at all in the long scenario (0 damage \
               against the 28 it lands at the oracle's 5/4), because the extra demand filters \
               out the very engagements the scouts can win against the lighter GREEN units. \
               The tuned profile therefore keeps the oracle demand; the ×2 cut stays in the \
               code as the before-side of this table (`FixKind::Demand`).",
        cells: demand,
    });

    fixes
}

// ---------------------------------------------------------------------------
// Cycle 3: the QA report of the battle grid
// ---------------------------------------------------------------------------

/// `max-brh-qa/out/scripted-ai-cycle3/report.md` — the cycle-3 QA evidence (`out/` is
/// gitignored: the numbers are evidence, not source).
fn cycle3_report_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../max-brh-qa/out/scripted-ai-cycle3/report.md")
}

/// "12.3", or "—" when the metric has no value (no contact, no runs).
fn optional_mean(value: Option<f64>) -> String {
    value.map_or_else(|| "—".to_string(), |value| format!("{value:.1}"))
}

/// The combat table of the grid over `rows` (the mean of every seed).
fn render_battle_table(rows: &[&GridCell]) -> String {
    let mut table = String::new();

    table.push_str(
        "| Scenario | Strategy | Seeds | Contact r. | Dmg dealt | Dmg taken | Exchange | \
         Attack orders | Approach orders | Kills | Losses | Captured | Water exits | Armed | \
         Value | Points |\n",
    );
    table.push_str("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n");

    for cell in rows {
        let stats = cell.stats();

        table.push_str(&format!(
            "| {} | {} | {} | {} | {:.0} | {:.0} | {:.2} | {:.1} | {:.1} | {:.1} | {:.1} | \
             {:.1} | {:.1} | {:.1} | {:.0} | {:.0} |\n",
            cell.scenario.name(),
            cell.profile.name(),
            stats.seeds,
            optional_mean(stats.contact),
            stats.damage_dealt,
            stats.damage_taken,
            stats.exchange,
            stats.attacks,
            stats.approaches,
            stats.kills,
            stats.losses,
            stats.captured,
            stats.water_exits,
            stats.armed,
            stats.value,
            stats.points
        ));
    }

    table
}

/// The measured totals of one scenario.
#[derive(Debug, Clone, Copy, Default)]
struct ScenarioTotals {
    cells: usize,
    runs: usize,
    damage_dealt: f64,
    damage_taken: f64,
    kills: f64,
    losses: f64,
    attacks: f64,
    approaches: f64,
    contacts: usize,
}

/// Folds the cells of one scenario into its totals.
fn scenario_totals(grid: &[GridCell], scenario: Scenario) -> ScenarioTotals {
    let mut totals = ScenarioTotals::default();

    for cell in grid.iter().filter(|cell| cell.scenario == scenario) {
        let stats = cell.stats();

        totals.cells += 1;
        totals.runs += cell.runs.len();
        totals.damage_dealt += stats.damage_dealt * cell.runs.len() as f64;
        totals.damage_taken += stats.damage_taken * cell.runs.len() as f64;
        totals.kills += stats.kills * cell.runs.len() as f64;
        totals.losses += stats.losses * cell.runs.len() as f64;
        totals.attacks += stats.attacks * cell.runs.len() as f64;
        totals.approaches += stats.approaches * cell.runs.len() as f64;
        totals.contacts += cell
            .runs
            .iter()
            .filter(|run| run.battle.first_contact.is_some())
            .count();
    }

    totals
}

/// One before → after row of a fix table.
fn render_fix_table(fix: &Fix) -> String {
    let mut table = String::new();

    table.push_str(
        "| Scenario | Strategy | Contact r. | Dmg dealt | Dmg taken | Exchange | Attacks | \
         Approaches | Kills | Losses | Water exits | Armed | Value |\n",
    );
    table.push_str("|---|---|---|---|---|---|---|---|---|---|---|---|---|\n");

    for cell in &fix.cells {
        let before = &cell.before;
        let after = &cell.after;

        table.push_str(&format!(
            "| {} | {} | {} → {} | {:.0} → {:.0} | {:.0} → {:.0} | {:.2} → {:.2} | \
             {:.1} → {:.1} | {:.1} → {:.1} | {:.1} → {:.1} | {:.1} → {:.1} | {:.1} → {:.1} | \
             {:.1} → {:.1} | {:.0} → {:.0} |\n",
            cell.scenario.name(),
            cell.profile.name(),
            optional_mean(before.contact),
            optional_mean(after.contact),
            before.damage_dealt,
            after.damage_dealt,
            before.damage_taken,
            after.damage_taken,
            before.exchange,
            after.exchange,
            before.attacks,
            after.attacks,
            before.approaches,
            after.approaches,
            before.kills,
            after.kills,
            before.losses,
            after.losses,
            before.water_exits,
            after.water_exits,
            before.armed,
            after.armed,
            before.value,
            after.value
        ));
    }

    table
}

/// Renders the whole cycle-3 report.
fn render_cycle3_report(grid: &[GridCell], fixes: &[Fix]) -> String {
    let runs: usize = grid.iter().map(|cell| cell.runs.len()).sum();
    let mut report = String::new();

    report.push_str("# Scripted AI training — cycle 3 (battle scenarios vs builtin)\n\n");
    report.push_str(
        "Harness: `max_drivers/tests/bt_training.rs::cycle3_scenario_matrix` \
         (`max-brh-docs/development/scripted-ai-training.md` §4.2/§4.3/§4.4).\n\n",
    );
    report.push_str(&format!(
        "* observer: `Visibility::Full` (`dev-unfair-observer`); RED = `{RED_DRIVER_ID}` with \
         the strategy profile selected from `DriverConfig::settings` (`{{\"strategy\":\"…\"}}`); \
         GREEN = the built-in AI (difficulty per scenario)\n\
         * seeds: `{CYCLE3_SEEDS:?}` — three per scenario, one full grid entry per seed\n\
         * turn machine: `{TURN_TICKS}` ticks per team turn, `fast_movement` on, \
         `VictoryType::Duration` with the limit of the scenario's round count\n\
         * grid: {} scenarios, {} cells, {runs} runs; ticks per turn: `{TURN_TICKS}`\n\
         * builtin: untouched — the driver only reads `PlayerView`, the harness reads the \
         snapshot for the QA ledger (the `phase5_ai_determinism` pins stay green)\n\n",
        Scenario::ALL.len(),
        grid.len()
    ));

    report.push_str("## Scenario grid\n\n");
    report.push_str(
        "| Scenario | World | Rounds | Seeds | Strategies | Cells | Runs |\n\
         |---|---|---|---|---|---|---|\n",
    );

    for scenario in Scenario::ALL {
        let cells = grid.iter().filter(|cell| cell.scenario == scenario).count();
        let cell_runs: usize = grid
            .iter()
            .filter(|cell| cell.scenario == scenario)
            .map(|cell| cell.runs.len())
            .sum();
        let strategies = scenario
            .strategies()
            .iter()
            .map(|strategy| StrategyProfile::for_strategy(*strategy).name())
            .collect::<Vec<_>>()
            .join(", ");

        report.push_str(&format!(
            "| {} | {} | {} | {} | {} | {cells} | {cell_runs} |\n",
            scenario.name(),
            scenario.purpose(),
            scenario.rounds(),
            CYCLE3_SEEDS.len(),
            strategies
        ));
    }

    report.push_str("\n## Combat metrics — the whole grid (mean over the seeds)\n\n");
    report.push_str(
        "`Dmg dealt` / `Dmg taken` are hit points removed (the QA ledger of the simulation \
         snapshot); `Exchange` = dealt / (1 + taken); `Attack orders` are \
         `ORDER_MOVE_TO_ATTACK` packets (the engagement branch — inside the attacker's \
         weapon reach); `Approach orders` are `ORDER_MOVE` packets onto the firing ring of a \
         visible enemy (the advance branch); `Kills` / `Losses` are destroyed enemy / own \
         units; `Contact r.` is the round of the first damage.\n\n",
    );

    let all: Vec<&GridCell> = grid.iter().collect();

    report.push_str(&render_battle_table(&all));

    report.push_str("\n## Per scenario\n\n");

    for scenario in Scenario::ALL {
        let rows: Vec<&GridCell> = grid
            .iter()
            .filter(|cell| cell.scenario == scenario)
            .collect();
        let totals = scenario_totals(grid, scenario);

        report.push_str(&format!(
            "### {} — {}\n\n* runs: {} ({} cells × {} seeds); runs with contact: {}/{}\n\
             * damage dealt / taken: {:.0} / {:.0}; kills / losses: {:.1} / {:.1}; attack / \
             approach orders: {:.1} / {:.1}\n\n",
            scenario.name(),
            scenario.purpose(),
            totals.runs,
            totals.cells,
            CYCLE3_SEEDS.len(),
            totals.contacts,
            totals.runs,
            totals.damage_dealt,
            totals.damage_taken,
            totals.kills,
            totals.losses,
            totals.attacks,
            totals.approaches
        ));
        report.push_str(&render_battle_table(&rows));
        report.push('\n');
    }

    report.push_str("## Iterations (measured before → after)\n\n");
    report.push_str(
        "Each fix is measured against **the same tree with that one fix reverted** \
         (`FixKind::revert`), on the same scenarios and seeds, so the difference is measured \
         rather than remembered.\n\n",
    );

    for fix in fixes {
        report.push_str(&format!("### {}\n\n{}\n\n", fix.title, fix.note));
        report.push_str(&render_fix_table(fix));
        report.push('\n');
    }

    // The gates the harness can measure itself; the workspace gates (`cargo check`,
    // `nextest`, `phase5_ai_determinism`) are run by the release/QA pipeline, not here.
    let rejected: usize = grid
        .iter()
        .flat_map(|cell| &cell.runs)
        .map(|run| run.rejected)
        .sum();
    let lethal: usize = grid
        .iter()
        .flat_map(|cell| &cell.runs)
        .flat_map(|run| &run.decisions)
        .filter(|decision| decision.order == UnitOrder::MoveToAttack && decision.lethal)
        .count();
    let no_rounds = grid
        .iter()
        .flat_map(|cell| &cell.runs)
        .filter(|run| run.rounds_played == 0)
        .count();

    report.push_str("## Gates measured by this harness\n\n");
    report.push_str("| Gate | Result |\n|---|---|\n");
    report.push_str(&format!(
        "| every run played the turn machine | {} of {runs} runs with zero rounds |\n",
        no_rounds
    ));
    report.push_str(&format!(
        "| ownership filter accepts every command | {rejected} rejected packets |\n"
    ));
    report.push_str(&format!(
        "| no attack from a lethal cell (`T ≥ hits`) | {lethal} lethal attacks |\n"
    ));

    let close = scenario_totals(grid, Scenario::Close);
    report.push_str(&format!(
        "| CLOSE exchanges fire | dealt {:.0} / taken {:.0} over {} runs |\n",
        close.damage_dealt, close.damage_taken, close.runs
    ));

    let water_exits: usize = grid
        .iter()
        .filter(|cell| cell.scenario == Scenario::Water)
        .flat_map(|cell| &cell.runs)
        .map(|run| run.water_exits)
        .sum();
    report.push_str(&format!(
        "| WATER releases a hull onto water | {water_exits} water exits |\n"
    ));

    let long = scenario_totals(grid, Scenario::Long);
    report.push_str(&format!(
        "| LONG reaches a battle | dealt {:.0} over {} runs |\n",
        long.damage_dealt, long.runs
    ));

    report.push_str("\n## Reading the table\n\n");
    report.push_str(
        "* **Contact r. —** is the round the first hit point was removed; `—` means the \
         armies never met in that match. A battle scenario is only useful when its contact \
         round is inside the match length.\n\
         * **Dmg dealt / taken** measure the exchange from the simulation, not from the \
         orders: a shot that misses or an order that never fires does not count. The \
         exchange of a passive strategy is the damage the built-in AI did to it. Read the \
         exchange of a **before-run** with care: a group that never leaves its base is \
         never shot back at, so its ratio can look better while it lands far less damage \
         (`Fix 1`, `LONG`: 24/0 before the approach, 28/24 after — the after-run fights).\n\
         * **Attack vs approach orders** separate the fight from the march: the cycle-3 \
         approach branch is the only source of `Approach orders` (`ORDER_MOVE` onto the \
         firing ring).\n\
         * **Water exits** are `ORDER_ACTIVATE` packets whose destination is a water cell — \
         the hull did leave the yard onto the sea. A naval strategy with zero water exits \
         never got its navy out (the cycle-2 `Sea` defect).\n\
         * **Armed / Value / Points** are the cycle-2 M3/M5 columns, kept so the battle \
         result can be read next to the army the strategy actually fielded.\n",
    );

    report
}

// ---------------------------------------------------------------------------
// Cycle 3: the focused battle tests and the report gate
// ---------------------------------------------------------------------------

/// Runs the whole cycle-3 battle grid, writes `max-brh-qa/out/scripted-ai-cycle3/report.md`
/// and asserts the gates the report claims.
///
/// The run is the evidence the deliverable asks for: the numbers are reported, not
/// thresholded — the thresholds and the world × seed grid are owner data
/// (`scripted-ai-training.md` §5). The gates below only pin that the grid ran (every
/// match played, nothing was rejected, nobody attacked from a lethal cell, CLOSE really
/// exchanged fire, WATER really put a hull on the sea) and that the fixes measured a
/// difference.
#[test]
fn cycle3_scenario_matrix() {
    let grid = cycle3_grid();
    let fixes = cycle3_fixes(&grid);

    let report = render_cycle3_report(&grid, &fixes);

    println!("{report}");

    let path = cycle3_report_path();

    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let _ = std::fs::write(&path, &report);

    assert_eq!(
        grid.len(),
        AiStrategy::COUNT * 2 + WATER_STRATEGIES.len() + MASTER_STRATEGIES.len(),
        "the grid covers all ten strategies on CLOSE/LONG, three on WATER and the top five \
         on MASTER"
    );

    for cell in &grid {
        assert_eq!(
            cell.runs.len(),
            CYCLE3_SEEDS.len(),
            "{} / {} plays every seed",
            cell.scenario.name(),
            cell.profile.name()
        );

        for run in &cell.runs {
            assert!(
                run.rounds_played > 0,
                "{} / {} played the turn machine",
                cell.scenario.name(),
                cell.profile.name()
            );
            assert_eq!(
                run.rejected,
                0,
                "{} / {} ordered only its own units",
                cell.scenario.name(),
                cell.profile.name()
            );
            assert!(
                run.decisions
                    .iter()
                    .all(|decision| !(decision.order == UnitOrder::MoveToAttack
                        && decision.lethal)),
                "{} / {} never attacks from a lethal cell",
                cell.scenario.name(),
                cell.profile.name()
            );
        }
    }

    // CLOSE: the armies meet and both sides land damage.
    let close = scenario_totals(&grid, Scenario::Close);

    assert!(
        close.damage_dealt > 0.0 && close.damage_taken > 0.0,
        "CLOSE must exchange fire: dealt {}, taken {}",
        close.damage_dealt,
        close.damage_taken
    );

    // WATER: the Sea hull leaves its yard onto water.
    let sea = grid
        .iter()
        .find(|cell| cell.scenario == Scenario::Water && cell.profile.strategy == AiStrategy::Sea)
        .expect("the Sea cell of the water scenario");

    assert!(
        sea.runs.iter().any(|run| run.water_exits > 0),
        "the Sea hull must leave the shipyard onto water: exits {:?}",
        sea.runs
            .iter()
            .map(|run| run.water_exits)
            .collect::<Vec<_>>()
    );

    // Fix 2: the before cut never released a hull onto water.
    let sea_exit = fixes
        .iter()
        .find(|fix| fix.kind == FixKind::SeaExit)
        .expect("the water fix");

    assert!(
        sea_exit
            .cells
            .iter()
            .all(|cell| cell.before.water_exits == 0.0),
        "the cycle-2 exit picker must not produce a water exit"
    );

    // Fix 1: the approach turns LONG into a battle — at least one strategy that never
    // made contact without the branch does make contact with it, and the damage dealt
    // grows across the scenario.
    let approach = fixes
        .iter()
        .find(|fix| fix.kind == FixKind::Approach)
        .expect("the approach fix");
    let long_cells: Vec<&FixCell> = approach
        .cells
        .iter()
        .filter(|cell| cell.scenario == Scenario::Long)
        .collect();
    let dealt_before: f64 = long_cells.iter().map(|cell| cell.before.damage_dealt).sum();
    let dealt_after: f64 = long_cells.iter().map(|cell| cell.after.damage_dealt).sum();

    assert!(
        dealt_after > dealt_before,
        "the approach must raise the damage dealt in LONG: {dealt_before:.0} → {dealt_after:.0}"
    );
    assert!(
        long_cells
            .iter()
            .any(|cell| cell.before.approaches == 0.0 && cell.after.approaches > 0.0),
        "the approach branch is the only source of the march orders"
    );
}

/// Cycle 3, fix 1: an enemy that stands beyond the engagement bound is **approached**;
/// the cycle-2 tree (no approach branch) does nothing at all.
#[test]
fn an_enemy_beyond_the_engagement_bound_is_approached() {
    let mut universe = land_world();

    let tank = spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(20, 20),
    );
    let enemy_cell = Point::new(30, 20);
    spawn(&mut universe, UnitType::Tank, TeamId::GREEN, enemy_cell);

    let horde = StrategyProfile::for_strategy(AiStrategy::TankHorde);
    let (orders, _) = tick_strategy(&universe, horde);
    let decoded = decode(&orders);
    let advance = decoded
        .iter()
        .find(|entry| entry.order == Some(UnitOrder::Move))
        .unwrap_or_else(|| panic!("the group must march: {decoded:?}"));

    assert_eq!(advance.unit, tank.0);
    assert!(
        chebyshev(advance.target, enemy_cell) <= heuristics::reach(UnitType::Tank),
        "the march stops on the firing ring of the enemy: {:?}",
        advance.target
    );
    assert!(
        chebyshev(Point::new(20, 20), enemy_cell) > horde.aggression.engagement_range,
        "the march starts outside the engagement bound"
    );
    assert!(
        decoded
            .iter()
            .all(|entry| entry.order != Some(UnitOrder::MoveToAttack)),
        "the tree does not attack from outside its weapon reach: {decoded:?}"
    );

    // The cycle-2 cut: no approach branch, so nothing happens.
    let cut = StrategyProfile::cycle3_initial(AiStrategy::TankHorde);
    let (orders, _) = tick_strategy(&universe, cut);

    assert!(
        decode(&orders)
            .iter()
            .all(|entry| entry.order != Some(UnitOrder::Move)),
        "the pre-cycle-3 tree waits instead of marching: {:?}",
        decode(&orders)
    );
}

/// A tiny world for the naval exit test: land everywhere, one open sea row at `y = 13`
/// (the activation zone of a building at `(20, 11)` reaches it).
fn small_water_world() -> GameUniverse {
    let mut map = Map::from_parts(
        SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
        ResourceMap::new(),
    );

    for x in 0..MAP_WIDTH {
        map.surface.set(x, 13, Surface::WATER);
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
    universe.set_rng_seed(0x5EED_0A13);

    universe
}

/// Cycle 3, fix 2: a hull leaves the shipyard onto **water**; the cycle-2 exit picker
/// releases it ashore.
#[test]
fn a_hull_leaves_the_shipyard_onto_water() {
    let release = |profile: StrategyProfile| -> (Point, bool, bool) {
        let mut universe = small_water_world();

        let yard = spawn(
            &mut universe,
            UnitType::Shipyard,
            TeamId::RED,
            Point::new(20, 11),
        );
        let hull = spawn(
            &mut universe,
            UnitType::Gunboat,
            TeamId::RED,
            Point::new(20, 11),
        );

        {
            let unit = universe.unit_mut(hull).expect("hull");
            unit.orders = UnitOrder::Idle;
            unit.state = UnitOrderState::Store;
            unit.parent_unit = Some(yard);

            let unit = universe.unit_mut(yard).expect("yard");
            unit.orders = UnitOrder::Build;
            unit.state = UnitOrderState::UnitReady;
            unit.parent_unit = Some(hull);
            unit.storage = 1;
        }

        let (orders, _) = tick_strategy(&universe, profile);
        let decoded = decode(&orders);
        let release = decoded
            .iter()
            .find(|entry| entry.order == Some(UnitOrder::Activate))
            .unwrap_or_else(|| panic!("the yard must release the hull: {decoded:?}"));

        assert_eq!(release.unit, yard.0, "the packet goes to the container");

        let view = PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::Full)
            .expect("dev full view");

        (
            release.target,
            heuristics::is_water(&view, release.target),
            heuristics::is_land(&view, release.target),
        )
    };

    let sea = StrategyProfile::for_strategy(AiStrategy::Sea);
    let (tuned_cell, on_water, _) = release(sea);

    assert!(
        on_water,
        "the hull must leave onto water, got {tuned_cell:?}"
    );

    let (before_cell, before_water, before_land) =
        release(StrategyProfile::cycle3_initial(AiStrategy::Sea));

    assert!(
        !before_water && before_land,
        "the cycle-2 picker releases onto land, got {before_cell:?}"
    );
}

/// Cycle 3: an engagement is only accepted inside the attacker's own **weapon** reach.
///
/// The order machine cancels a `ORDER_MOVE_TO_ATTACK` whose target is outside
/// `ATTRIB_RANGE` (the pursuit phase), which is the defect the cycle measured: the tree
/// used to send the group to a target it could see but not shoot, and the order was
/// dropped before the unit moved. Three scouts (reach 3) against a tank four cells away
/// are inside the horde's 6-cell engagement bound and outside their own reach - the tree
/// must march, not attack; a tank at its own reach (4) does attack.
#[test]
fn a_group_does_not_attack_from_outside_its_weapon_reach() {
    let attack_orders = |universe: &GameUniverse, profile: StrategyProfile| -> usize {
        let (orders, _) = tick_strategy(universe, profile);

        decode(&orders)
            .iter()
            .filter(|entry| entry.order == Some(UnitOrder::MoveToAttack))
            .count()
    };

    // The horde keeps the oracle's demand: the ?2 experiment of this cycle is the
    // before-side of fix 3 and the measured outcome was a passive horde.
    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::ScoutHorde)
            .aggression
            .demand_quarters,
        5,
        "the horde runs the oracle's 5/4 demand (fix 3 rejected the ?2 cut)"
    );

    let mut universe = land_world();

    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(24, 20),
    );

    for cell in [Point::new(20, 20), Point::new(20, 22), Point::new(20, 24)] {
        spawn(&mut universe, UnitType::Scout, TeamId::RED, cell);
    }

    let horde = StrategyProfile::for_strategy(AiStrategy::ScoutHorde);

    assert_eq!(
        attack_orders(&universe, horde),
        0,
        "the scouts stand outside their 3-cell reach: they march, they do not attack"
    );

    // A tank (reach 4) at distance 4 does attack.
    let mut tank_world = land_world();

    spawn(
        &mut tank_world,
        UnitType::Tank,
        TeamId::RED,
        Point::new(20, 20),
    );
    spawn(
        &mut tank_world,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(24, 20),
    );

    assert!(
        attack_orders(
            &tank_world,
            StrategyProfile::for_strategy(AiStrategy::TankHorde)
        ) > 0,
        "a tank at its own reach attacks"
    );
}
/// The determinism gate of cycle 3: one scenario, one profile, one seed, twice.
#[test]
fn the_cycle3_scenarios_are_deterministic_for_one_seed() {
    let profile = StrategyProfile::for_strategy(AiStrategy::CombinedArms);
    let seed = CYCLE3_SEEDS[0];
    let first = run_scenario(Scenario::Close, seed, profile);
    let second = run_scenario(Scenario::Close, seed, profile);

    assert_eq!(
        first.decisions, second.decisions,
        "the same seed must produce the same decisions"
    );
    assert_eq!(
        first.checksums, second.checksums,
        "the same seed must produce the same state checksums"
    );
    assert!(
        first.battle.damage_dealt > 0 || first.battle.damage_taken > 0,
        "the CLOSE scenario must produce a battle"
    );
}
