//! Power producers and workers: planning, fuel settlement and orders.
//! Split from `power` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Power producers
// ---------------------------------------------------------------------------

/// How much power and fuel an enabled producer gives/consumes — its contribution is
/// subtracted from `totals` to obtain the base "all producers off".
pub(crate) fn without_producers(
    state: &GameState,
    units: &[UnitId],
    totals: EnergyTotals,
) -> EnergyTotals {
    let mut baseline = totals;

    for id in units {
        let Some(unit) = state.unit(*id) else {
            continue;
        };

        if unit.orders == UnitOrder::PowerOn && is_power_producer(unit.unit_type) {
            baseline.power -= producer_power(unit.unit_type);
            baseline.fuel += producer_fuel(unit.unit_type);
        }
    }

    baseline
}

/// Bound of the `OptimizePowerProduction` → `OptimizeCargoProduction` re-planning
/// rounds (`production_manager.cpp:830-861`). Every successful round allocates a
/// finite number of free mining units, so the loop converges much earlier; the
/// bound keeps the optimizer deterministic on a pathological fixture.
pub(crate) const POWER_REDISTRIBUTION_ROUNDS: usize = 4;

/// Port of `OptimizePowerProduction`/`OptimizePowerConsumption`
/// (`production_manager.cpp:481-562`, `production_manager.cpp:830-901`): choose
/// how many `POWERSTN`/`POWGEN` should run, redistribute mining for their fuel,
/// and apply the orders.
///
/// C++ first computes the target `power_station_active`/`power_generator_active`
/// with formulas involving `count` (ported by [`plan_power_production`]), then
/// `UpdateUnitPowerConsumption` adjusts the orders. The demand and the fuel
/// budget come from [`complex_totals`], which is the C++ `total`:
/// `Cargo_GetInventory` (the **storage reserve**) plus `Cargo_GetNetProduction`
/// (the complex's **current per-turn production**). Availability is therefore
/// "reserve + production", not production alone — a producer that can be fed
/// from a storage building is switched on even when its own mining cannot cover
/// the rate.
///
/// # Automatic fuel redistribution
///
/// `ProductionManager_OptimizeProduction` calls `CheckPowerNeed(0)` in every
/// iteration of its debt loop (`production_manager.cpp:847-849`), and
/// `CheckPowerNeed` runs `OptimizeCargoProduction(CARGO_FUEL, -total.fuel, false)`
/// when the planned producers overdraw the complex fuel
/// (`production_manager.cpp:642-664`). The same call is repeated in the debt loop
/// itself (`production_manager.cpp:855-857`). It converts raw and gold mining of
/// the complex into fuel mining *before* the optimizer gives up on the
/// switched-off power source and starts shutting the industry down. The port
/// does the same: the fuel for the planned producers is allocated here, and only
/// when the complex cannot reallocate it (no fuel in the mine cells, no free
/// mining units) are the producers cut back and a mine switched off.
pub(crate) fn settle_producers(
    state: &mut GameState,
    team: TeamId,
    complex: ComplexId,
    units: &[UnitId],
    totals: EnergyTotals,
    adjustments: &mut Vec<Adjustment>,
) -> EnergyTotals {
    let stations: Vec<UnitId> = units
        .iter()
        .copied()
        .filter(|id| {
            state
                .unit(*id)
                .is_some_and(|unit| unit.unit_type == UnitType::PowerStation)
        })
        .collect();
    let generators: Vec<UnitId> = units
        .iter()
        .copied()
        .filter(|id| {
            state
                .unit(*id)
                .is_some_and(|unit| unit.unit_type == UnitType::PowerGenerator)
        })
        .collect();

    let mut totals = totals;
    let mut stations_on = 0usize;
    let mut generators_on = 0usize;
    let mut demand = 0i32;
    let mut fuel_budget = 0i32;
    let mut cost = 0i32;
    let mut redistributed = false;

    // The demand is computed with all producers off (`without_producers`), so a
    // producer that is currently switched off is considered for re-enabling.
    // C++ re-plans after every successful fuel reallocation; the free mining
    // units of the complex are finite, so one round is normally enough — the
    // bound only guards against a pathological fixture.
    for _round in 0..=POWER_REDISTRIBUTION_ROUNDS {
        let baseline = without_producers(state, units, totals);

        demand = (-baseline.power).max(0);

        (stations_on, generators_on) =
            plan_power_production(demand, stations.len(), generators.len());

        fuel_budget = baseline.fuel.max(0);
        cost = stations_on as i32 * 6 + generators_on as i32 * 2;

        if cost <= fuel_budget || demand == 0 {
            break;
        }

        // `OptimizeCargoProduction(CARGO_FUEL, -total.fuel, false)` — raw/gold
        // mining of the complex is converted into the fuel the plan needs.
        let added = crate::alloc::optimize_cargo_production(
            state,
            team,
            complex,
            MiningKind::Fuel,
            cost - fuel_budget,
            false,
        );

        if added == 0 {
            break;
        }

        totals = complex_totals(state, team, complex);
        redistributed = true;
    }

    if redistributed {
        // The plan above may belong to the pre-conversion balance when the loop
        // exhausted its rounds right after a successful reallocation; C++
        // re-runs `OptimizePowerProduction` on the new totals
        // (`CheckPowerNeed`, `production_manager.cpp:642-664`).
        let baseline = without_producers(state, units, totals);

        demand = (-baseline.power).max(0);
        (stations_on, generators_on) =
            plan_power_production(demand, stations.len(), generators.len());
        fuel_budget = baseline.fuel.max(0);
        cost = stations_on as i32 * 6 + generators_on as i32 * 2;
    }

    // Fuel: an enabled producer must not drive the balance negative
    // (`CheckPowerNeed`, `production_manager.cpp:642-664`). Stations are cheaper in
    // fuel per unit of power, so generators are cut first.
    while cost > fuel_budget && generators_on > 0 {
        generators_on -= 1;
        cost -= 2;
    }

    while cost > fuel_budget && stations_on > 0 {
        stations_on -= 1;
        cost -= 6;
    }

    // `SatisfyPowerDemand` → `PowerOn` (`production_manager.cpp:332-364`):
    // if a producer is needed but there is no fuel for it — the message
    // "Cannot turn X on, fuel needed.", the order does not change.
    let produced = stations_on as i32 * 6 + generators_on as i32;
    if produced < demand {
        let candidate = generators
            .get(generators_on)
            .copied()
            .or_else(|| stations.get(stations_on).copied());

        if let Some(unit) = candidate {
            adjustments.push(Adjustment::CannotTurnOn {
                unit,
                shortage: Shortage::Fuel,
            });
        }
    }

    for (index, id) in stations.iter().enumerate() {
        let want = index < stations_on;
        set_producer_order(state, *id, want, adjustments);
    }

    for (index, id) in generators.iter().enumerate() {
        let want = index < generators_on;
        set_producer_order(state, *id, want, adjustments);
    }

    // Recompute after order changes: the C++ formulas also adjust `total`.
    complex_totals(state, team, complex)
}

/// Turns a producer on/off (`UpdateUnitPowerConsumption`,
/// `production_manager.cpp:164-186`).
pub(crate) fn set_producer_order(
    state: &mut GameState,
    id: UnitId,
    want_on: bool,
    adjustments: &mut Vec<Adjustment>,
) {
    let Some(unit) = state.unit(id) else {
        return;
    };

    if unit.orders == UnitOrder::Disable {
        return;
    }

    let is_on = unit.orders == UnitOrder::PowerOn;

    if want_on == is_on {
        return;
    }

    if want_on {
        // `GameState::set_order` returns `delete_path`, not success —
        // the order is always applied (C++ `UnitsManager_SetNewOrder`).
        let _ = state.set_order(id, UnitOrder::PowerOn, UnitOrderState::Init);
        adjustments.push(Adjustment::PowerOn {
            unit: id,
            shortage: Shortage::Power,
        });
    } else {
        let _ = state.set_order(id, UnitOrder::PowerOff, UnitOrderState::Init);
        // `ComposeIndustryMessage(unit, _(cdcc), _(b9d9), _(acbe))` — the material
        // of a switched-off producer is **fuel** (`production_manager.cpp:164-186`,
        // `acbe` = "fuel"): the plan could not pay for its fuel rate.
        adjustments.push(Adjustment::PowerOff {
            unit: id,
            shortage: Shortage::Fuel,
        });
    }
}

// ---------------------------------------------------------------------------
// Workers
// ---------------------------------------------------------------------------

/// `Delivery`: `UpdateUnitLifeConsumption` (`production_manager.cpp:366-380`) —
/// on a worker shortage, turn on `HABITAT` (gives +3).
pub(crate) fn settle_workers(
    state: &mut GameState,
    team: TeamId,
    complex: ComplexId,
    units: &[UnitId],
    totals: EnergyTotals,
    adjustments: &mut Vec<Adjustment>,
) -> EnergyTotals {
    if totals.life >= 0 {
        return totals;
    }

    let mut life = totals.life;

    for id in units {
        let Some(unit) = state.unit(*id) else {
            continue;
        };

        if unit.unit_type != UnitType::Habitat
            || unit.orders == UnitOrder::PowerOn
            || unit.orders == UnitOrder::Disable
        {
            continue;
        }

        let _ = state.set_order(*id, UnitOrder::PowerOn, UnitOrderState::Init);
        adjustments.push(Adjustment::PowerOn {
            unit: *id,
            shortage: Shortage::Workers,
        });
        // `Cargo_GetLifeConsumptionRate(HABITAT) = -3`, i.e. +3 workers.
        life += 3;

        if life >= 0 {
            break;
        }
    }

    complex_totals(state, team, complex)
}
