//! QA observation harness: two AI slots in a headless, full-visibility match.
//!
//! The owner task (2026-12-17): run AI against AI for 100 turns with no fog of
//! war, take periodic state snapshots of both sides, and inspect the AI's
//! behaviour (construction, complexes, mines, factory queues/exits, army).
//!
//! Both slots are `TeamKind::Computer` + `SlotDriver::External` with the
//! reference `plugin.bt-tree` training tree. The observation projection is the
//! dev `Visibility::Full` (`dev-unfair-observer`), so both trees and the
//! simulation (`AiState::all_visible`) see every unit and every resource cell.
//! The tree itself is the same as the shipped one; only the QA observation is
//! unfair.
//!
//! The harness writes the raw evidence to
//! `qa/out/ai-vs-ai-observation-2026-12-17/`:
//!
//! * `state-dump.txt` — every round, every live unit of both teams;
//! * `snapshots.txt` — the requested turns 1/10/20/40/60/80/100 with the
//!   structures, complexes, factory queues and exits, mine surveys and army;
//! * `events.txt` — spawns, losses, long turns, fallbacks, strategy log;
//! * `orders.txt` — every decoded order the two trees issued.
//!
//! Run:
//!
//! ```text
//! cargo test -p max_drivers --test ai_vs_ai_observation -- --ignored --nocapture
//! ```
//!
//! Test placement: `docs/development/test-organization.md` — this is a QA
//! observation harness over the public API, so it lives in `tests/`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use max_core::enums::{
    unit_flags, GameStateType, Opponent, PlayMode, Surface, TeamClan, UnitOrder, UnitOrderState,
    UnitType, VictoryType,
};
use max_core::events;
use max_core::game::{SlotDriver, TurnEvent};
use max_core::geo::{Point, DIRECTION_OFFSETS, MAP_TILES};
use max_core::input::{Command, OrderPayload, Packet08Order};
use max_core::map::{
    team_visibility_bit, Map, ResourceKind, ResourceMap, ResourceMapEntry, SurfaceMap,
};
use max_core::observer::{PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::unit::UnitId;
use max_core::universe::{GameUniverse, StateRef};
use max_core::{is_factory, UnitTypeClassify, ACCESS_MODIFIER_SAME_CLASS_BLOCKS};

use max_drivers::bt::{training_manifest, BtDriver};
use max_drivers::{
    DriverConfig, DriverHost, DriverTurnOutcome, EventDriverHost, EventDriverSettings,
    StrategySettings,
};

// ---------------------------------------------------------------------------
// Scenario constants
// ---------------------------------------------------------------------------

/// Match seed: the date of the observation, 2026-12-17.
const MATCH_SEED: u32 = 20_261_217;
/// Rounds to play (the owner's 100 turns).
const ROUNDS: usize = 100;
/// Simulation ticks of one team turn (the driver polls once per tick).
const TURN_TICKS: usize = 24;
/// Turns at which the detailed state snapshot is taken.
const SNAPSHOT_TURNS: [usize; 7] = [1, 10, 20, 40, 60, 80, 100];
/// Stable driver ids; the id feeds the driver's own RNG seed.
const RED_DRIVER_ID: &str = "plugin.bt-tree.red";
const GREEN_DRIVER_ID: &str = "plugin.bt-tree.green";
const OUTPUT_DIR: &str = "qa/out/ai-vs-ai-observation-2026-12-17";

// ---------------------------------------------------------------------------
// World
// ---------------------------------------------------------------------------

/// Spawns a unit and returns its id.
fn spawn(universe: &mut GameUniverse, unit_type: UnitType, team: TeamId, cell: Point) -> UnitId {
    universe
        .spawn_unit(unit_type, team, cell, 0)
        .unwrap_or_else(|| panic!("spawn {unit_type:?} for {team:?} at {cell:?}"))
}

/// Puts a building on `ORDER_POWER_ON`.
fn power_on(universe: &mut GameUniverse, id: UnitId) {
    let unit = universe.unit_mut(id).expect("building");
    unit.orders = UnitOrder::PowerOn;
    unit.state = UnitOrderState::ExecutingOrder;
}

/// One symmetric tournament base (the cycle-5 layout): constructor, surveyor,
/// tank, light and heavy plants, dumps, mine, two stations, gold refinery.
fn base(universe: &mut GameUniverse, team: TeamId, origin: Point) -> UnitId {
    let x = origin.x;
    let y = origin.y;

    let constructor = spawn(universe, UnitType::Constructor, team, origin);
    universe.unit_mut(constructor).expect("constructor").storage = 60;

    spawn(universe, UnitType::Surveyor, team, Point::new(x + 2, y));
    spawn(universe, UnitType::Tank, team, Point::new(x + 4, y));

    let plant = spawn(
        universe,
        UnitType::LightVehiclePlant,
        team,
        Point::new(x - 2, y + 2),
    );
    let heavy = spawn(
        universe,
        UnitType::HeavyVehiclePlant,
        team,
        Point::new(x - 3, y + 2),
    );
    let material = spawn(
        universe,
        UnitType::MaterialStorage,
        team,
        Point::new(x - 1, y + 2),
    );
    universe.unit_mut(material).expect("material dump").storage = 100;
    let fuel = spawn(universe, UnitType::FuelStorage, team, Point::new(x, y + 2));
    universe.unit_mut(fuel).expect("fuel dump").storage = 100;
    let mine = spawn(
        universe,
        UnitType::MiningStation,
        team,
        Point::new(x + 1, y + 2),
    );

    // A base that has already run its allocation once (6 fuel, 5 gold, 5 raw).
    if let Some(unit) = universe.unit_mut(mine) {
        unit.total_mining = 16;
        unit.fuel_mining = 6;
        unit.gold_mining = 5;
        unit.raw_mining = 5;
    }

    let station = spawn(
        universe,
        UnitType::PowerStation,
        team,
        Point::new(x - 3, y + 4),
    );
    let station_b = spawn(
        universe,
        UnitType::PowerStation,
        team,
        Point::new(x - 4, y + 4),
    );
    let refinery = spawn(
        universe,
        UnitType::GoldRefinery,
        team,
        Point::new(x - 1, y + 4),
    );

    for id in [
        plant, heavy, material, fuel, mine, station, station_b, refinery,
    ] {
        power_on(universe, id);
    }

    let complex = universe
        .snapshot()
        .unit(plant)
        .and_then(|unit| unit.complex)
        .expect("the base joins one complex");
    universe.update_resources_total(team, complex);

    constructor
}

/// The symmetric world: deep ore in the base window and a deeper expansion
/// field, mirrored for both teams (the cycle-6 soak fixture).
fn scenario() -> GameUniverse {
    let mut map = Map::from_parts(
        SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
        ResourceMap::new(),
    );
    let both = team_visibility_bit(TeamId::RED.0) | team_visibility_bit(TeamId::GREEN.0);

    for (x, y, kind) in [
        // RED base window around the mine at (21,22).
        (20i16, 21i16, ResourceKind::Gold),
        (23, 22, ResourceKind::Gold),
        (20, 24, ResourceKind::Gold),
        (21, 21, ResourceKind::Fuel),
        (22, 21, ResourceKind::Fuel),
        (23, 21, ResourceKind::Fuel),
        (21, 22, ResourceKind::Fuel),
        (22, 22, ResourceKind::Fuel),
        (20, 23, ResourceKind::Fuel),
        (21, 23, ResourceKind::Fuel),
        (22, 23, ResourceKind::Fuel),
        (20, 22, ResourceKind::Raw),
        (23, 23, ResourceKind::Raw),
        (22, 24, ResourceKind::Raw),
        (23, 24, ResourceKind::Raw),
        (21, 24, ResourceKind::Raw),
        // RED expansion field around (30, 26).
        (30, 26, ResourceKind::Raw),
        (31, 26, ResourceKind::Raw),
        (30, 27, ResourceKind::Raw),
        (31, 27, ResourceKind::Fuel),
        (29, 27, ResourceKind::Gold),
        // GREEN base window around the mine at (61,62).
        (60, 61, ResourceKind::Gold),
        (63, 62, ResourceKind::Gold),
        (60, 64, ResourceKind::Gold),
        (61, 61, ResourceKind::Fuel),
        (62, 61, ResourceKind::Fuel),
        (63, 61, ResourceKind::Fuel),
        (61, 62, ResourceKind::Fuel),
        (62, 62, ResourceKind::Fuel),
        (60, 63, ResourceKind::Fuel),
        (61, 63, ResourceKind::Fuel),
        (62, 63, ResourceKind::Fuel),
        (60, 62, ResourceKind::Raw),
        (63, 63, ResourceKind::Raw),
        (62, 64, ResourceKind::Raw),
        (63, 64, ResourceKind::Raw),
        (61, 64, ResourceKind::Raw),
        // GREEN expansion field around (70, 66).
        (70, 66, ResourceKind::Raw),
        (71, 66, ResourceKind::Raw),
        (70, 67, ResourceKind::Raw),
        (71, 67, ResourceKind::Fuel),
        (69, 67, ResourceKind::Gold),
    ] {
        map.resources
            .set(x, y, ResourceMapEntry::new(255, Some(kind), both));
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
    universe.set_rng_seed(MATCH_SEED);
    universe.set_fast_movement(true);
    universe.set_victory_type(VictoryType::Duration);
    // Far above the observation window: the run ends by the round budget.
    universe.set_victory_limit(1_000);

    for team in [TeamId::RED, TeamId::GREEN] {
        if let Some(slot) = universe.team_mut(team) {
            slot.team_type = TeamKind::Computer;
            slot.team_clan = TeamClan::VonGriffin;
        }

        if let Some(units) = universe.team_units_mut(team) {
            *units = TeamUnits::with_clan(TeamClan::VonGriffin);
        }
    }

    base(&mut universe, TeamId::RED, Point::new(20, 20));
    base(&mut universe, TeamId::GREEN, Point::new(60, 60));

    universe.ai_mut().settings.opponent = u8::from(Opponent::Average);
    universe.ai_init();
    // Full visibility for the simulation side too: the battle order machine
    // must agree with the full observation (`battle_visibility`, cycle 3).
    universe.ai_mut().all_visible = true;
    universe.update_visibility_status(false);

    universe
}

// ---------------------------------------------------------------------------
// Driver installation and turn loop
// ---------------------------------------------------------------------------

/// The full-observation projection of one slot.
fn view(universe: &GameUniverse, team: TeamId) -> PlayerView {
    PlayerView::observe(universe.snapshot(), team, Visibility::Full)
        .expect("the dev full observation is available in this test build")
}

/// Installs one external `plugin.bt-tree` driver on `team`, with the shipped
/// strategic settings (Average difficulty) and the dev full-observation manifest.
fn install(host: &mut DriverHost, universe: &mut GameUniverse, team: TeamId, id: &str) {
    let mut manifest = training_manifest();
    manifest.id = id.to_string();

    let adapter = EventDriverHost::new(BtDriver::training(), manifest)
        .with_settings(EventDriverSettings::default().inline());

    let config = DriverConfig::for_slot(team)
        .with_match_seed(MATCH_SEED)
        .with_settings(StrategySettings::slot_settings(Opponent::Average));

    host.install(team, Box::new(adapter), config)
        .expect("the reference tree installs for a computer slot");
    universe.set_slot_driver(team, SlotDriver::External);
}

/// Closes a team turn the way the engine does: packet 06 when the driver did not
/// close it, then the end-of-turn phase.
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

/// One decoded `08` order.
#[derive(Debug, Clone, Default)]
struct Decoded {
    unit: u16,
    order: Option<UnitOrder>,
    target: Point,
    build_list: Vec<UnitType>,
    mining: Option<(u8, u8, u8, u8)>,
}

/// Flattens a driver batch into its packet-08 orders.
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
            }
            OrderPayload::Empty => {}
        }

        decoded.push(entry);
    }

    decoded
}

/// One team's driver-led turn, with order and stability accounting.
fn play_driver_turn(
    universe: &mut GameUniverse,
    host: &mut DriverHost,
    team: TeamId,
    round: usize,
    log: &mut Observation,
) {
    let start = view(universe, team);

    if !host.begin_turn(team, &start) {
        let _ = writeln!(
            log.events,
            "ERROR round={round} team={team:?}: no driver turn"
        );
        return;
    }

    let mut closed = false;
    let mut polls = 0usize;
    let mut accepted = 0usize;

    for poll_index in 0..TURN_TICKS {
        let current = view(universe, team);
        let poll = host.poll_turn(team, &current, universe.snapshot());

        polls += 1;
        accepted += poll.orders.len();
        log.rejected += poll.rejected.len();

        for line in &poll.strategy_log {
            let _ = writeln!(log.events, "STRATEGY round={round} team={team:?} {line}");
        }

        for entry in decode(&poll.orders) {
            let unit_type = current
                .own_units
                .iter()
                .find(|unit| unit.id == entry.unit)
                .map(|unit| format!("{:?}", unit.unit_type))
                .unwrap_or_else(|| "?".to_string());
            let mining = entry
                .mining
                .map(|(total, raw, fuel, gold)| format!("{total}/{raw}/{fuel}/{gold}"))
                .unwrap_or_else(|| "-".to_string());

            let _ = writeln!(
                log.orders,
                "round={round} team={team:?} poll={} unit={} type={unit_type} order={:?} target=({},{}) build={:?} mining={mining}",
                poll_index + 1,
                entry.unit,
                entry.order,
                entry.target.x,
                entry.target.y,
                entry.build_list,
            );
        }

        for command in &poll.orders {
            universe.submit(command.clone());
        }

        match poll.outcome {
            DriverTurnOutcome::EndTurn | DriverTurnOutcome::NoDriver => {
                host.end_turn(team, &current);
                closed = true;
                break;
            }
            DriverTurnOutcome::FallbackTurn | DriverTurnOutcome::FallbackMatch => {
                let _ = writeln!(
                    log.events,
                    "FALLBACK round={round} team={team:?} outcome={:?}",
                    poll.outcome
                );
                host.end_turn(team, &current);
                closed = true;
                break;
            }
            DriverTurnOutcome::Continue => {}
        }

        universe.tick();
    }

    if closed {
        // Flush the last poll's orders inside the team's own turn (the
        // training harness rule): without it the final approach/attack would
        // execute on the next team's turn.
        for _ in 0..TURN_TICKS {
            universe.tick();
        }
    } else {
        let _ = writeln!(
            log.events,
            "LONG_TURN round={round} team={team:?} polls={polls} orders={accepted}"
        );
    }

    close_turn(universe, team);
}

// ---------------------------------------------------------------------------
// Observation
// ---------------------------------------------------------------------------

/// All raw evidence collected by the run.
#[derive(Default)]
struct Observation {
    state: String,
    snapshots: String,
    events: String,
    orders: String,
    factories: String,
    objects: String,
    rejected: usize,
    rounds_played: usize,
}

/// Renders a point as `(x,y)`.
fn cell(point: Point) -> String {
    format!("({},{})", point.x, point.y)
}

/// Real units of one team in id order.
fn team_units<'a>(state: &StateRef<'a>, team: TeamId) -> Vec<&'a max_core::unit::UnitInfo> {
    state
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| state.unit(id))
        .filter(|unit| unit.team == team && unit.unit_type.is_unit())
        .collect()
}

/// The result of querying a factory's exit cell.
struct ExitInfo {
    source: String,
    exit: Option<Point>,
    free: bool,
    occupants: Vec<String>,
    /// One line per candidate cell of the exit ring, with its blocker.
    blockers: String,
}

/// The factory exit cell and what occupies its candidate cells.
fn exit_info(state: &StateRef<'_>, factory: &max_core::unit::UnitInfo, team: TeamId) -> ExitInfo {
    let ready = factory.parent_unit.and_then(|id| state.unit(id));
    let (client_type, source) = if let Some(client) = ready {
        (
            client.unit_type,
            format!("ready {} {:?}", client.id.0, client.unit_type),
        )
    } else if let Some(head) = factory.build_list.first() {
        (*head, format!("next {head:?}"))
    } else {
        return ExitInfo {
            source: "no queued client".to_string(),
            exit: None,
            free: false,
            occupants: Vec::new(),
            blockers: String::new(),
        };
    };

    let client = match ready {
        Some(client) => client.clone(),
        None => max_core::unit::UnitInfo::new(client_type, team, UnitId::NO_ID),
    };
    let exit = state.factory_exit_cell(factory, &client);
    let occupants: Vec<String> = exit
        .map(|point| {
            state
                .units_at(point)
                .iter()
                .filter_map(|id| state.unit(*id))
                .filter(|other| other.hits > 0 && other.unit_type.is_unit())
                .map(|other| format!("{}({:?})", other.id.0, other.unit_type))
                .collect()
        })
        .unwrap_or_default();
    let free = exit.is_some() && occupants.is_empty();

    let mut blockers = String::new();

    if exit.is_none() {
        let size: i16 = if factory.is_quad() { 2 } else { 1 };
        let mut position = Point::new(factory.grid.x - 1, factory.grid.y + size);

        for direction in (0..8).step_by(2) {
            for _ in 0..=size {
                let step = DIRECTION_OFFSETS[direction];
                position = Point::new(position.x + step.x, position.y + step.y);

                let accessibility = state.is_accessible(
                    client_type,
                    team,
                    position,
                    ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                );
                let occupants: Vec<String> = state
                    .units_at(position)
                    .iter()
                    .filter_map(|id| state.unit(*id))
                    .map(|other| format!("{:?}#{}", other.unit_type, other.id.0))
                    .collect();

                let _ = write!(
                    blockers,
                    "{}:{}({}) ",
                    cell(position),
                    if accessibility > 0 { "ok" } else { "X" },
                    occupants.join(",")
                );
            }
        }
    }

    ExitInfo {
        source,
        exit,
        free,
        occupants,
        blockers,
    }
}

/// The detailed snapshot block of one team at one turn.
fn snapshot_team(state: &StateRef<'_>, team: TeamId, turn: usize, out: &mut String) {
    let Some(info) = state.team(team) else {
        return;
    };
    let units = team_units(state, team);
    let complexes = &state.team_units()[usize::from(team.0)].complexes;

    let _ = writeln!(
        out,
        "### {:?} — turn {turn}: gold={} points={} clan={:?} units={} complexes={}",
        team,
        state.team_units()[usize::from(team.0)].gold,
        info.team_points,
        info.team_clan,
        units.len(),
        complexes.len()
    );

    // Complex summary: stock and member count.
    for complex in complexes {
        let members: Vec<_> = units
            .iter()
            .filter(|unit| unit.complex.map(|id| id.0) == Some(complex.id))
            .collect();
        let _ = writeln!(
            out,
            "  COMPLEX id={} declared_buildings={} members={} raw={} fuel={} gold={} power={} workers={}",
            complex.id,
            complex.buildings,
            members.len(),
            complex.raw,
            complex.fuel,
            complex.gold,
            complex.power,
            complex.workers
        );

        for unit in &members {
            let _ = writeln!(
                out,
                "    member id={} {:?} @{} complex=Some({}) conn=0x{:02x} orders={:?}/{:?}",
                unit.id.0,
                unit.unit_type,
                cell(unit.grid),
                complex.id,
                unit.connectors,
                unit.orders,
                unit.state
            );
        }
    }

    // Structures: all stationary real units.
    let structures: Vec<_> = units
        .iter()
        .copied()
        .filter(|unit| unit.flags & unit_flags::STATIONARY != 0)
        .collect();

    let _ = writeln!(out, "  STRUCTURES ({}):", structures.len());

    for unit in &structures {
        let complex = unit
            .complex
            .map(|id| id.0.to_string())
            .unwrap_or_else(|| "-".to_string());
        let queue: Vec<String> = unit.build_list.iter().map(|t| format!("{t:?}")).collect();

        let _ = writeln!(
            out,
            "    id={} {:?} @{} complex={complex} conn=0x{:02x} orders={:?}/{:?} btime={} paused={} queue=[{}] parent={} storage={} hits={}",
            unit.id.0,
            unit.unit_type,
            cell(unit.grid),
            unit.connectors,
            unit.orders,
            unit.state,
            unit.build_time,
            unit.build_paused,
            queue.join(","),
            unit.parent_unit
                .map(|id| id.0.to_string())
                .unwrap_or_else(|| "-".to_string()),
            unit.storage,
            unit.hits
        );
    }

    // Factories: queue, pause and exit cell.
    let factories: Vec<_> = structures
        .iter()
        .copied()
        .filter(|unit| is_factory(unit.unit_type))
        .collect();

    let _ = writeln!(out, "  FACTORIES ({}):", factories.len());

    for unit in &factories {
        let info = exit_info(state, unit, team);
        let exit_text = info.exit.map(cell).unwrap_or_else(|| "NONE".to_string());
        let queue: Vec<String> = unit.build_list.iter().map(|t| format!("{t:?}")).collect();

        let _ = writeln!(
            out,
            "    id={} {:?} @{} orders={:?}/{:?} btime={} paused={} queue=[{}] source=[{}] exit={exit_text} exit_free={} occupants=[{}]",
            unit.id.0,
            unit.unit_type,
            cell(unit.grid),
            unit.orders,
            unit.state,
            unit.build_time,
            unit.build_paused,
            queue.join(","),
            info.source,
            if info.free { "yes" } else { "no" },
            info.occupants.join(",")
        );

        if !info.blockers.is_empty() {
            let _ = writeln!(out, "      exit_candidates: {}", info.blockers);
        }
    }

    // Mines: live survey of the mine's square, allocation and placement.
    let mines: Vec<_> = structures
        .iter()
        .copied()
        .filter(|unit| unit.unit_type == UnitType::MiningStation)
        .collect();

    let _ = writeln!(out, "  MINES ({}):", mines.len());

    for unit in &mines {
        let (raw, gold, fuel) = state.mining_survey(unit.grid);
        let on_resource = raw > 0 || gold > 0 || fuel > 0;

        let _ = writeln!(
            out,
            "    id={} @{} complex={} live_raw={raw} live_gold={gold} live_fuel={fuel} max_raw={} max_gold={} max_fuel={} alloc={}/{}/{}/{} (total/raw/fuel/gold) on_resource={} orders={:?}/{:?}",
            unit.id.0,
            cell(unit.grid),
            unit.complex
                .map(|id| id.0.to_string())
                .unwrap_or_else(|| "-".to_string()),
            unit.raw_mining_max,
            unit.gold_mining_max,
            unit.fuel_mining_max,
            unit.total_mining,
            unit.raw_mining,
            unit.fuel_mining,
            unit.gold_mining,
            if on_resource { "yes" } else { "NO" },
            unit.orders,
            unit.state
        );
    }

    // Mobile units and the army.
    let mobile: Vec<_> = units
        .iter()
        .copied()
        .filter(|unit| unit.flags & unit_flags::STATIONARY == 0)
        .collect();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();

    for unit in &mobile {
        *counts.entry(format!("{:?}", unit.unit_type)).or_default() += 1;
    }

    let summary: Vec<String> = counts
        .iter()
        .map(|(unit_type, count)| format!("{unit_type}={count}"))
        .collect();
    let _ = writeln!(out, "  MOBILE ({}): {}", mobile.len(), summary.join(", "));

    for unit in &mobile {
        let _ = writeln!(
            out,
            "    id={} {:?} @{} orders={:?}/{:?} combat={} hits={} storage={} target={}",
            unit.id.0,
            unit.unit_type,
            cell(unit.grid),
            unit.orders,
            unit.state,
            unit.unit_type.is_combat(),
            unit.hits,
            unit.storage,
            cell(state.order_data(unit.id).move_to)
        );
    }

    let _ = writeln!(out);
}

/// Samples the world: spawns/losses, the full per-round dump, and the detailed
/// snapshot block on a target turn.
fn sample_round(
    universe: &GameUniverse,
    turn: usize,
    round: usize,
    known: &mut BTreeMap<u16, (TeamId, UnitType, Point)>,
    log: &mut Observation,
) {
    let state = universe.snapshot();
    let target = SNAPSHOT_TURNS.contains(&turn);
    let mut now: BTreeMap<u16, (TeamId, UnitType, Point)> = BTreeMap::new();

    for id in state.unit_ids_in_order() {
        let Some(unit) = state.unit(id) else {
            continue;
        };
        if !unit.unit_type.is_unit() {
            continue;
        }

        now.insert(id.0, (unit.team, unit.unit_type, unit.grid));
    }

    // Spawns and losses since the previous sample.
    for (id, (team, unit_type, grid)) in &now {
        if !known.contains_key(id) && round > 0 {
            let _ = writeln!(
                log.events,
                "SPAWN turn={turn} round={round} team={team:?} id={id} type={unit_type:?} @{}",
                cell(*grid)
            );
        }
    }

    for (id, (team, unit_type, grid)) in known.iter() {
        if !now.contains_key(id) {
            let _ = writeln!(
                log.events,
                "LOST turn={turn} round={round} team={team:?} id={id} type={unit_type:?} @{}",
                cell(*grid)
            );
        }
    }

    *known = now;

    // Full per-round state dump.
    let _ = writeln!(log.state, "=== TURN {turn} (after round {round}) ===");

    for team in [TeamId::RED, TeamId::GREEN] {
        let gold = state.team_units()[usize::from(team.0)].gold;
        let points = state.team(team).map(|slot| slot.team_points).unwrap_or(0);
        let _ = writeln!(log.state, "-- {team:?} gold={gold} points={points}");

        for id in state.unit_ids_in_order() {
            let Some(unit) = state.unit(id) else {
                continue;
            };
            if unit.team != team || !unit.unit_type.is_unit() {
                continue;
            }

            let queue: Vec<String> = unit.build_list.iter().map(|t| format!("{t:?}")).collect();
            let data = state.order_data(id);

            let _ = writeln!(
                log.state,
                "turn={turn} round={round} team={team:?} id={} type={:?} @{} order={:?}/{:?} complex={} conn=0x{:02x} btime={} paused={} queue=[{}] parent={} target={} enemy={} mining={}/{}/{}/{} max={}/{}/{} storage={} hits={}",
                unit.id.0,
                unit.unit_type,
                cell(unit.grid),
                unit.orders,
                unit.state,
                unit.complex.map(|c| c.0.to_string()).unwrap_or_else(|| "-".to_string()),
                unit.connectors,
                unit.build_time,
                unit.build_paused,
                queue.join(","),
                unit.parent_unit.map(|p| p.0.to_string()).unwrap_or_else(|| "-".to_string()),
                cell(data.move_to),
                unit.enemy_unit.map(|e| e.0.to_string()).unwrap_or_else(|| "-".to_string()),
                unit.total_mining,
                unit.raw_mining,
                unit.fuel_mining,
                unit.gold_mining,
                unit.raw_mining_max,
                unit.gold_mining_max,
                unit.fuel_mining_max,
                unit.storage,
                unit.hits,
            );
        }
    }

    // Per-round factory status: queue, ready unit and exit cell.
    for team in [TeamId::RED, TeamId::GREEN] {
        for id in state.unit_ids_in_order() {
            let Some(unit) = state.unit(id) else {
                continue;
            };
            if unit.team != team || !unit.unit_type.is_unit() || !is_factory(unit.unit_type) {
                continue;
            }

            let info = exit_info(&state, unit, team);
            let queue: Vec<String> = unit.build_list.iter().map(|t| format!("{t:?}")).collect();
            let exit_text = info.exit.map(cell).unwrap_or_else(|| "NONE".to_string());

            let _ = writeln!(
                log.factories,
                "turn={turn} round={round} team={team:?} id={} {:?} @{} orders={:?}/{:?} btime={} queue=[{}] parent={} source=[{}] exit={exit_text} exit_free={}",
                unit.id.0,
                unit.unit_type,
                cell(unit.grid),
                unit.orders,
                unit.state,
                unit.build_time,
                queue.join(","),
                unit.parent_unit.map(|id| id.0.to_string()).unwrap_or_else(|| "-".to_string()),
                info.source,
                if info.free { "yes" } else { "no" },
            );
        }
    }

    // Non-unit objects (effects, decorations, site utilities) at the snapshots:
    // the full-observation view carries them too, and the orders log shows the
    // tree targeting some of these cells.
    if target {
        let _ = writeln!(log.objects, "=== TURN {turn} ===");
        for id in state.unit_ids_in_order() {
            let Some(unit) = state.unit(id) else {
                continue;
            };
            if unit.unit_type.is_unit() {
                continue;
            }

            let _ = writeln!(
                log.objects,
                "turn={turn} team={:?} id={} type={:?} @{} hits={} flags=0x{:x} orders={:?}/{:?}",
                unit.team,
                unit.id.0,
                unit.unit_type,
                cell(unit.grid),
                unit.hits,
                unit.flags,
                unit.orders,
                unit.state
            );
        }
    }

    // Detailed snapshot on the requested turns.
    if target {
        let _ = writeln!(log.snapshots, "## TURN {turn}");
        for team in [TeamId::RED, TeamId::GREEN] {
            snapshot_team(&state, team, turn, &mut log.snapshots);
        }
    }
}

/// The observation test: 100 rounds, both slots driven by `plugin.bt-tree`.
#[ignore = "QA observation run: heavy 100-round full-visibility AI match"]
#[test]
fn ai_vs_ai_full_visibility_observation() {
    assert!(
        max_core::full_visibility_available(),
        "this harness needs the dev-unfair-observer feature"
    );

    let mut universe = scenario();
    let mut host = DriverHost::new();

    install(&mut host, &mut universe, TeamId::RED, RED_DRIVER_ID);
    install(&mut host, &mut universe, TeamId::GREEN, GREEN_DRIVER_ID);

    let mut log = Observation::default();
    let mut known = BTreeMap::new();

    // Turn 1, before either team has acted.
    sample_round(&universe, 1, 0, &mut known, &mut log);
    universe.begin_round();

    let mut game_over = false;
    let mut rounds_played = 0usize;

    'rounds: for round in 0..ROUNDS {
        loop {
            match universe.next_team() {
                TurnEvent::Driver(team) => {
                    play_driver_turn(&mut universe, &mut host, team, round, &mut log)
                }
                TurnEvent::Computer(team) => {
                    let _ = writeln!(
                        log.events,
                        "ERROR round={round} team={team:?}: builtin turn on a driver slot"
                    );
                    // Keep the run alive: tick the built-in turn out, as the
                    // engine would.
                    for _ in 0..TURN_TICKS {
                        universe.tick();
                    }
                    close_turn(&mut universe, team);
                }
                TurnEvent::RoundClosed => break,
                TurnEvent::GameOver => {
                    game_over = true;
                    rounds_played = round + 1;
                    break 'rounds;
                }
                other => panic!("unexpected turn event: {other:?}"),
            }
        }

        rounds_played = round + 1;
        // The `RoundClosed` transition has already advanced `turn_counter`.
        sample_round(
            &universe,
            rounds_played + 1,
            rounds_played,
            &mut known,
            &mut log,
        );
    }

    let final_state = universe.snapshot();
    let final_turn = final_state.turn_counter();
    let red_units = team_units(&final_state, TeamId::RED).len();
    let green_units = team_units(&final_state, TeamId::GREEN).len();
    let rejected = log.rejected;
    let red_stats = host.stats(TeamId::RED);
    let green_stats = host.stats(TeamId::GREEN);
    host.shutdown_all();

    log.rounds_played = rounds_played;

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../")
        .join(OUTPUT_DIR);
    fs::create_dir_all(&dir).expect("the observation output directory");
    fs::write(dir.join("state-dump.txt"), &log.state).expect("state dump");
    fs::write(dir.join("snapshots.txt"), &log.snapshots).expect("snapshots");
    fs::write(dir.join("events.txt"), &log.events).expect("events");
    fs::write(dir.join("orders.txt"), &log.orders).expect("orders");
    fs::write(dir.join("factories.txt"), &log.factories).expect("factories");
    fs::write(dir.join("objects.txt"), &log.objects).expect("objects");

    let summary = format!(
        "AI vs AI full-visibility observation\n\
         seed={MATCH_SEED} rounds_requested={ROUNDS} rounds_played={rounds_played} \
         game_over={game_over} turn={final_turn}\n\
         drivers: RED={RED_DRIVER_ID} GREEN={GREEN_DRIVER_ID} (plugin.bt-tree, External, \
         Visibility::Full, AiState::all_visible=true)\n\
         final units: RED={red_units} GREEN={green_units} rejected={rejected}\n\
         RED stats={red_stats:?}\nGREEN stats={green_stats:?}\n"
    );
    fs::write(dir.join("summary.txt"), &summary).expect("summary");
    println!("{summary}");

    assert_eq!(
        rounds_played, ROUNDS,
        "the observation match must reach all {ROUNDS} rounds (game_over={game_over})"
    );
    assert!(!game_over, "the match ended before the 100-round window");
    assert_eq!(
        rejected, 0,
        "the ownership filter must accept every order of the reference tree"
    );
}
