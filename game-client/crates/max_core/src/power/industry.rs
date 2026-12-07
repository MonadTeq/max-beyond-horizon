//! Complex optimization: construction pauses, consumer shutdown and the shortage message.
//! Split from `power` under HR-2.2; behaviour-neutral.

use super::*;

/// How many `POWERSTN`/`POWGEN` the plan wants — the arithmetic of
/// `ProductionManager::OptimizePowerProduction` (`production_manager.cpp:481-549`).
///
/// The first stage (`:494-517`) picks stations and generators for the deficit.
/// The second stage (`:519-540`) is essential and was missing in the port: when
/// the generators cannot cover the residual (in particular when one station is
/// the only producer and the demand is 1 or 2, i.e. smaller than a station's 6
/// power), one more station is switched on. Without it the plan stayed at zero
/// stations for such a demand, so an enabled station was switched off and a
/// demand that a station with a full fuel reserve could serve was treated as
/// unservable (manual defect "consumption ignores the storage reserve").
///
/// Divergence from C++: `power_station_active` is `uint16_t` there, so a large
/// power surplus wraps the negative first-stage result and keeps every station
/// on; the port clamps the demand at zero and switches surplus producers off
/// (the QA-approved behavior described in the module header).
pub(crate) fn plan_power_production(
    demand: i32,
    station_count: usize,
    generator_count: usize,
) -> (usize, usize) {
    const STATION_POWER: i32 = 6;
    const STATION_FUEL: i32 = 6;
    const GENERATOR_POWER: i32 = 1;
    const GENERATOR_FUEL: i32 = 2;

    let demand = demand.max(0);

    // `(power + power_station_power_consumption_rate - count) / ...`
    // with `count = (generator_power * station_fuel) / generator_fuel = 3`.
    let count = (GENERATOR_POWER * STATION_FUEL) / GENERATOR_FUEL;
    let mut power = demand;
    let mut stations = ((power + STATION_POWER - count) / STATION_POWER).max(0) as usize;
    stations = stations.min(station_count);

    power = (power - stations as i32 * STATION_POWER).max(0);

    // `(power + generator_power - 1) / generator_power`.
    let mut generators = ((power + GENERATOR_POWER - 1) / GENERATOR_POWER).max(0) as usize;
    generators = generators.min(generator_count);

    power -= generators as i32 * GENERATOR_POWER;

    if power > 0 {
        let spare = station_count - stations;
        let extra = ((power + STATION_POWER - 1) / STATION_POWER).min(spare as i32);

        stations += extra.max(0) as usize;

        power = (demand - stations as i32 * STATION_POWER).max(0);

        generators = ((power + GENERATOR_POWER - 1) / GENERATOR_POWER).max(0) as usize;
        generators = generators.min(generator_count);
    }

    (stations, generators)
}

// ---------------------------------------------------------------------------
// Complex optimization
// ---------------------------------------------------------------------------

/// `ProductionManager_OptimizeProduction` (`production_manager.cpp:830-901`) in
/// the scope of power/workers/construction stopping.
///
/// `selected` — the player's selected unit (C++ `manager.selected_unit`): its
/// construction is stopped first, its messages go without the
/// "Adjustments made:" prefix. `proposal` — a factory that is about to start
/// construction (`BuildMenu::Build` → `StartBuilding`): a check whether the order fits.
/// `show_messages` — composition of [`IndustryOutcome::message`] for the top
/// map line (C++ `is_player`/`show_messages`).
pub(crate) fn optimize_complex(
    state: &mut GameState,
    team: TeamId,
    complex: ComplexId,
    selected: Option<UnitId>,
    proposal: Option<UnitId>,
    show_messages: bool,
) -> IndustryOutcome {
    let units = complex_units(state, team, complex);

    if units.is_empty() {
        return IndustryOutcome::default();
    }

    reset_pauses(state, &units);

    let mut adjustments: Vec<Adjustment> = Vec::new();
    let mut paused: Vec<(UnitId, Shortage)> = Vec::new();

    let mut totals = complex_totals(state, team, complex);

    // `OptimizePowerProduction` → `OptimizePowerConsumption`.
    totals = settle_producers(state, team, complex, &units, totals, &mut adjustments);

    // `UpdateLifeConsumption`.
    totals = settle_workers(state, team, complex, &units, totals, &mut adjustments);

    // Main loop of `ProductionManager_OptimizeProduction`: while there is a
    // negative balance, we stop constructions, then consumers.
    let mut guard = units.len().saturating_mul(4).saturating_add(16);

    while totals.has_deficit() && guard > 0 {
        guard -= 1;

        let Some(shortage) = totals.first_shortage() else {
            break;
        };

        // `production_manager.cpp:849-861`: every iteration of the debt loop first
        // tries to re-balance the negative resource by reallocating the complex's
        // mining — raw, fuel and gold alike (`OptimizeCargoProduction(CARGO_MATERIALS
        // / -FUEL / -GOLD, -total, false)`). Only a deficit the miner cannot cover
        // falls through to pausing the industry or switching consumers off.
        // `settle_producers` already allocates the fuel of the planned producers,
        // so the fuel arm covers the remaining cases.
        let reallocation = match shortage {
            Shortage::Raw if totals.raw < 0 => Some((MiningKind::Raw, -totals.raw)),
            Shortage::Fuel if totals.fuel < 0 => Some((MiningKind::Fuel, -totals.fuel)),
            Shortage::Gold if totals.gold < 0 => Some((MiningKind::Gold, -totals.gold)),
            _ => None,
        };

        if let Some((kind, amount)) = reallocation {
            let added =
                crate::alloc::optimize_cargo_production(state, team, complex, kind, amount, false);

            if added > 0 {
                totals = complex_totals(state, team, complex);
                continue;
            }
        }

        // `ValidateIndustry(selected, true)` — the selected/proposed factory
        // is stopped first (C++ `production_manager.cpp:877`).
        let selected_factory = selected.or(proposal).filter(|id| {
            state.unit(*id).is_some_and(|unit| {
                is_building_factory(unit) && !paused.iter().any(|(p, _)| p == id)
            })
        });

        if let Some(id) = selected_factory {
            if matches!(
                shortage,
                Shortage::Raw | Shortage::Power | Shortage::Workers
            ) {
                pause_factory(
                    state,
                    &mut paused,
                    &mut adjustments,
                    &mut totals,
                    team,
                    complex,
                    id,
                    shortage,
                );
                continue;
            }
        }

        if shortage == Shortage::Power {
            // C++ `OptimizeProduction` (`:877-881`): RESEARCH → GREENHSE →
            // COMMTWR, then constructions (`OptimizeIndustry`), then MININGST.
            if let Some(id) = pick_auxiliary_to_off(state, &units) {
                let _ = state.set_order(id, UnitOrder::PowerOff, UnitOrderState::Init);
                adjustments.push(Adjustment::PowerOff {
                    unit: id,
                    shortage: Shortage::Power,
                });
                totals = complex_totals(state, team, complex);
                continue;
            }

            if let Some(id) = pick_factory_to_pause(state, &units, &paused, selected, proposal) {
                pause_factory(
                    state,
                    &mut paused,
                    &mut adjustments,
                    &mut totals,
                    team,
                    complex,
                    id,
                    shortage,
                );
                continue;
            }

            if let Some(id) = pick_mine_to_off(state, &units) {
                let _ = state.set_order(id, UnitOrder::PowerOff, UnitOrderState::Init);
                adjustments.push(Adjustment::PowerOff {
                    unit: id,
                    shortage: Shortage::Power,
                });
                totals = complex_totals(state, team, complex);
                continue;
            }
        } else if matches!(shortage, Shortage::Raw | Shortage::Workers) {
            // `OptimizeIndustry(false)` for materials; for workers C++
            // first tries to turn HABITAT on (`settle_workers` above), then
            // stops the construction.
            if let Some(id) = pick_factory_to_pause(state, &units, &paused, selected, proposal) {
                pause_factory(
                    state,
                    &mut paused,
                    &mut adjustments,
                    &mut totals,
                    team,
                    complex,
                    id,
                    shortage,
                );
                continue;
            }
        }

        // Only `COMMTWR` spends gold (`Cargo_GetGoldConsumptionRate`); on
        // its deficit C++ switches off the tower, not RESEARCH.
        if shortage == Shortage::Gold {
            let candidate = units.iter().copied().find(|id| {
                state.unit(*id).is_some_and(|unit| {
                    unit.unit_type == UnitType::GoldRefinery && is_active_switchable_consumer(unit)
                })
            });

            if let Some(id) = candidate {
                let _ = state.set_order(id, UnitOrder::PowerOff, UnitOrderState::Init);
                adjustments.push(Adjustment::PowerOff {
                    unit: id,
                    shortage: Shortage::Gold,
                });
                totals = complex_totals(state, team, complex);
                continue;
            }
        }

        break;
    }

    // `Access_UpdateResourcesTotal` at the end of optimization.
    update_resources_total(state, team, complex);

    let unresolved = totals.has_deficit();
    let message = if show_messages {
        compose_message(state, &adjustments, selected.or(proposal))
    } else {
        None
    };

    let powered_on = adjustments
        .iter()
        .filter_map(|adjustment| match adjustment {
            Adjustment::PowerOn { unit, .. } => Some(*unit),
            _ => None,
        })
        .collect();

    let powered_off = adjustments
        .iter()
        .filter_map(|adjustment| match adjustment {
            Adjustment::PowerOff { unit, .. } => Some(*unit),
            _ => None,
        })
        .collect();

    IndustryOutcome {
        totals,
        paused,
        powered_off,
        powered_on,
        message,
        unresolved,
    }
}

/// `ValidateIndustry`/`OptimizeIndustry` (`production_manager.cpp:677-727`):
/// which factory under construction to stop. The selected/proposed factory is first.
pub(crate) fn pick_factory_to_pause(
    state: &GameState,
    units: &[UnitId],
    paused: &[(UnitId, Shortage)],
    selected: Option<UnitId>,
    proposal: Option<UnitId>,
) -> Option<UnitId> {
    let is_paused = |id: UnitId| paused.iter().any(|(unit, _)| *unit == id);
    let candidate = |id: UnitId| {
        state
            .unit(id)
            .is_some_and(|unit| is_building_factory(unit) && !is_paused(id))
    };

    if let Some(id) = proposal.filter(|id| candidate(*id)) {
        return Some(id);
    }

    if let Some(id) = selected.filter(|id| candidate(*id)) {
        return Some(id);
    }

    units.iter().copied().find(|id| candidate(*id))
}

/// `ValidateIndustry` → construction pause: the `build_paused` flag, an event and
/// balance recomputation (pause consumption is excluded by `cargo_get_net_production`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn pause_factory(
    state: &mut GameState,
    paused: &mut Vec<(UnitId, Shortage)>,
    adjustments: &mut Vec<Adjustment>,
    totals: &mut EnergyTotals,
    team: TeamId,
    complex: ComplexId,
    id: UnitId,
    shortage: Shortage,
) {
    if let Some(target) = state.unit_mut(id) {
        target.build_paused = true;
    }

    paused.push((id, shortage));
    adjustments.push(Adjustment::Paused { unit: id, shortage });
    *totals = complex_totals(state, team, complex);
}

/// `OptimizeAuxilaryIndustry` (`production_manager.cpp:776-790`): an enabled
/// `RESEARCH` → `GREENHSE` → `COMMTWR` (does not touch the mine).
pub(crate) fn pick_auxiliary_to_off(state: &GameState, units: &[UnitId]) -> Option<UnitId> {
    for unit_type in CONSUMER_OFF_ORDER {
        if let Some(id) = units.iter().copied().find(|id| {
            state.unit(*id).is_some_and(|unit| {
                unit.unit_type == unit_type && is_active_switchable_consumer(unit)
            })
        }) {
            return Some(id);
        }
    }

    None
}

/// `OptimizeMiningIndustry` (`production_manager.cpp:729-774`): the last
/// consumer the optimizer turns off.
pub(crate) fn pick_mine_to_off(state: &GameState, units: &[UnitId]) -> Option<UnitId> {
    units.iter().copied().find(|id| {
        state.unit(*id).is_some_and(|unit| {
            unit.unit_type == UnitType::MiningStation && is_active_switchable_consumer(unit)
        })
    })
}

// ---------------------------------------------------------------------------
// Message
// ---------------------------------------------------------------------------

/// `ComposeIndustryMessage`/`ComposeResourceMessage`
/// (`production_manager.cpp:308-330/465-479`): «Cannot turn X on, Y needed.»,
/// "More Y needed, X turned off./on.", the "Adjustments made:" prefix — only
/// if the first action concerns a unit **other than** the selected one.
pub(crate) fn compose_message(
    state: &GameState,
    adjustments: &[Adjustment],
    selected: Option<UnitId>,
) -> Option<String> {
    if adjustments.is_empty() {
        return None;
    }

    let mut lines: Vec<String> = Vec::new();

    for (index, adjustment) in adjustments.iter().enumerate() {
        let (unit, shortage, turned_on, cannot_turn_on) = match adjustment {
            Adjustment::Paused { unit, shortage } => (*unit, *shortage, false, false),
            Adjustment::PowerOff { unit, shortage } => (*unit, *shortage, false, false),
            Adjustment::PowerOn { unit, shortage } => (*unit, *shortage, true, false),
            Adjustment::CannotTurnOn { unit, shortage } => (*unit, *shortage, false, true),
        };

        let Some(unit_info) = state.unit(unit) else {
            continue;
        };
        let name = industry_unit_name(unit_info.unit_type);
        let is_selected = Some(unit) == selected;

        // C++ `PowerOn` writes the string to the buffer directly, without the prefix
        // «Adjustments made:» (`production_manager.cpp:341-342`).
        if index == 0 && !is_selected && !cannot_turn_on {
            lines.push("Adjustments made:".to_string());
        }

        if is_selected || cannot_turn_on {
            if turned_on {
                // `_(cfb8)`/`_(5fd6)`: "Cannot turn %s off, other buildings need %s."
                // — the selected producer/HABITAT is switched on because the complex
                // consumes its power (workers), not because it is itself short.
                lines.push(format!(
                    "Cannot turn {name} off, other buildings need {}.",
                    shortage.material()
                ));
            } else {
                lines.push(format!(
                    "Cannot turn {name} on, {} needed.",
                    shortage.material()
                ));
            }
        } else if turned_on {
            lines.push(format!(
                "More {} needed, {name} turned on.",
                shortage.material()
            ));
        } else {
            lines.push(format!(
                "More {} needed, {name} turned off.",
                shortage.material()
            ));
        }
    }

    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}
