//! Map actions: enemy selection, stealth, status and right clicks.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

/// Selects a **visible** enemy unit for inspection — C++
/// `GameManager_UnitSelectOther` (`game_manager.cpp:6229-6244`).
///
/// `GameManager_MenuUnitSelect` (`:7141`) → `GameManager_UpdateInfoDisplay`
/// (`:7667`) then draws the enemy's portrait and its four statistic rows; the
/// C++ gates the rows by team itself (ammo/cargo are hidden for a foreign unit,
/// `:7688-7720`). The visibility check is C++'s: `Access_GetEnemyUnit` requires
/// `IsVisibleToTeam`, and `UnitSelectOther` re-checks it before selecting.
/// The unit command menu does not open for a foreign unit
/// (`GameManager_InitPopupButtons` is reached only for the player team,
/// `:6253-6258`; the port also rejects it in [`crate::App::open_unit_menu`]).
pub(crate) fn session_select_enemy<D: Dispatcher>(
    app: &mut App<D>,
    id: max_core::unit::UnitId,
    label: &str,
) -> Transition
where
    App<D>: SessionLocal,
{
    let team = app.player_team();
    let visible = app
        .state_ref()
        .unit(id)
        .is_some_and(|unit| unit.is_visible_to_team(team));

    if !visible {
        // C++ cannot even see such a unit under the cursor (`Access_GetEnemyUnit`
        // filters by `IsVisibleToTeam`), so the click is not a selection.
        app.hud_mut().push_log("Enemy unit — not visible");
        return Transition::None;
    }

    app.close_unit_menu();
    session_focus_unit(app, id);
    app.hud_mut().preview = None;
    app.hud_mut().clear_hint();
    app.hud_mut().push_log(format!("Selected {label}"));

    // `GameManager_UnitSelectOther` (`game_manager.cpp:6758-6764`): with LOCK on, a
    // selected enemy is re-inserted at the end of `GameManager_LockedUnits`, so its
    // SCAN/RANGE radii stay on the map. C++ removes an already listed unit first.
    if app.hud().panels.lock {
        app.hud_mut().locked_units.retain(|unit| *unit != id);
        app.hud_mut().locked_units.push(id);
    }

    Transition::None
}

/// The steal/disable cursor over the map cell `grid` — `GameManager_GetWindowCursor`
/// (`game_manager.cpp:4215-4564`) through the military block (`:4366-4382`) and
/// `GameManager_GetMilitaryCursor` (`:6150-6227`), whose commando arm
/// (`:6171-6187`) offers `CURSOR_DISABLE` first and `CURSOR_STEAL` second when
/// `unit->cursor == CURSOR_HIDDEN` (the default).
///
/// Returns the port's cursor mode (`unitmenu::CURSOR_STEAL`/`CURSOR_DISABLE`) for
/// the click handler, `None` — the oracle cursor is something else (attack,
/// inspection, move).
pub(crate) fn stealth_cursor_over<D: Dispatcher>(app: &App<D>, grid: (i16, i16)) -> Option<u8> {
    match crate::cursor::window_cursor(app, GridPoint::new(grid.0, grid.1)) {
        crate::cursor::CursorId::Disable => Some(crate::unitmenu::CURSOR_DISABLE),
        crate::cursor::CursorId::Steal => Some(crate::unitmenu::CURSOR_STEAL),
        _ => None,
    }
}

/// A click routed to `GameManager_StealUnit`/`GameManager_DisableUnit`
/// (`game_manager.cpp:6952-6958`, `:4680/4696`): the target gets
/// `ORDER_AWAIT_STEAL_UNIT`/`ORDER_AWAIT_DISABLE_UNIT` + `INIT` with `parent` and
/// the `Randomizer_Generate(101)` roll in packet 08/P3.
///
/// B2 audit — command-payload generation, not a UI write: the value is
/// consumed once by the simulation RNG stream exactly as the C++ sender
/// consumes it, and the roll itself travels in the P3 command (the
/// receiver applies `stealth_dice_roll` from the payload, it does not roll).
pub(crate) fn session_stealth_click<D: Dispatcher>(
    app: &mut App<D>,
    selected: UnitId,
    target: UnitId,
    cursor: u8,
) -> Transition
where
    App<D>: SessionLocal,
{
    let roll = app.universe.generate_rng_i32(101) as u8;

    match crate::unitmenu::stealth_mode_click(app.state_ref(), selected, target, cursor, roll) {
        Ok(Some(command)) => {
            app.hud_mut().pending.push(command);
            let label = if cursor == crate::unitmenu::CURSOR_STEAL {
                "steal"
            } else {
                "disable"
            };
            // `GameManager_StealUnit`/`DisableUnit` — target selection like KCARG0.
            app.play_sfx(Sfx::Click);
            app.hud_mut()
                .push_log(format!("{label}: действие назначено"));
            apply_session_orders(app);
            Transition::None
        }
        Ok(None) => {
            app.play_sfx(Sfx::Cancel);
            app.hud_mut().push_log("Infiltrator: цель не подходит");
            Transition::None
        }
        Err(message) => {
            app.play_sfx(Sfx::Cancel);
            app.hud_mut().push_log(message);
            Transition::None
        }
    }
}

/// `GameManager_DrawUnitStatusMessage` (`game_manager.cpp:8038`): the hint
/// above the map for the selected builder.
///
/// For a building unit (`ORDER_BUILD`) — «Currently building: X. / Turns to
/// completion: N.» (`ee24`), for a completed one (`ORDER_STATE_UNIT_READY`) —
/// «Finished building X. …» (`276c`). For other units the message window
/// is closed, like `MessageManager_ClearMessageBox` in `GameManager_UnitSelect`.
pub(crate) fn session_show_unit_status<D: Dispatcher>(app: &mut App<D>, id: max_core::unit::UnitId)
where
    App<D>: SessionLocal,
{
    let message = app
        .state_ref()
        .unit(id)
        .and_then(|unit| crate::panels::builder_status_message(app.state_ref(), unit));

    match message {
        Some(text) => app.hud_mut().set_hint(text),
        None => app.hud_mut().clear_hint(),
    }
}

/// Right button without chrome.
pub(crate) fn session_right_click<D: Dispatcher>(app: &mut App<D>, x: i32, y: i32) -> Transition
where
    App<D>: SessionLocal,
{
    let viewport = *app.viewport();

    session_map_right_click(app, &viewport, x, y)
}

/// Right button with chrome: first the panels (they give no order), then the map.
///
/// `inspect_only` — a foreign team is moving: the minimap right click is an order and
/// stays blocked, the map right click only selects/inspects.
pub(crate) fn session_chrome_right_click<D: Dispatcher>(
    app: &mut App<D>,
    x: i32,
    y: i32,
    inspect_only: bool,
) -> Transition
where
    App<D>: SessionLocal,
{
    if panels::panel_button_at(x, y).is_some() {
        return Transition::None;
    }

    // `WINDOW_MINIMAP` / `MOUSE_RELEASE_RIGHT` (`game_manager.cpp:6681-6703`):
    // the cell under the cursor comes from `GameManager_GetMinimapPosition`, and
    // a `CURSOR_UNIT_GO` gives `ORDER_MOVE` to the selected unit.
    if max_render::layout::MINIMAP.contains(x, y) {
        if inspect_only {
            return Transition::None;
        }

        return session_minimap_right_click(app, x, y);
    }

    let Some((map_x, map_y)) = panels::screen_to_map(x, y) else {
        return Transition::None;
    };
    let viewport = app.map_viewport();

    session_map_right_click(app, &viewport, map_x, map_y)
}
