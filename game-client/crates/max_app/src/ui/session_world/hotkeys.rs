//! Client conveniences and hotkeys of the session map.
//!
//! Split from `session_world` under HR-2.2; behaviour-neutral.

use super::*;

/// Client conveniences of the earlier builds, tried **after** the oracle command
/// items: `B` — `BuildMenu`, `U` — `UpgradeMenu`, `R` — `ResearchMenu`,
/// `P` — pause. They act only when the selected unit has no popup item with that
/// key, so they cannot shadow `S`/`A`/digits or any other oracle hotkey.
pub(crate) fn session_client_shortcut<D: Dispatcher>(app: &mut App<D>, character: char)
where
    App<D>: SessionLocal,
{
    match character.to_ascii_lowercase() {
        'b' => {
            if app.open_build_menu() {
                app.hud_mut().mouse_position = None;
                app.hud_mut().push_log("Build menu");
            } else {
                app.hud_mut()
                    .push_log("Build: select a constructor, engineer or factory first");
            }
        }
        'u' => {
            if app.open_upgrade_menu() {
                app.hud_mut().mouse_position = None;
                app.hud_mut().push_log("Upgrade menu");
            } else {
                app.hud_mut()
                    .push_log("Upgrade: select your unit (or gold refinery) first");
            }
        }
        'r' => {
            if app.open_research_menu() {
                app.hud_mut().mouse_position = None;
                app.hud_mut().push_log("Research menu");
            } else {
                app.hud_mut().push_log(
                    "Research: select a powered Research Centre of your team (O to power)",
                );
            }
        }
        'p' if app.local_active() => {
            app.local_toggle_pause();
        }
        _ => {}
    }
}

/// End Turn: in a local match — the AI turn, in a lockstep session — a flag for the
/// game loop (`06`+`52` there), in demo — a local pass of [`App::end_turn`].
pub(crate) fn session_end_turn<D: Dispatcher>(app: &mut App<D>)
where
    App<D>: SessionLocal,
{
    if app.local_active() {
        app.local_end_turn();
    } else if app.session_channel().is_lockstep() && !app.network_foreign_turn() {
        app.hud_mut().request_end_turn();
        app.hud_mut().push_log("End Turn requested");
    } else if !app.session_channel().is_lockstep() {
        app.end_turn();
    }
}

/// `G`/`Shift+G` — the grid toggle (`GameManager_ProcessKey`,
/// `game_manager.cpp:5513-5518`): `PlaySfx(IGRID0)` then
/// `GameManager_MenuClickGridButton(!GameManager_DisplayButtonGrid)`. The port keeps
/// the toggle in the panel state, the same one the `GRID_OFF/ON` button flips.
pub(crate) fn session_toggle_grid<D: Dispatcher>(app: &mut App<D>) -> Transition
where
    App<D>: SessionLocal,
{
    app.play_sfx(Sfx::Grid);
    let enabled = app.hud_mut().panels.toggle(PanelButton::Grid);

    app.hud_mut()
        .push_log(format!("Grid: {}", if enabled { "on" } else { "off" }));

    Transition::None
}

/// `F`/`Shift+F` — Find (`GameManager_ProcessKey`, `game_manager.cpp:5507-5511`):
/// `GameManager_MenuClickFindButton` (`:3876-3889`). A selected unit is centred on
/// the map; without a selection the next own unit is selected
/// (`GameManager_SelectNextUnit(1)`), which also centres it when it lies outside the
/// map window (`:1557-1559`).
pub(crate) fn session_find<D: Dispatcher>(app: &mut App<D>) -> Transition
where
    App<D>: SessionLocal,
{
    // `GameManager_MenuClickFindButton` has no `MBUTT0`; the click is silent.
    match app.hud().selected {
        Some(id) => {
            if let Some(grid) = app.state_ref().unit(id).map(|unit| unit.grid) {
                app.viewport_mut().center_on_grid(grid.x, grid.y);
                app.hud_mut().push_log("Center on selected unit");
            }
        }
        None => {
            if app.select_next_unit().is_some() {
                app.hud_mut().push_log("Find: next unit");
            }
        }
    }

    Transition::None
}

/// `F1` — focus the last noticed enemy (`GameManager_ProcessKey`,
/// `game_manager.cpp:5574-5590`).
///
/// The oracle centres the map on `GameManager_SpottedEnemyPosition`, then — if
/// `GameManager_UnknownUnit3` is still visible to the player team — clears the
/// message box and selects it (`GameManager_MenuUnitSelect`); otherwise it shows
/// `_(10eb)` "Tagged unit out of range." (`MESSAGE_BOX_INFO`). The position is
/// kept after the unit is gone, so F1 still jumps to the last known cell.
///
/// `GameManager_ManagePlayerAction` (`:3562-3566`) finalizes a pending
/// build-site selection first: the port cancels it through the same command the
/// RMB/Esc path uses.
pub(crate) fn session_focus_spotted_enemy<D: Dispatcher>(app: &mut App<D>) -> Transition
where
    App<D>: SessionLocal,
{
    let Some(spotted) = app.hud().spotted else {
        return Transition::None;
    };

    if app.build_site().is_some() {
        if let Some(line) = app.cancel_build_site(app.session_channel()) {
            app.hud_mut().push_log(line);
        }
    }

    app.viewport_mut()
        .center_on_grid(spotted.grid.x, spotted.grid.y);

    // `GameManager_UnknownUnit3->IsVisibleToTeam(GameManager_PlayerTeam)`.
    let team = app.player_team();
    let visible = spotted
        .unit
        .and_then(|id| app.state_ref().unit(id))
        .filter(|unit| unit.is_visible_to_team(team))
        .map(|unit| (unit.id, unit_label(unit).to_string()));

    match visible {
        Some((unit, label)) => session_select_enemy(app, unit, &label),
        None => {
            // `MessageManager_DrawMessage(_(10eb), MESSAGE_BOX_INFO, MESSAGE_BOX_MODELESS)`.
            app.hud_mut().clear_hint();
            app.hud_mut()
                .set_notice("Tagged unit out of range.", crate::hud::NoticeKind::Hint);
            Transition::None
        }
    }
}
