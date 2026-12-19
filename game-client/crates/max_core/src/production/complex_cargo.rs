//! Complex raw-material profit — the basis of the owner's construction acceleration.
//! Split from `construction_site` under HR-2.2.

use super::*;

/// Net raw material production per turn of a complex: the sum of
/// `Cargo_GetNetProduction(...).raw` over its stationary members.
///
/// This is the "complex material profit" of the owner's construction
/// acceleration (`docs/analysis/construction-acceleration.md` §3.2). The sum
/// uses [`crate::victory::cargo_get_net_production_for_total`], so a powered
/// mine adds its raw yield (`raw_mining × difficulty / 4`) and a factory under
/// construction does not subtract raw twice — the port charges that turn in
/// [`crate::production::ProductionManager`] (see the function's caveat).
pub(crate) fn complex_raw_profit(
    state: &GameState,
    team: TeamId,
    complex: crate::team::ComplexId,
) -> i32 {
    let mut profit = 0;

    for id in state.unit_list(UnitListKind::Stationary).to_vec() {
        let Some(unit) = state.unit(id) else {
            continue;
        };

        if unit.team != team || unit.complex != Some(complex) {
            continue;
        }

        profit += crate::victory::cargo_get_net_production_for_total(state, unit, false).raw;
    }

    profit
}
