//! Capture/disable chance bar: the stealth probability preview under the cursor.
//!
//! Split from `cursor` under HR-2.2; the bar geometry itself lives in
//! [`super::attack`], shared with the attack-power preview.

use super::*;

/// The capture/disable chance under the cursor —
/// `GameManager_IsValidStealTarget` (`game_manager.cpp:6125-6126`) and
/// `GameManager_IsValidDisableTarget` (`:6141-6142`).
///
/// Both call `UnitsManager_GetStealthChancePercentage(selected, target, order)`
/// with the `Access_GetAttackTarget` unit under the pointer and pass the value to
/// `Cursor_DrawStealthActionChanceCursor` (`cursor.cpp:533-552`). The capture
/// cursor is the quarter chance (`ORDER_AWAIT_STEAL_UNIT`), the disable cursor the
/// full one; both are already capped at 90 by the simulation helper.
///
/// `mode` — the oracle cursor (`CURSOR_STEAL`/`CURSOR_DISABLE`). `None` — not a
/// stealth cursor, no selected unit or no target under the pointer.
pub fn stealth_chance_under_cursor<D: max_core::universe::Dispatcher>(
    app: &crate::App<D>,
    grid: Point,
    mode: CursorId,
) -> Option<u32> {
    let order = match mode {
        CursorId::Steal => UnitOrder::AwaitStealUnit,
        CursorId::Disable => UnitOrder::AwaitDisableUnit,
        _ => return None,
    };

    let state = app.state_ref();
    let selected = state.unit(app.hud().selected?)?;
    let target = state.unit(state.get_attack_target(selected, grid, false)?)?;
    let chance = state.stealth_chance_percentage(selected, target, order);

    Some(u32::try_from(chance.max(0)).unwrap_or(u32::MAX))
}
