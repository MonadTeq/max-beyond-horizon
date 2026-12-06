//! Property rows: PR-E-016 (docs/qa/property-registry.md).
//! Complex power: factory start only with a sufficient balance,
//! automatic shutdown of buildings on a deficit and the message above the map.
//!
//! Oracle — `origins/max-cpp-port`:
//! * `cargo.cpp:70-138` — `Cargo_GetNetProduction`/`Cargo_ApplyUnitConsumption`
//!   (factory construction spends raw+power+life from the complex pool);
//! * `production_manager.cpp:481-562` — `OptimizePowerProduction`/
//!   `OptimizePowerConsumption` (generators are turned on/off by balance);
//! * `production_manager.cpp:677-790` — `ValidateIndustry` (construction
//!   stops on a shortage), `OptimizeAuxilaryIndustry`/
//!   `OptimizeMiningIndustry` (consumer shutdown order);
//! * `production_manager.cpp:308-330/792-804` — `ComposeIndustryMessage`/
//!   `DrawResourceMessage` (message text);
//! * `game_manager.cpp:2058-2076/8183-8204` — `ManageEconomy`/
//!   `ProgressBuildState` (when optimization runs).

use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::production::{BuildError, ProductionEventKind};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::{TeamClan, TeamUnits};

fn state() -> GameUniverse {
    let mut state = GameUniverse::default();
    state.teams_mut()[0].team_type = TeamKind::Player;
    state.team_units_table_mut()[0] = TeamUnits::with_clan(TeamClan::Random);
    state
}

fn spawn(state: &mut GameUniverse, unit_type: UnitType, grid: Point) -> max_core::UnitId {
    state
        .spawn_unit(unit_type, TeamId::RED, grid, 0)
        .expect("unit")
}

/// `Training Hall` factory at (12,11) and a raw storage at (12,12): one complex.
fn factory_with_raw(state: &mut GameUniverse, raw: i16) -> (max_core::UnitId, max_core::UnitId) {
    let factory = spawn(state, UnitType::TrainingHall, Point::new(12, 11));
    let dump = spawn(state, UnitType::MaterialStorage, Point::new(12, 13));
    state.unit_mut(dump).expect("MaterialStorage").storage = raw;

    assert_eq!(
        state.snapshot().unit(factory).expect("factory").complex,
        state
            .snapshot()
            .unit(dump)
            .expect("MaterialStorage")
            .complex,
        "завод и MaterialStorage — один комплекс"
    );

    (factory, dump)
}

/// `POWGEN` (+1 power) and `FDUMP` with fuel — a power producer.
fn add_power(state: &mut GameUniverse) -> (max_core::UnitId, max_core::UnitId) {
    let generator = spawn(state, UnitType::PowerGenerator, Point::new(14, 11));
    let fuel = spawn(state, UnitType::FuelStorage, Point::new(14, 12));
    state.unit_mut(fuel).expect("fuel dump").storage = 50;
    (generator, fuel)
}

/// `HABITAT` (+3 workers; it does not consume power itself).
fn add_workers(state: &mut GameUniverse) -> max_core::UnitId {
    spawn(state, UnitType::Habitat, Point::new(11, 12))
}

fn production_turn(state: &mut GameUniverse) -> Vec<max_core::ProductionEvent> {
    state.manage_economy(TeamId::RED);
    state.progress_build_state(TeamId::RED)
}

fn count_type(state: &GameUniverse, unit_type: UnitType) -> usize {
    state
        .snapshot()
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            state
                .snapshot()
                .unit(*id)
                .is_some_and(|unit| unit.unit_type == unit_type)
        })
        .count()
}

// ---------------------------------------------------------------------------
// 1. The factory does not start without the necessary resources
// ---------------------------------------------------------------------------

#[test]
fn factory_start_is_refused_without_power() {
    let mut state = state();
    let (factory, _dump) = factory_with_raw(&mut state, 20);

    let mut manager = state.production_manager(TeamId::RED);
    manager.enqueue(factory, UnitType::Infantry).expect("queue");

    // `Cargo_GetNetProduction(TRAINHAL)` = raw 1 + power 1 + life 1. There is no
    // power (no POWGEN/POWERSTN) — `StartBuilding` in C++ would immediately go
    // negative, `ValidateIndustry` would interrupt the order. The port does not start and does not
    // lose the queue.
    assert_eq!(
        manager.commit(factory),
        Err(BuildError::NotEnoughPower),
        "без энергии заказ не выполняется"
    );
    assert_eq!(manager.queue(factory), vec![UnitType::Infantry]);
    drop(manager);

    let unit = state.snapshot().unit(factory).expect("factory");
    assert_eq!(unit.build_time, 0, "очередь не стартует");
    assert_ne!(unit.orders, UnitOrder::Build);
}

#[test]
fn factory_start_is_refused_without_workers() {
    let mut state = state();
    let (factory, _dump) = factory_with_raw(&mut state, 20);
    add_power(&mut state);

    // Power is enough (POWGEN +1, TRAINHAL −1), but `Training Hall` also requires
    // a worker (`Cargo_GetLifeConsumptionRate(TRAINHAL) = 1`).
    let mut manager = state.production_manager(TeamId::RED);
    manager.enqueue(factory, UnitType::Infantry).expect("queue");
    assert_eq!(
        manager.commit(factory),
        Err(BuildError::NotEnoughWorkers),
        "без HABITAT рабочих нет"
    );
    drop(manager);

    add_workers(&mut state);

    let mut manager = state.production_manager(TeamId::RED);
    manager.enqueue(factory, UnitType::Infantry).expect("queue");
    manager
        .commit(factory)
        .expect("с рабочими и энергией заказ стартует");
}

#[test]
fn factory_start_is_refused_without_raw_materials() {
    let mut state = state();
    let (factory, _dump) = factory_with_raw(&mut state, 0);
    add_power(&mut state);
    add_workers(&mut state);

    let mut manager = state.production_manager(TeamId::RED);
    manager.enqueue(factory, UnitType::Infantry).expect("queue");
    assert_eq!(
        manager.commit(factory),
        Err(BuildError::NotEnoughMaterials),
        "первый ход нечем оплатить"
    );
}

// ---------------------------------------------------------------------------
// 2. A power deficit turns buildings off; recovery — by the C++ rule
// ---------------------------------------------------------------------------

#[test]
fn power_deficit_powers_off_research_center_before_the_mine() {
    let mut state = state();
    let mine = spawn(&mut state, UnitType::MiningStation, Point::new(10, 10));
    let research = spawn(&mut state, UnitType::ResearchCentre, Point::new(12, 11));
    let generator = spawn(&mut state, UnitType::PowerGenerator, Point::new(9, 11));
    let fuel = spawn(&mut state, UnitType::FuelStorage, Point::new(8, 11));
    state.unit_mut(fuel).expect("fuel").storage = 50;

    // `DeployUnit` puts RESEARCH in POWER_OFF; turn it on manually.
    let _ = state.set_order(research, UnitOrder::PowerOn, UnitOrderState::Init);

    let complex = state
        .snapshot()
        .unit(mine)
        .expect("mine")
        .complex
        .expect("complex");
    for id in [research, generator, fuel] {
        assert_eq!(
            state.snapshot().unit(id).expect("unit").complex,
            Some(complex)
        );
    }

    // Demand: mine 1 + RESEARCH 1 = 2; the generator gives 1 → deficit 1.
    let outcome = state.optimize_complex(TeamId::RED, complex, None, None, true);

    assert_eq!(
        state.snapshot().unit(research).expect("research").orders,
        UnitOrder::PowerOff,
        "C++ `OptimizeAuxilaryIndustry(RESEARCH)` — первый на отключение"
    );
    assert_eq!(
        state.snapshot().unit(mine).expect("mine").orders,
        UnitOrder::PowerOn,
        "шахта отключается только после RESEARCH (`OptimizeMiningIndustry`)"
    );
    assert_eq!(outcome.powered_off, vec![research]);
    let message = outcome.message.expect("сообщение о нехватке энергии");
    assert!(
        message.contains("More power needed, Research Center turned off."),
        "текст ComposeIndustryMessage: {message:?}"
    );
    assert!(message.starts_with("Adjustments made:"), "{message:?}");
}

#[test]
fn power_deficit_powers_off_the_mine_when_no_other_consumer_is_left() {
    let mut state = state();
    let mine = spawn(&mut state, UnitType::MiningStation, Point::new(10, 10));
    let complex = state
        .snapshot()
        .unit(mine)
        .expect("mine")
        .complex
        .expect("complex");

    // The mine has no power producer: it is on (`ORDER_POWER_ON`),
    // so its own consumption 1 > 0. C++ `OptimizeMiningIndustry`
    // turns the mine off (`production_manager.cpp:729-774`).
    let _ = state.set_order(mine, UnitOrder::PowerOn, UnitOrderState::Init);
    let outcome = state.optimize_complex(TeamId::RED, complex, None, None, true);

    assert_eq!(
        state.snapshot().unit(mine).expect("mine").orders,
        UnitOrder::PowerOff
    );
    assert_eq!(outcome.powered_off, vec![mine]);
    let message = outcome.message.expect("message");
    assert!(message.contains("More power needed, Mining Station turned off."));
}

#[test]
fn generators_are_switched_on_and_off_automatically() {
    let mut state = state();
    let mine = spawn(&mut state, UnitType::MiningStation, Point::new(10, 10));
    let generator = spawn(&mut state, UnitType::PowerGenerator, Point::new(9, 11));
    let fuel = spawn(&mut state, UnitType::FuelStorage, Point::new(8, 11));
    state.unit_mut(fuel).expect("fuel").storage = 50;

    let complex = state
        .snapshot()
        .unit(mine)
        .expect("mine")
        .complex
        .expect("complex");
    assert_eq!(
        state.snapshot().unit(generator).expect("gen").complex,
        Some(complex)
    );

    // POWGEN is off after `DeployUnit`; the mine requires 1 power — the generator
    // turns on automatically (`OptimizePowerProduction`).
    assert_eq!(
        state.snapshot().unit(generator).expect("generator").orders,
        UnitOrder::PowerOff
    );
    state.optimize_complex(TeamId::RED, complex, None, None, false);
    assert_eq!(
        state.snapshot().unit(generator).expect("generator").orders,
        UnitOrder::PowerOn,
        "генератор включён под спрос шахты"
    );

    // If there is no fuel, the generator turns off, and the mine — as a consumer.
    state.unit_mut(fuel).expect("fuel").storage = 0;
    state.optimize_complex(TeamId::RED, complex, None, None, false);
    assert_eq!(
        state.snapshot().unit(generator).expect("generator").orders,
        UnitOrder::PowerOff,
        "без топлива генератор не работает (`CheckPowerNeed`)"
    );
    assert_eq!(
        state.snapshot().unit(mine).expect("mine").orders,
        UnitOrder::PowerOff,
        "шахта без энергии выключается"
    );

    // Refueling turns the generator back on — but C++ does not turn the consumer
    // back on itself (`ProductionManager_OptimizeProduction` touches
    // only producers), so we turn the mine on as the player.
    state.unit_mut(fuel).expect("fuel").storage = 50;
    let _ = state.set_order(mine, UnitOrder::PowerOn, UnitOrderState::Init);
    state.optimize_complex(TeamId::RED, complex, None, None, false);
    assert_eq!(
        state.snapshot().unit(generator).expect("generator").orders,
        UnitOrder::PowerOn
    );
    assert_eq!(
        state.snapshot().unit(mine).expect("mine").orders,
        UnitOrder::PowerOn
    );
}

/// Regression for the manual defect "consumption ignores the storage reserve":
/// a `POWERSTN` is the only producer of the complex, the demand is 1 (a mine),
/// and the fuel sits in the connected `FDUMP`. The second stage of
/// `OptimizePowerProduction` (`production_manager.cpp:519-540`) plans the
/// station on; the old plan formula yielded zero stations for such a demand and
/// switched the running station off.
#[test]
fn power_station_runs_from_the_storage_reserve_across_a_turn() {
    let mut state = state();
    let mine = spawn(&mut state, UnitType::MiningStation, Point::new(10, 10));
    let station = spawn(&mut state, UnitType::PowerStation, Point::new(8, 10));
    let fuel = spawn(&mut state, UnitType::FuelStorage, Point::new(8, 12));
    state.unit_mut(fuel).expect("fuel").storage = 40;

    let complex = state
        .snapshot()
        .unit(mine)
        .expect("mine")
        .complex
        .expect("complex");
    assert_eq!(
        state.snapshot().unit(station).expect("station").complex,
        Some(complex),
        "the station shares the mine's complex"
    );

    // The station is running and the mine demands 1 power.
    let _ = state.set_order(station, UnitOrder::PowerOn, UnitOrderState::ExecutingOrder);
    let _ = state.set_order(mine, UnitOrder::PowerOn, UnitOrderState::ExecutingOrder);

    // A full economy turn: `Access_UpdateResourcesTotal` → `OptimizeComplexes`.
    state.manage_economy(TeamId::RED);

    assert_eq!(
        state.snapshot().unit(station).expect("station").orders,
        UnitOrder::PowerOn,
        "the station stays on: the FDUMP reserve pays its rate"
    );
    assert_eq!(
        state.snapshot().unit(mine).expect("mine").orders,
        UnitOrder::PowerOn
    );

    // The turn ends with 40 - 6 = 34 fuel in the dump (`update_production`
    // distributes the complex stock; the station rate is charged).
    assert_eq!(state.snapshot().unit(fuel).expect("fuel").storage, 34);
}

// ---------------------------------------------------------------------------
// 3. Pause of an already running construction and the message
// ---------------------------------------------------------------------------
#[test]
fn running_build_pauses_on_power_loss_and_resumes() {
    let mut state = state();
    let (factory, dump) = factory_with_raw(&mut state, 20);
    let (_generator, fuel) = add_power(&mut state);
    add_workers(&mut state);

    let mut manager = state.production_manager(TeamId::RED);
    manager.enqueue(factory, UnitType::Infantry).expect("queue");
    manager.commit(factory).expect("power/workers/raw enough");
    drop(manager);

    // Turn 1: paid, build_time 2 → 1.
    production_turn(&mut state);
    assert_eq!(
        state.snapshot().unit(factory).expect("factory").build_time,
        1
    );
    assert_eq!(state.snapshot().unit(dump).expect("dump").storage, 19);

    // Fuel ran out — the power producer cannot work.
    state.unit_mut(fuel).expect("fuel").storage = 0;

    let events = production_turn(&mut state);
    assert!(
        events
            .iter()
            .any(|event| event.kind == ProductionEventKind::PausedNoPower),
        "стройка встала из-за энергии: {events:?}"
    );
    assert_eq!(
        state.snapshot().unit(factory).expect("factory").build_time,
        1,
        "пауза не двигает build_time"
    );
    assert_eq!(count_type(&state, UnitType::Infantry), 0);
    assert_eq!(
        state.snapshot().unit(dump).expect("dump").storage,
        19,
        "пауза не списывает сырьё"
    );

    // The message above the map — C++ `ComposeIndustryMessage`/
    // `DrawResourceMessage`: the production turn runs on behalf of the team without
    // a "selected" unit, so the form "More power needed, X turned off."
    // with the "Adjustments made:" prefix.
    let message = state
        .take_industry_message()
        .expect("сообщение о нехватке энергии");
    assert!(
        message.contains("More power needed, Training Hall turned off."),
        "текст сообщения: {message:?}"
    );
    assert!(message.starts_with("Adjustments made:"), "{message:?}");

    // Fuel delivery: the generator turns on again, the construction reaches the end.
    state.unit_mut(fuel).expect("fuel").storage = 50;
    let events = production_turn(&mut state);
    assert!(
        events
            .iter()
            .any(|event| event.kind == ProductionEventKind::Spawned),
        "после восстановления энергии завод выпускает юнита: {events:?}"
    );
    assert_eq!(count_type(&state, UnitType::Infantry), 1);
}

#[test]
fn commit_message_names_the_missing_power() {
    let mut state = state();
    let (factory, _dump) = factory_with_raw(&mut state, 20);

    let mut manager = state.production_manager(TeamId::RED);
    manager.enqueue(factory, UnitType::Infantry).expect("queue");
    assert_eq!(manager.commit(factory), Err(BuildError::NotEnoughPower));
    drop(manager);

    let message = state.take_industry_message().expect("message");
    assert_eq!(message, "Cannot turn Training Hall on, power needed.");
}

// ---------------------------------------------------------------------------
// Determinism and snapshot
// ---------------------------------------------------------------------------

#[test]
fn energy_state_is_part_of_snapshot_and_crc() {
    fn build(generator_on: bool) -> GameUniverse {
        let mut state = state();
        let _ = factory_with_raw(&mut state, 20);
        let (generator, _fuel) = add_power(&mut state);
        add_workers(&mut state);
        if generator_on {
            let _ = state.set_order(generator, UnitOrder::PowerOn, UnitOrderState::Init);
        }
        state
    }

    let on = build(true);
    let off = build(false);

    assert_ne!(
        on.snapshot().snapshot_bytes(),
        off.snapshot().snapshot_bytes(),
        "приказ генератора входит в снапшот"
    );
    assert_ne!(
        on.snapshot().state_digest(),
        off.snapshot().state_digest(),
        "CRC состояния меняется вместе с энергетикой"
    );

    let same = build(true);
    assert_eq!(
        on.snapshot().snapshot_bytes(),
        same.snapshot().snapshot_bytes()
    );
    assert_eq!(on.snapshot().state_digest(), same.snapshot().state_digest());
}

#[test]
fn optimization_is_deterministic() {
    fn run() -> (Vec<u8>, u16) {
        let mut state = state();
        let (factory, _dump) = factory_with_raw(&mut state, 20);
        add_power(&mut state);
        add_workers(&mut state);
        spawn(&mut state, UnitType::ResearchCentre, Point::new(9, 12));

        let mut manager = state.production_manager(TeamId::RED);
        manager.enqueue(factory, UnitType::Infantry).expect("queue");
        let _ = manager.commit(factory);
        drop(manager);

        production_turn(&mut state);
        production_turn(&mut state);
        (
            state.snapshot().snapshot_bytes(),
            state.snapshot().state_digest(),
        )
    }

    assert_eq!(run(), run(), "два прогона энергии совпадают");
}
