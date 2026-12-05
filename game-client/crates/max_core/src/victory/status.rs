//! Generic win/loss status predicates.
//! Split from `victory` under HR-2.2; behaviour-neutral.

use super::*;

/// Mission script base: `if alive then <alive_state> else LOST`.
pub(crate) fn survival_status(
    state: &GameState,
    team: TeamId,
    alive_state: WinLossState,
) -> WinLossState {
    let alive = has_attack_power(state, team, UnitClass::MobileLandSea)
        || has_attack_power(state, team, UnitClass::MobileAir)
        || has_attack_power(state, team, UnitClass::Stationary)
        || has_production_infrastructure(state, team)
        || has_construction_infrastructure(state, team);

    if alive {
        alive_state
    } else {
        WinLossState::Lost
    }
}

/// The default script — `SC_L0002` (`LoadDefaultWinLossConditions`):
///
/// ```lua
/// if max_has_attack_power(a,MOBILE_LAND_SEA) or max_has_attack_power(a,MOBILE_AIR)
///    or max_has_attack_power(a,STATIONARY) or max_has_production_infrastructure(a)
///    or max_has_construction_infrastructure(a)
/// then b=GENERIC else b=LOST end; return b
/// ```
///
/// `GENERIC` means: the generic rules apply from now on
/// ([`check_end_game_conditions`]); `LOST` — the team is out of the game.
pub(crate) fn default_win_loss_conditions(state: &GameState, team: TeamId) -> WinLossState {
    survival_status(state, team, WinLossState::Generic)
}

/// `MAX_REGISTRY.TeamTurnValue` — `GameManager_TurnCounter`
/// (`maxregistryhandler.cpp:66`).
pub(crate) fn team_turn_value(state: &GameState) -> i64 {
    i64::from(state.turn_counter)
}

/// `MAX_REGISTRY.TeamTurnVictoryLimit` (`maxregistryhandler.cpp:59`):
/// `victory_limit` for `VICTORY_TYPE_DURATION`, otherwise `-1`.
pub(crate) fn team_turn_victory_limit(state: &GameState) -> i64 {
    if state.victory_type == VictoryType::Duration {
        i64::from(state.victory_limit)
    } else {
        -1
    }
}
