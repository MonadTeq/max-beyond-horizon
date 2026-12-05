//! Total worth of a team's assets.
//! Split from `victory` under HR-2.2; behaviour-neutral.

use super::*;

/// `WinLoss_GetWorthOfAssets` (`winloss.cpp:33`) — the total worth of the team's
/// units in one list.
pub(crate) fn get_worth_of_assets(state: &GameState, team: TeamId, kind: UnitListKind) -> i32 {
    let mut sum = 0i32;

    for &id in state.unit_list(kind) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team {
            sum += get_normal_rate_build_cost(unit);
        }
    }

    sum
}

/// `WinLoss_GetTotalWorthOfAssets` (`winloss.cpp:47`): mobile ground/naval
/// + air + stationary (ground cover is not included).
pub(crate) fn get_total_worth_of_assets(state: &GameState, team: TeamId) -> i32 {
    get_worth_of_assets(state, team, UnitListKind::MobileLandSea)
        + get_worth_of_assets(state, team, UnitListKind::MobileAir)
        + get_worth_of_assets(state, team, UnitListKind::Stationary)
}
