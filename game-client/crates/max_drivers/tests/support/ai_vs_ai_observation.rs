//! Observation report helpers of the AI-vs-AI full-visibility QA harness.
//!
//! Split from `ai_vs_ai_observation.rs` under the 800-line test-file lock (Ar8).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use max_core::enums::{unit_flags, UnitOrder, UnitType};
use max_core::geo::{Point, DIRECTION_OFFSETS};
use max_core::team::TeamId;
use max_core::unit::UnitId;
use max_core::universe::{GameUniverse, StateRef};
use max_core::{is_factory, UnitTypeClassify, ACCESS_MODIFIER_SAME_CLASS_BLOCKS};

use crate::SNAPSHOT_TURNS;

/// All raw evidence collected by the run.
#[derive(Default)]
pub struct Observation {
    pub state: String,
    pub snapshots: String,
    pub events: String,
    pub orders: String,
    pub factories: String,
    pub objects: String,
    pub rejected: usize,
    pub rounds_played: usize,
}

/// Renders a point as `(x,y)`.
fn cell(point: Point) -> String {
    format!("({},{})", point.x, point.y)
}

/// Real units of one team in id order.
pub fn team_units<'a>(state: &StateRef<'a>, team: TeamId) -> Vec<&'a max_core::unit::UnitInfo> {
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
pub fn sample_round(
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

    // Owner task 2026-12-19: how many idle builders each slot still has while its
    // complex holds raw material. A builder may only stand idle when the complex
    // cannot pay for a construction; this line is the observation's evidence.
    for team in [TeamId::RED, TeamId::GREEN] {
        let raw: i32 = state.team_units()[usize::from(team.0)]
            .complexes
            .iter()
            .map(|complex| i32::from(complex.raw.max(0)))
            .sum();
        let idle_builders = team_units(&state, team)
            .into_iter()
            .filter(|unit| {
                matches!(unit.unit_type, UnitType::Constructor | UnitType::Engineer)
                    && matches!(unit.orders, UnitOrder::Await | UnitOrder::Sentry)
            })
            .count();

        let _ = writeln!(
            log.events,
            "BUILDERS turn={turn} round={round} team={team:?} idle={idle_builders} raw={raw}"
        );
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
