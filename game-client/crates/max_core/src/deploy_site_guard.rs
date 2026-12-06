//! The landing-site guards of `GameManager_GetStartPositionMiningStation` /
//! `GameManager_GetStartingPositionPowerGenerator` (owner item 1).
//!
//! Split out of [`crate::deploy`] under HR-2.2 (that file sits at the size limit).
//!
//! The C++ mine spiral ends with `SDL_assert(GameManager_IsValidStartingPosition(
//! point.x, point.y))` (`game_manager.cpp:1828`); the generator scan returns its
//! last scanned cell without a check (`:1849-1851`). The port must never land a
//! mine or a generator on water: when the search falls through, the first valid
//! 4×4 land point around the AI's own site is used instead (`FindValidStartingPosition`,
//! `:4712`, which only returns 4×4 land).

use crate::deploy::{find_valid_starting_position, is_valid_starting_position};
use crate::enums::UnitType;
use crate::game::GameState;
use crate::geo::Point;
use crate::team::TeamId;

/// Keeps the mining-station point on valid 4×4 land — the port of the
/// `SDL_assert` at the end of the spiral (`game_manager.cpp:1828`).
pub(crate) fn ensure_valid_mining_site(state: &GameState, selected_site: Point, point: &mut Point) {
    if is_valid_starting_position(state, *point) {
        return;
    }

    tracing::warn!(
        team_position = ?selected_site,
        fallback = ?point,
        "mining-station spiral found no valid cell; using FindValidStartingPosition"
    );
    find_valid_starting_position(state, point);
}

/// Keeps the power-generator point accessible (and therefore on land: the
/// `Access_IsAccessible` surface filter) — the guard of the unchecked fallthrough
/// at `game_manager.cpp:1849-1851`.
pub(crate) fn ensure_valid_generator_site(state: &GameState, team: TeamId, point: &mut Point) {
    if crate::access::is_accessible(
        state,
        UnitType::PowerGenerator,
        team,
        *point,
        crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    ) != 0
    {
        return;
    }

    tracing::warn!(
        fallback = ?point,
        "power-generator scan found no accessible cell; using FindValidStartingPosition"
    );
    find_valid_starting_position(state, point);
}
