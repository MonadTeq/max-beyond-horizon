//! Category: economy
//!
//! Economy scenarios (Ar1, `docs/qa/test-infrastructure-design.md` §3.4) and
//! the `TeamUnits` seam of `docs/qa/property-registry.md` §5.3.
//!
//! `PR-E-001` (gold ore → credits) is the registry row in its `planned` state:
//! the production path lands with the refinery turn. This module pins the two
//! parts that are already canonical — the rate (`Cargo_GetGoldConsumptionRate`,
//! `cargo.cpp:257`, exposed as `cargo_gold_consumption_rate`) and the clamp
//! against the team's available gold — with a `TeamUnits` fixture and a
//! `mockall` ledger. The mock lives here, in the test crate, never in
//! `max_core` (`docs/qa/test-infrastructure-design.md` §6.2).
//!
//! The `complex` section pins the **pooled** complex (`PR-E-005`/`PR-E-010`):
//! production pays from the sum of the member storages even when the storage
//! next to the factory is empty, and the end-of-turn optimizer re-allocates
//! mining for a raw (`production_manager.cpp:851-853`) or a gold
//! (`:859-861`) deficit before it pauses a factory or switches the comm tower
//! off. Both run through the public `GameUniverse` turn API; the AI fetch
//! (`TaskGetMaterials::DoTransfer`, `taskgetmaterials.cpp:138-150`) is a
//! `max_core` unit test (`ai::tasks::misc::supply::tests`).

use max_core::cargo_gold_consumption_rate;
use max_core::enums::{TeamClan, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::map::{ResourceKind, ResourceMapEntry};
use max_core::production::ProductionEventKind;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use mockall::automock;
use mockall::predicate::eq;

/// The gold ledger of a team: the only surface the exchange touches.
#[automock]
pub trait GoldLedger {
    /// Current team gold.
    fn gold(&self) -> u32;
    /// Removes `amount` gold from the team.
    fn spend(&mut self, amount: u32);
    /// Adds `amount` credits to the team.
    fn credit(&mut self, amount: u32);
}

impl GoldLedger for TeamUnits {
    fn gold(&self) -> u32 {
        TeamUnits::gold(self)
    }

    fn spend(&mut self, amount: u32) {
        self.set_gold(self.gold().saturating_sub(amount));
    }

    fn credit(&mut self, amount: u32) {
        self.set_gold(self.gold().saturating_add(amount));
    }
}

/// What the refinery turn may charge: the rate, clamped to the available gold.
fn clamp_exchange(gold_available: u32, rate: i32) -> u32 {
    let rate = u32::try_from(rate).unwrap_or(0);
    gold_available.min(rate)
}

/// `PR-E-001`: the gold-refinery rate is exactly 5 per turn.
#[test]
fn gold_refinery_rate_is_five_per_turn() {
    assert_eq!(cargo_gold_consumption_rate(UnitType::GoldRefinery), 5);
    assert_eq!(cargo_gold_consumption_rate(UnitType::Tank), 0);
}

/// `PR-E-001`: the exchange charges the rate, clamped to the available gold.
#[test]
fn exchange_rate_clamps_to_the_available_gold_and_the_registry_rate() {
    let rate = cargo_gold_consumption_rate(UnitType::GoldRefinery);

    let mut team = TeamUnits::new();
    team.set_gold(3);
    let charged = clamp_exchange(team.gold(), rate);
    team.spend(charged);
    team.credit(charged);

    assert_eq!(
        charged, 3,
        "the clamp must not charge more gold than the team has"
    );
    assert_eq!(
        team.gold(),
        3,
        "the exchange is value-neutral at the same rate"
    );

    let mut ledger = MockGoldLedger::new();
    ledger.expect_gold().return_const(3u32);
    ledger
        .expect_spend()
        .with(eq(3u32))
        .times(1)
        .return_const(());
    ledger
        .expect_credit()
        .with(eq(3u32))
        .times(1)
        .return_const(());

    let charged = clamp_exchange(ledger.gold(), rate);
    ledger.spend(charged);
    ledger.credit(charged);
}

// ---------------------------------------------------------------------------
// The pooled complex: production and the mine re-allocation
// ---------------------------------------------------------------------------

fn economy_state() -> GameUniverse {
    let mut state = GameUniverse::default();
    state.teams_mut()[0].team_type = TeamKind::Player;
    state.team_units_table_mut()[0] = TeamUnits::with_clan(TeamClan::Random);
    state
}

fn spawn(state: &mut GameUniverse, unit_type: UnitType, grid: Point) -> max_core::UnitId {
    state
        .spawn_unit(unit_type, TeamId::RED, grid, 0)
        .expect("spawn")
}

fn set_resource(state: &mut GameUniverse, x: i16, y: i16, amount: u8, kind: ResourceKind) {
    state
        .map_mut()
        .resources
        .set(x, y, ResourceMapEntry::new(amount, Some(kind), 0));
}

fn stored(state: &GameUniverse, complex: max_core::team::ComplexId) -> (i32, i32, i32) {
    let (materials, _) = state.snapshot().get_cargo_info(TeamId::RED, complex);
    (materials.raw, materials.fuel, materials.gold)
}

fn complex_of(state: &GameUniverse, id: max_core::UnitId) -> max_core::team::ComplexId {
    state
        .snapshot()
        .unit(id)
        .expect("unit")
        .complex
        .expect("complex")
}

/// Power/workers/fuel next to `anchor`: a `POWERSTN` (+6 power, 6 fuel), an
/// `FDUMP` (fuel reserve) and a `HABITAT` (+3 workers).
fn support_buildings(
    state: &mut GameUniverse,
    station_grid: Point,
    fuel_grid: Point,
    habitat_grid: Point,
) -> (max_core::UnitId, max_core::UnitId, max_core::UnitId) {
    let station = spawn(state, UnitType::PowerStation, station_grid);
    let fuel = spawn(state, UnitType::FuelStorage, fuel_grid);
    let habitat = spawn(state, UnitType::Habitat, habitat_grid);
    state.unit_mut(fuel).expect("fuel dump").storage = 200;

    for id in [station, habitat] {
        let _ = state.set_order(id, UnitOrder::PowerOn, UnitOrderState::ExecutingOrder);
    }

    (station, fuel, habitat)
}

/// `PR-E-005`/`PR-E-010`: the factory pays from the **complex pool** — the storage
/// next to it is empty, the surplus sits in the other dump, and the construction
/// runs (no pause).
///
/// ```text
///   TRAINHAL(20,20) 2×2 -- ADUMP(22,20, 0) -- ADUMP(23,20, 30)
///        |
///   POWERSTN(20,22) 2×2 -- FDUMP(22,22) -- HABITAT(23,22)
/// ```
#[test]
fn the_factory_pays_from_the_pool_when_its_adjacent_storage_is_empty() {
    let mut state = economy_state();
    let factory = spawn(&mut state, UnitType::TrainingHall, Point::new(20, 20));
    let empty = spawn(&mut state, UnitType::MaterialStorage, Point::new(22, 20));
    let full = spawn(&mut state, UnitType::MaterialStorage, Point::new(23, 20));
    state.unit_mut(full).expect("full dump").storage = 30;
    support_buildings(
        &mut state,
        Point::new(20, 22),
        Point::new(22, 22),
        Point::new(23, 22),
    );

    let complex = complex_of(&state, factory);
    for id in [empty, full] {
        assert_eq!(complex_of(&state, id), complex, "one connected complex");
    }
    assert_eq!(stored(&state, complex), (30, 200, 0));

    let mut manager = state.production_manager(TeamId::RED);
    manager.enqueue(factory, UnitType::Infantry).expect("queue");
    manager.commit(factory).expect("the pool pays for turn 1");
    drop(manager);

    state.manage_economy(TeamId::RED);
    let events = state.progress_build_state(TeamId::RED);

    assert!(
        events
            .iter()
            .all(|event| event.kind != ProductionEventKind::PausedNoMaterials),
        "the pool pays, no material pause: {events:?}"
    );
    assert_eq!(
        state.snapshot().unit(full).expect("full dump").storage,
        29,
        "the charge left the empty dump alone and took the unit from the pool"
    );
    assert_eq!(
        stored(&state, complex).0,
        29,
        "the pool lost exactly one raw unit"
    );
    assert_eq!(
        state.snapshot().unit(factory).expect("factory").build_time,
        1,
        "the construction advanced"
    );
}

/// A factory under construction with a raw deficit: the optimizer reallocates the
/// complex's mining (`production_manager.cpp:851-853`) before it pauses the
/// factory.
#[test]
fn a_raw_deficit_reallocates_the_mining_instead_of_pausing_the_factory() {
    let mut state = economy_state();
    // The surveyed square of the mine: raw 16, fuel 16, gold 8.
    set_resource(&mut state, 20, 20, 16, ResourceKind::Raw);
    set_resource(&mut state, 21, 20, 16, ResourceKind::Fuel);
    set_resource(&mut state, 20, 21, 8, ResourceKind::Gold);

    let mine = spawn(&mut state, UnitType::MiningStation, Point::new(20, 20));
    let factory = spawn(&mut state, UnitType::TrainingHall, Point::new(22, 20));
    support_buildings(
        &mut state,
        Point::new(20, 22),
        Point::new(22, 22),
        Point::new(23, 22),
    );

    {
        // The mine mines fuel only: the factory's 1 raw/turn is a deficit.
        let unit = state.unit_mut(mine).expect("mine");
        unit.orders = UnitOrder::PowerOn;
        unit.state = UnitOrderState::ExecutingOrder;
        unit.raw_mining = 0;
        unit.fuel_mining = 5;
        unit.total_mining = 5;
    }
    {
        let unit = state.unit_mut(factory).expect("factory");
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::ExecutingOrder;
        unit.build_time = 2;
        unit.build_rate = 1;
        unit.build_list = vec![UnitType::Infantry];
    }

    let complex = complex_of(&state, factory);
    assert_eq!(
        complex_of(&state, mine),
        complex,
        "mine and factory: one complex"
    );

    state.manage_economy(TeamId::RED);

    assert!(
        !state
            .snapshot()
            .unit(factory)
            .expect("factory")
            .build_paused,
        "the deficit was covered by re-allocating the mining, not by a pause"
    );
    assert_eq!(
        state.snapshot().unit(mine).expect("mine").raw_mining,
        1,
        "one free mining unit was moved to raw"
    );
    assert_eq!(
        state.snapshot().unit(mine).expect("mine").total_mining,
        6,
        "the free mining unit of the mine took the raw share"
    );
    assert_eq!(
        state.snapshot().unit(mine).expect("mine").fuel_mining,
        5,
        "the existing fuel share is untouched"
    );
}

/// A gold deficit (`COMMTWR` consumes 5/turn): the optimizer reallocates the
/// mining (`production_manager.cpp:859-861`) instead of switching the tower off.
#[test]
fn a_gold_deficit_reallocates_the_mining_instead_of_switching_the_comm_tower_off() {
    let mut state = economy_state();
    set_resource(&mut state, 20, 20, 16, ResourceKind::Raw);
    set_resource(&mut state, 21, 20, 16, ResourceKind::Fuel);
    set_resource(&mut state, 20, 21, 8, ResourceKind::Gold);

    let mine = spawn(&mut state, UnitType::MiningStation, Point::new(20, 20));
    let tower = spawn(&mut state, UnitType::GoldRefinery, Point::new(22, 20));
    support_buildings(
        &mut state,
        Point::new(20, 22),
        Point::new(22, 22),
        Point::new(23, 22),
    );

    {
        // No gold mining: the tower's 5 gold/turn is a deficit.
        let unit = state.unit_mut(mine).expect("mine");
        unit.orders = UnitOrder::PowerOn;
        unit.state = UnitOrderState::ExecutingOrder;
        unit.raw_mining = 0;
        unit.fuel_mining = 5;
        unit.gold_mining = 0;
        unit.total_mining = 5;
    }
    assert_eq!(
        state.snapshot().unit(tower).expect("tower").orders,
        UnitOrder::PowerOn,
        "the comm tower starts powered on"
    );

    let complex = complex_of(&state, mine);
    assert_eq!(
        complex_of(&state, tower),
        complex,
        "mine and tower: one complex"
    );

    state.manage_economy(TeamId::RED);

    assert_eq!(
        state.snapshot().unit(tower).expect("tower").orders,
        UnitOrder::PowerOn,
        "the tower was not switched off: the mining covers the gold rate"
    );
    assert_eq!(
        state.snapshot().unit(mine).expect("mine").gold_mining,
        5,
        "five free mining units were moved to gold"
    );
    assert_eq!(
        state.snapshot().unit(mine).expect("mine").total_mining,
        10,
        "the fuel share is preserved"
    );
}
