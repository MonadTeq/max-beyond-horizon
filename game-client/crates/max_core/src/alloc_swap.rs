//! Automatic mining reallocation — `ProductionManager::OptimizeCargoProduction`
//! and `SwapProduction` (`production_manager.cpp:220-306, 564-640`).
//!
//! Split from [`crate::alloc`] under HR-2.2; the allocator primitives
//! ([`crate::alloc::optimize`], [`crate::alloc::reduce_production`],
//! [`crate::alloc::get_cargo_mining`]) stay there.
//!
//! # Oracle: two conversion mechanisms, two orders
//!
//! `OptimizeCargoProduction(type, amount, mode)` (`production_manager.cpp:564-640`)
//! first grows `type` on the free mining units of the complex
//! (`AllocMenu_Optimize`, `:591-599`). When the request is still not satisfied,
//! it sacrifices the other resources in the `SwapProduction` order
//! (`:603-611`): **gold first**, then **raw**, then fuel. The DOS binary
//! confirms that order — `fcn.00040d25` issues `mov ebx, 0x40` / `0x80` / `0x20`
//! before the three `call 0x40b47` sites (`docs/analysis/
//! energy-reallocation-oracle.md`, "RE confirmation"). The low-level
//! `Allocator::Optimize` loop keeps its own raw → fuel → gold order
//! (`allocmenu.cpp:507-509`): that is the free-capacity step, not the sacrifice
//! priority, so [`crate::alloc::optimize_masked`] is not touched.
//!
//! Every swap runs the C++ sequence `FreeUpProductionCapacity` →
//! `AllocMenu_Optimize(target)` → restore the unsupplied remainder. Reducing
//! the source **before** growing the target is what creates the free mining
//! units the target needs: on a saturated mine the collapsed low-level
//! conversion cannot relocate the source and therefore converts nothing.

use crate::alloc::{get_cargo_mining, optimize, reduce_production, total_mining, MiningKind};
use crate::game::GameState;
use crate::team::{Cargo, ComplexId, TeamId};

/// Value of `kind` in a [`Cargo`] (the `Cargo::Get(type)` helper).
#[inline]
fn cargo_value(cargo: Cargo, kind: MiningKind) -> i32 {
    match kind {
        MiningKind::Raw => cargo.raw,
        MiningKind::Fuel => cargo.fuel,
        MiningKind::Gold => cargo.gold,
    }
}

/// `FreeUpProductionCapacity(type, amount)` (`production_manager.cpp:220-245`):
/// disable up to `amount` units of `kind` mining in the complex and return the
/// number actually freed.
///
/// C++ clamps the request by `net_production.Get(type)` (the complex's mining
/// output) and by `total.Get(type)`; the stock never constrains a non-negative
/// mining count, so the port clamps by [`total_mining`] only.
fn free_up_production_capacity(
    state: &mut GameState,
    team: TeamId,
    complex: ComplexId,
    kind: MiningKind,
    amount: i32,
) -> i32 {
    let amount = amount.min(total_mining(state, team, complex, kind)).max(0);

    if amount > 0 {
        reduce_production(state, team, complex, kind, amount);
    }

    amount
}

/// `SwapProduction(type_to_increase, type_to_reduce, amount)`
/// (`production_manager.cpp:247-306`): reduce `source` mining by up to
/// `amount`, grow `target` by the freed units and return how many units were
/// actually supplied.
///
/// C++ clamps the request by the target headroom
/// (`production_capacity[target] - net_production[target]`) and by the source
/// production (`net_production[source]`), frees the source with
/// `FreeUpProductionCapacity`, then calls
/// `AllocMenu_Optimize(complex, target, amount, target)`. The part the target
/// cannot take is returned to the source with the inverse
/// `AllocMenu_Optimize(complex, source, remainder, source)`.
pub(crate) fn swap_production(
    state: &mut GameState,
    team: TeamId,
    complex: ComplexId,
    target: MiningKind,
    source: MiningKind,
    amount: i32,
) -> i32 {
    if target == source || amount <= 0 {
        return 0;
    }

    let (mining, capacity) = get_cargo_mining(state, team, complex);
    let headroom = (cargo_value(capacity, target) - cargo_value(mining, target)).max(0);
    let amount = amount.min(headroom);

    if amount <= 0 {
        return 0;
    }

    let freed = free_up_production_capacity(state, team, complex, source, amount);

    if freed == 0 {
        return 0;
    }

    let supplied = optimize(state, team, complex, target, freed);

    if supplied < freed {
        // `production_manager.cpp:288-293`: the target could not take every
        // freed unit — put the remainder back into the source.
        let _ = optimize(state, team, complex, source, freed - supplied);
    }

    supplied
}

/// `ProductionManager::OptimizeCargoProduction(type, amount, mode)`
/// (`production_manager.cpp:564-640`) — the automatic redistribution of mining
/// that the end-of-turn optimizer runs when a resource balance is negative.
///
/// 1. the free-capacity step (`:591-599`) — [`optimize`], whose low-level
///    conversion order is raw → fuel → gold;
/// 2. `SwapProduction(type, CARGO_GOLD, amount)` (`:603`) — gold is the first
///    resource sacrificed;
/// 3. `SwapProduction(type, CARGO_MATERIALS, amount)` (`:607`) — raw second;
/// 4. `SwapProduction(type, CARGO_FUEL, amount)` (`:611`) — fuel third (a no-op
///    for a fuel target).
///
/// When the request still cannot be met in `mode == false`, the whole partial
/// reallocation is rolled back (`:617-633`): the units added to `type` are
/// removed and the reduced sources are restored, and the function returns 0.
/// `amount <= 0` returns 1 like C++ (`result = 1`).
pub(crate) fn optimize_cargo_production(
    state: &mut GameState,
    team: TeamId,
    complex: ComplexId,
    kind: MiningKind,
    amount: i32,
    mode: bool,
) -> i32 {
    if amount <= 0 {
        return 1;
    }

    // `production_manager.cpp:591-599`: free mining units first, with the
    // low-level raw → fuel → gold conversion of `AllocMenu_Optimize`.
    let free = optimize(state, team, complex, kind, amount);
    let mut remaining = amount - free;

    let mut reduced_gold = 0;
    let mut reduced_raw = 0;
    let mut reduced_fuel = 0;

    if remaining > 0 {
        reduced_gold = swap_production(state, team, complex, kind, MiningKind::Gold, remaining);
        remaining -= reduced_gold;
    }

    if remaining > 0 {
        reduced_raw = swap_production(state, team, complex, kind, MiningKind::Raw, remaining);
        remaining -= reduced_raw;
    }

    if remaining > 0 {
        reduced_fuel = swap_production(state, team, complex, kind, MiningKind::Fuel, remaining);
        remaining -= reduced_fuel;
    }

    let added = free + reduced_gold + reduced_raw + reduced_fuel;

    if added == 0 || (remaining != 0 && !mode) {
        // `production_manager.cpp:617-633` — "all or nothing" on a partial
        // reallocation in `mode == false`.
        reduce_production(state, team, complex, kind, added);
        let _ = optimize(state, team, complex, MiningKind::Gold, reduced_gold);
        let _ = optimize(state, team, complex, MiningKind::Raw, reduced_raw);
        let _ = optimize(state, team, complex, MiningKind::Fuel, reduced_fuel);
        return 0;
    }

    added
}
