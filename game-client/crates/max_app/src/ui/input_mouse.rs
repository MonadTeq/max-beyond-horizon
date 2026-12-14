//! Mouse input of the session: clicks, panel buttons, zoom and selection.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

// The `input_mouse` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::input_mouse::*` paths are unchanged.
mod input_panel;

// Re-exports of the moved items keep the crate paths unchanged.
pub(crate) use self::input_panel::session_panel_button;

/// Left button press without chrome: procedural HUD buttons → minimap → map.
///
/// The HUD buttons are GNW controls: their action runs on the release over the
/// pressed one, the press only arms the picture. The minimap centers the camera on
/// both the press and the release (`game_manager.cpp:6685`), and a press on the map
/// only arms the rectangle selection ([`session_map_left_press`]) — the map action
/// is a release in the press cell ([`session_multi_select_release`]).
pub(crate) fn session_left_click<D: Dispatcher>(
    app: &mut App<D>,
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    double_click: bool,
) -> Transition
where
    App<D>: SessionLocal,
{
    if hud::hud_button_at(width, height, x, y).is_some() {
        return Transition::None;
    }

    // A click on the minimap — camera centering (as in the original).
    let layout = hud::hud_layout(width, height);

    if let Some(grid) = hud::minimap_grid_at(&layout, x, y) {
        app.viewport_mut().center_on_grid(grid.x, grid.y);
        // `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, …)` → `DeinitPopupButtons`
        // (`game_manager.cpp:1769`).
        app.deinit_popup_buttons();
        return Transition::None;
    }

    let viewport = *app.viewport();
    session_map_left_press(app, &viewport, x, y, double_click);

    Transition::None
}

/// Left button with 1:1 chrome **outside** the map area: portrait → minimap →
/// frame.
///
/// The map area itself is handled by the caller (the press arms the rectangle
/// selection, the release runs the action), so the window screen coordinates are
/// converted into map area coordinates ([`panels::screen_to_map`]) only as a guard.
///
/// A foreign team's turn does not change these controls: `GameManager_ProcessInput`
/// has no active-team check for the panels, the minimap camera or the portrait.
pub(crate) fn session_chrome_left_click<D: Dispatcher>(
    app: &mut App<D>,
    x: i32,
    y: i32,
) -> Transition
where
    App<D>: SessionLocal,
{
    // The corner portrait is a `GNW` button in C++ (`Gamemanager_FlicButton`,
    // `game_manager.cpp:4088-4092`): only its top 14 px strip is the rename
    // button (`GameManager_FlicButtonRFunction`, `:3992-4023`). The strip is
    // enabled only for an own unit of a player team — [`crate::App::open_unit_rename`]
    // repeats that gate. A click below the strip toggles the FLC playback on the
    // release (`:6637-6642`), handled in the `MouseRelease` branch.
    if max_render::layout::CORNER_FLIC.contains(x, y)
        && y < max_render::layout::CORNER_FLIC.uly + crate::portrait::NAME_STRIP_HEIGHT
    {
        app.open_unit_rename();
        return Transition::None;
    }

    // Minimap: 112×112 world cells in the window (15,356). In 2x mode the click
    // is converted via `GameManager_GetMinimapPosition` (the 56×56 area around
    // the camera center), otherwise the click drifts.
    let minimap = max_render::layout::MINIMAP;

    if minimap.contains(x, y) {
        let state = app.state_ref();
        let map_width = i32::from(state.map().size.width);
        let map_height = i32::from(state.map().size.height);
        let two_x = app.hud().panels.minimap_2x;

        if let Some((grid_x, grid_y)) =
            panels::minimap_grid_at(x, y, map_width, map_height, app.viewport(), two_x)
        {
            app.viewport_mut().center_on_grid(grid_x, grid_y);
            // `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, …)` → `DeinitPopupButtons`.
            app.deinit_popup_buttons();
        }

        return Transition::None;
    }

    // A click outside the map (frame/scrolling) — not an order.
    Transition::None
}

/// Inspection click on the map during a foreign team's turn (manual-run defect 2).
///
/// Oracle: `GameManager_UpdateSelection` (`game_manager.cpp:6292-6348`) resolves a
/// foreign unit through `GameManager_UnitSelectOther` (`:6295-6298`) **before** the
/// `TEAM_TYPE_PLAYER` gate (`:6300-6302`), and an own unit still goes through
/// `GameManager_UnitSelect` (`:6339-6342`) — which opens no command menu when the
/// active team is not the player (`:6253-6258`). The right button has no active-team
/// gate at all (`:6747-6776`). Orders are never given here: unlike
/// [`session_map_left_click`] this path does not reach [`session_map_order_click`].
pub(crate) fn session_inspect_click<D: Dispatcher>(
    app: &mut App<D>,
    viewport: &Viewport,
    x: i32,
    y: i32,
) -> Transition
where
    App<D>: SessionLocal,
{
    let team = app.player_team();

    let Some(id) = hud::unit_at_screen(app.state_ref(), viewport, team, x, y) else {
        // An empty cell only closes the `MESSAGE_BOX_INFO` window
        // (`MessageManager_ClearMessageBox`, `game_manager.cpp:6714-6716`); the
        // selection is not dropped by a left click.
        app.hud_mut().clear_hint();
        return Transition::None;
    };

    let (unit_team, label, visible) = match app.state_ref().unit(id) {
        Some(unit) => (unit.team, unit_label(unit), unit.is_visible_to_team(team)),
        None => return Transition::None,
    };

    if unit_team == team {
        // `GameManager_UnitSelect` for an own unit: the selection and the status
        // window, no popup (the active team is the computer).
        app.close_unit_menu();
        app.hud_mut().preview = None;
        session_focus_unit(app, id);
        app.hud_mut().push_log(format!("Selected {label}"));
        session_show_unit_status(app, id);
        return Transition::None;
    }

    if visible {
        // `GameManager_ProcessInput` `CURSOR_UNIT_NO_GO` (`game_manager.cpp:6914-6929`):
        // with LOCK on, a left click toggles the enemy in `GameManager_LockedUnits`
        // instead of selecting it (the right button still selects).
        if app.hud().panels.lock && unit_team != team {
            if let Some(index) = app.hud().locked_units.iter().position(|unit| *unit == id) {
                app.hud_mut().locked_units.remove(index);
                app.hud_mut().push_log(format!("Unlocked {label}"));
            } else {
                app.hud_mut().locked_units.push(id);
                app.hud_mut().push_log(format!("Locked {label}"));
            }

            return Transition::None;
        }

        // `GameManager_UnitSelectOther` → `GameManager_MenuUnitSelect`: the enemy
        // statistics (the port shows them from the selection).
        return session_select_enemy(app, id, &label);
    }

    app.hud_mut().push_log("Enemy unit — not visible");
    Transition::None
}

/// Chrome zoom `+`/`−` on the release — `GameManager_ProcessInput`
/// (`game_manager.cpp:6645-6679`).
///
/// The original chrome does not register `GNW` buttons for the zoom pair: the
/// window switch applies `Gfx_ZoomLevel + 10` on `MOUSE_RELEASE_LEFT` and
/// `Gfx_ZoomLevel - 10` on the `−` one (and nothing on the press).
/// `GameManager_ZoomMainMapView` clamps the result to 4…64; the port's viewport
/// keeps [`max_render::viewport::MIN_ZOOM`]…64.
///
/// [`crate::App::zoom_to`] anchors a zoom-in step to the cell under the pointer
/// only when the pointer is over the map; a release over the pair keeps the
/// standard centre zoom (the pointer is on the panel).
pub(crate) fn session_panel_zoom_release<D: Dispatcher>(
    app: &mut App<D>,
    button: PanelButton,
) -> Transition
where
    App<D>: SessionLocal,
{
    let zoom = app.viewport().zoom();

    match button {
        PanelButton::ZoomPlus => {
            app.zoom_to((zoom + panels::ZOOM_BUTTON_STEP).min(64));
        }
        PanelButton::ZoomMinus => {
            app.zoom_to(zoom.saturating_sub(panels::ZOOM_BUTTON_STEP));
        }
        _ => {}
    }

    Transition::None
}

/// Chrome zoom **slider drag** — the value follows the pointer while LMB is held.
///
/// Oracle: `GameManager_ProcessInput`, `WINDOW_ZOOM_SLIDER_BUTTON`
/// (`game_manager.cpp:6651-6672`) converts the cursor `x` into
/// `64 − ((x − ulx − 14) · 60) / travel` on **every** frame with `MOUSE_PRESS_LEFT`,
/// clamped to the groove. The window is not a `GNW` button, so there is no `MBUTT0`
/// on the drag (unlike the panel buttons); the driver's press handler is the only
/// sound of the whole gesture.
pub(crate) fn session_panel_zoom_drag<D: Dispatcher>(app: &mut App<D>, x: i32)
where
    App<D>: SessionLocal,
{
    app.zoom_to(panels::zoom_from_slider_x(x));
}

/// Mouse wheel → map zoom — `GameManager_ProcessInput` (`game_manager.cpp:6404-6414`).
///
/// `mouse_get_wheel_delta` (`mouse.c:323`) returns the notches accumulated since
/// the previous frame times `mouse_wheel_sensitivity`
/// (`settings.cpp:109`: 3), and the oracle passes `Gfx_ZoomLevel + delta_y` to
/// `GameManager_UpdateMainMapView(MAP_VIEW_ZOOM, …)`. The clamp is
/// `GameManager_ZoomMainMapView` (`game_manager.cpp:1699-1700`): `MainmapZoomLimit…64`
/// — the port keeps its viewport range [`max_render::viewport::MIN_ZOOM`]…64.
///
/// A real zoom change closes the command popup: `GameManager_UpdateMainMapView`
/// calls `GameManager_DeinitPopupButtons` (`:1769`).
///
/// The step goes through [`crate::App::zoom_to`]: zooming in with the pointer
/// over the map also glides the camera to the centre of the cell under it (the
/// cursor-anchor section of `window-resolutions.md`); a pointer outside the map
/// keeps the standard centre zoom.
pub(crate) fn session_mouse_wheel<D: Dispatcher>(app: &mut App<D>, notches: i32) -> Transition
where
    App<D>: SessionLocal,
{
    if notches == 0 {
        return Transition::None;
    }

    let before = app.viewport().zoom();
    let target = i64::from(before) + i64::from(notches) * i64::from(panels::WHEEL_ZOOM_STEP);
    let target = target.clamp(
        i64::from(max_render::viewport::MIN_ZOOM),
        i64::from(max_render::viewport::DEFAULT_ZOOM),
    );

    app.zoom_to(target as u32);

    if app.viewport().zoom() != before {
        app.deinit_popup_buttons();
    }

    Transition::None
}

/// Zoom direction of a keyboard key: `Some(true)` — zoom in, `Some(false)` — zoom
/// out, `None` — not a zoom key.
///
/// Oracle: `GameManager_ProcessInput` (`game_manager.cpp:5489-5500`) zooms **in** on
/// `GNW_KB_KEY_KP_PLUS` (43) and `GNW_KB_KEY_EQUALS` (61), and **out** on
/// `GNW_KB_KEY_KP_MINUS` (45). The oracle's codes are the ASCII characters: the
/// punctuation keys arrive through `SDL_EVENT_TEXT_INPUT`, the keypad through the
/// key map (`input.cpp:185-200`, `:260-272`), so Shift+`=` (`+`, 43) and the plain
/// `=` (61) share the case with the numpad `+`. The port's SDL layer maps the keypad
/// pair onto the same printable characters (`sdl_window::window_key_mod`), so the
/// printable [`Key::Char`] variants are exactly the oracle's keys. `_` (Shift+`-`,
/// 95) is a different oracle code and does not zoom.
pub(crate) fn session_zoom_key(key: Key) -> Option<bool> {
    match key {
        Key::Char('+' | '=') => Some(true),
        Key::Char('-') => Some(false),
        _ => None,
    }
}

/// Keyboard map zoom — one `Gfx_ZoomLevel` step per key press
/// (`game_manager.cpp:5489-5500`).
///
/// The keys step by exactly one level ([`panels::KEY_ZOOM_STEP`]); the panel pair
/// steps by 10 (`:6647`/`:6677`) and a wheel notch by 3 (`:6412`). The clamp is
/// `GameManager_ZoomMainMapView` (`:1700`): `MainmapZoomLimit`…64 — the port keeps
/// its viewport range [`max_render::viewport::MIN_ZOOM`]…64, like the wheel and the
/// panel pair.
///
/// The step goes through [`crate::App::zoom_to`], so a zoom-in with the pointer over
/// the map inherits the cursor anchor (owner decision 2026-12-01). The oracle itself
/// only re-centers on the same map cell
/// (`GameManager_CenterMainMapView(last_center)`, `:1725-1728`); the difference is
/// presentation only (the camera is not part of the match state).
///
/// A real change closes the command popup (`GameManager_DeinitPopupButtons`,
/// `:1769`) — the oracle does it for every `MAP_VIEW_ZOOM`.
pub(crate) fn session_keyboard_zoom<D: Dispatcher>(app: &mut App<D>, zoom_in: bool) -> Transition
where
    App<D>: SessionLocal,
{
    let before = app.viewport().zoom();
    let step = panels::KEY_ZOOM_STEP;
    let target = if zoom_in {
        before.saturating_add(step)
    } else {
        before.saturating_sub(step)
    };
    let target = target.clamp(
        max_render::viewport::MIN_ZOOM,
        max_render::viewport::DEFAULT_ZOOM,
    );

    app.zoom_to(target);

    if app.viewport().zoom() != before {
        app.deinit_popup_buttons();
    }

    Transition::None
}

/// `MAX_DEBUG_INPUT=1` — trace session input to stderr (diagnostics).
///
/// Without the environment variable no branch prints anything: the output does not
/// get into a normal run or QA/golden.
pub(crate) fn debug_input() -> bool {
    std::env::var_os("MAX_DEBUG_INPUT").is_some()
}

/// Whether an LMB on an own unit must be routed to the map order instead of
/// selecting that unit (`GameManager_GetUnitActionCursor`/`GetAirUnitCursor`,
/// `game_manager.cpp:5972-6005/5937-5962`).
///
/// The accessibility check comes first, exactly as in the oracle: a cell is a move
/// target when `Access_IsAccessible(…SameClassBlocks…)` admits the selected unit,
/// whatever own unit stands there. A building, an own same-class unit and a landed
/// aircraft block; ground cover (`ROAD`/`BRIDGE`/`WTRPLTFM`), a connector (pipe),
/// rubble and a slab stay passable, so C++ reports `CURSOR_UNIT_GO` and the click
/// moves the selected unit onto that cell. An aircraft treats a `LANDPAD` the same
/// way, which is how a plane gets a landing order; the other own cells an aircraft
/// may enter — a ground/water unit or a building — are routed by
/// [`hud::air_move_over_own_unit`] after the cursor modes, because those modes have
/// priority over the air class branch (`game_manager.cpp:4442-4454`).
///
/// An own **air** unit in the clicked cell still selects (`CURSOR_FRIEND`,
/// `game_manager.cpp:5983-5984`): a hovering aircraft does not block the cell, but
/// the click targets the aircraft itself.
pub(crate) fn clicks_through_unit_to_move(
    state: max_core::universe::StateRef<'_>,
    selected: max_core::unit::UnitId,
    clicked: max_core::unit::UnitId,
    team: max_core::team::TeamId,
) -> bool {
    let (Some(selected_unit), Some(clicked_unit)) = (state.unit(selected), state.unit(clicked))
    else {
        return false;
    };

    if selected_unit.team != team || clicked_unit.team != team || selected_unit.hits == 0 {
        return false;
    }

    let ground_cover = clicked_unit.flags & max_core::enums::unit_flags::GROUND_COVER != 0;
    let is_landing_pad = clicked_unit.unit_type == max_core::enums::UnitType::LandingPad;

    if selected_unit.is_air() {
        return ground_cover || is_landing_pad;
    }

    if !(selected_unit.is_ground() || selected_unit.is_sea() || selected_unit.is_amphibious()) {
        return false;
    }

    // An own aircraft over the cell does not block a ground/sea unit, but the
    // oracle selects it (`CURSOR_FRIEND`, `game_manager.cpp:5983-5984`).
    if clicked_unit.is_air() {
        return false;
    }

    state.is_accessible(
        selected_unit.unit_type,
        team,
        clicked_unit.grid,
        max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    ) != 0
}

/// A click on the already selected unit — C++ `GameManager_ClickUnit`
/// (`game_manager.cpp:6265-6290`), the `unit1 == unit2` branch.
///
/// The command menu takes the click first: when no popup is open and
/// `GameManager_InitPopupButtons` collects at least one item, C++ returns without
/// touching the focus (`:6277-6281`). Only with the popup **already open**
/// (`popup_was_open`) does the click reach `Access_GetSelectableUnit(unit1, grid_x,
/// grid_y)` and move the focus to the next selectable unit of the cell stack,
/// cyclically (`:6283-6288`, [`hud::next_stacked_unit`]). The port's menu opens by
/// the same repeated click instead of `GameManager_UnitSelect` (a deliberate
/// divergence, `docs/analysis/visual-1to1-status.md` §18.1), so for a unit
/// with a popup the first repeated click opens the menu exactly like C++, and the
/// next one closes it (`GameManager_DeinitPopupButtons(false)`, `:6274-6276`) and
/// cycles the stack; a unit without popup items cycles immediately (the `:6279`
/// fall-through).
///
/// **QoL:** only a real double click (`double_click`, two presses at the same place
/// within 500 ms) opens the type's screen directly — `BuildMenu` for a
/// builder/factory, `RepairShopMenu` for a container/transport, `AllocMenu` for a
/// mine ([`App::open_double_click_menu`]). A plain repeated click (a slower second
/// press) keeps the oracle's command menu, so a click a second later no longer
/// activates the shortcut.
///
/// `cell` — the clicked cell: C++ looks the stack up by the mouse cell
/// (`grid_x`/`grid_y`), not by the unit's own cell, which matters for the 2×2
/// footprint of a building.
pub(crate) fn session_click_selected_unit<D: Dispatcher>(
    app: &mut App<D>,
    id: max_core::unit::UnitId,
    label: &str,
    cell: GridPoint,
    popup_was_open: bool,
    double_click: bool,
) -> Transition
where
    App<D>: SessionLocal,
{
    // `unit1->ClearUnitList(); GameManager_DrawUnitStatusMessage(unit1);` (`:6271-6272`).
    app.hud_mut().preview = None;
    session_show_unit_status(app, id);

    // QoL: only a **real** double click opens the type's screen directly
    // ([`crate::App::open_double_click_menu`]). With the command menu open the click
    // closes it first, like the oracle's item handler (`UnitsManager_Popup_OnClick_*`,
    // `units_manager.cpp:817`).
    if double_click && app.open_double_click_menu() {
        let line = if app.build_menu().is_some() {
            format!("Build menu: {label}")
        } else if app.repair_shop().is_some() {
            format!("Repair shop: {label}")
        } else {
            format!("Allocate: {label}")
        };
        app.hud_mut().push_log(line);

        return Transition::None;
    }

    if !popup_was_open && app.open_unit_menu() {
        let line = match app.unit_menu() {
            Some(menu) => format!("Unit menu: {label} ({})", menu.items.len()),
            // `Popup_InitFactories`: for a factory with a ready unit the menu does not
            // open — `PlaceNewUnit` selected the ready unit.
            None => format!("Launch {label}: click a cell next to it"),
        };
        app.hud_mut().push_log(line);

        return Transition::None;
    }

    // `unit2 = Access_GetSelectableUnit(unit1, grid_x, grid_y)` (`:6283`):
    // the next selectable unit of the clicked cell, walked cyclically. The cell
    // list order is the `MapHash` order — the top of the stack first
    // (`MapHash::AddEx` pushes a new unit to the front, `hash.cpp:170-174`).
    if let Some(next) = hud::next_stacked_unit(app.state_ref(), id, cell) {
        app.hud_mut().preview = None;
        session_focus_unit(app, next);

        let next_label = app
            .state_ref()
            .unit(next)
            .map(unit_label)
            .unwrap_or_else(|| format!("unit {next:?}"));
        app.hud_mut().push_log(format!("Selected {next_label}"));
        // `GameManager_UnitSelect` → `GameManager_DrawUnitStatusMessage`.
        session_show_unit_status(app, next);

        return Transition::None;
    }

    // No other selectable unit at the cell: C++ keeps the focus and only closes an
    // open popup (`Access_GetSelectableUnit` returns the unit itself or `nullptr`,
    // `access.cpp:1144-1147`). With the popup just closed the caller has already
    // logged that; otherwise the unit registered no popup items at all
    // (`popup_count == 0`), which is the "no commands" case.
    if !popup_was_open {
        app.hud_mut()
            .push_log(format!("Unit menu: no commands for {label}"));
    }

    Transition::None
}

/// The popup-close click on the selected unit's cell — the `MenuEvent::Close`
/// branch of the command menu (`GameManager_ClickUnit`, `game_manager.cpp:6274-
/// 6288`): the click closes the menu and then either cycles the cell stack or,
/// with a **real double click** (`double_click`), opens the type's direct screen
/// ([`crate::App::open_double_click_menu`]) instead.
pub(crate) fn session_popup_close_click<D: Dispatcher>(
    app: &mut App<D>,
    id: max_core::unit::UnitId,
    cell: GridPoint,
    double_click: bool,
) -> Transition
where
    App<D>: SessionLocal,
{
    let label = app
        .state_ref()
        .unit(id)
        .map(unit_label)
        .unwrap_or_else(|| format!("unit {id:?}"));

    session_click_selected_unit(app, id, &label, cell, true, double_click)
}

/// The map cell under a frame point of a popup click.
///
/// The command menu input receives raw frame coordinates, while
/// [`session_map_left_click`] gets map-area coordinates; with the 1:1 chrome the
/// frame is offset by [`panels::screen_to_map`] (`MAIN_MAP` at 180/18 px).
pub(crate) fn popup_click_cell<D: Dispatcher>(app: &App<D>, x: i32, y: i32) -> Option<GridPoint> {
    let (x, y) = if app.chrome_active() {
        crate::panels::screen_to_map(x, y)?
    } else {
        (x, y)
    };
    let (grid_x, grid_y) = app.map_viewport().screen_to_grid(x, y);

    (grid_x >= 0 && grid_y >= 0 && grid_x < MAP_WIDTH && grid_y < MAP_HEIGHT)
        .then(|| GridPoint::new(grid_x, grid_y))
}

/// Selects a unit and makes it the head of its group —
/// `GameManager_MenuUnitSelect` (`game_manager.cpp:7141-7149`):
///
/// ```cpp
/// if (unit->GetUnitList()) { unit->MoveToFrontInUnitList(); }
/// GameManager_SelectedUnit = unit;
/// ```
///
/// The head is the group leader (`UnitInfo::GetFirstFromUnitList`): the renderer
/// draws the full selector on it and the yellow member frame on the rest
/// (`drawmap.cpp:802-833`). Moving the head is a simulation change, so it travels
/// as a [`max_core::input::Packet57GroupSelect`] command like every other order: a
/// local match applies it at once (`apply_now`), a lockstep match queues it for the
/// session driver.
pub(crate) fn session_focus_unit<D: Dispatcher>(app: &mut App<D>, id: UnitId)
where
    App<D>: SessionLocal,
{
    app.select_unit(Some(id));

    if app.state_ref().group_member_count(id) <= 1 {
        return;
    }

    let team = app.player_team();
    app.hud_mut().preview = None;
    app.hud_mut()
        .pending
        .push(max_core::input::Command::GroupSelect(
            max_core::input::Packet57GroupSelect {
                team,
                mode: max_core::input::GroupSelectMode::SelectUnit,
                unit: Some(id),
                member: None,
                upper: max_core::geo::Point::ZERO,
                lower: max_core::geo::Point::ZERO,
            },
        ));
    apply_session_orders(app);
    // The applied command re-focuses the leader (the same unit).
    let _ = app.universe.take_group_selection();
}

/// Queues the group reset of `id` — the `Dissolve` mode of
/// [`max_core::input::Packet57GroupSelect`].
///
/// The group tables belong to the simulation (they take part in the lockstep
/// snapshot barrier), so the UI never writes them: the reset is a command that
/// every peer replays, exactly like the rectangle and Shift+click selection
/// commands (`Access_MultiSelect` / `GameManager_UpdateSelection`).
pub(crate) fn push_group_dissolve<D: Dispatcher>(app: &mut App<D>, id: UnitId)
where
    App<D>: SessionLocal,
{
    let team = app.player_team();

    app.hud_mut()
        .pending
        .push(max_core::input::Command::GroupSelect(
            max_core::input::Packet57GroupSelect {
                team,
                mode: max_core::input::GroupSelectMode::Dissolve,
                unit: Some(id),
                member: None,
                upper: max_core::geo::Point::ZERO,
                lower: max_core::geo::Point::ZERO,
            },
        ));
}

/// Tracks the armed rectangle selection on a pointer move — the
/// `GameManager_GetWindowCursor` part of `GameManager_ProcessInput`
/// (`game_manager.cpp:4280-4303`).
///
/// `x`/`y` arrive in frame pixels; with the 1:1 chrome the pointer is first mapped
/// into the map area ([`panels::screen_to_map`]) and then into map pixels
/// (`GameManager_ScaledMousePosition`).
pub(crate) fn session_multi_select_track<D: Dispatcher>(
    app: &mut App<D>,
    x: i32,
    y: i32,
    chrome: bool,
) where
    App<D>: SessionLocal,
{
    if app.hud().multi_select.is_none() {
        return;
    }

    let Some((map_x, map_y)) = (if chrome {
        panels::screen_to_map(x, y)
    } else {
        Some((x, y))
    }) else {
        return;
    };
    let world = app.map_viewport().screen_to_world(map_x, map_y);

    app.hud_mut().update_multi_select((map_x, map_y), world);
}

/// The release of the left button over the map — `GameManager_ProcessInput`
/// (`game_manager.cpp:6513-6525` and `:6705-6964`):
///
/// * `RenderState == 2` (the drag passed the 16 px threshold) — the frame becomes
///   a [`max_core::input::Packet57GroupSelect`] command (`Access_MultiSelect`) and
///   the focused leader is selected (`GameManager_MenuUnitSelect(parent)`); no
///   move order is given, whatever the press cell was;
/// * `RenderState == 1` and the release is in the **press cell** — a plain click:
///   the map action runs here ([`session_map_left_click`]), because the oracle
///   handles the map window only when the left button is **not** pressed
///   (`:6706`) and a click is therefore a press plus a release in one cell;
/// * `RenderState == 1` and the release is in another cell — neither a click nor a
///   box: nothing happens.
///
/// `None` — no press was armed on the map, the caller keeps its transition.
pub(crate) fn session_multi_select_release<D: Dispatcher>(
    app: &mut App<D>,
    x: i32,
    y: i32,
    chrome: bool,
    blocked: bool,
) -> Option<Transition>
where
    App<D>: SessionLocal,
{
    app.hud().multi_select?;

    let pointer = if chrome {
        panels::screen_to_map(x, y)
    } else {
        Some((x, y))
    };
    if let Some((map_x, map_y)) = pointer {
        let world = app.map_viewport().screen_to_world(map_x, map_y);
        app.hud_mut().update_multi_select((map_x, map_y), world);
    }

    let drag = app.hud_mut().take_multi_select()?;

    let Some(bounds) = drag.bounds() else {
        // Below the threshold: a plain click — the action belongs to the release
        // cell (`GameManager_MousePosition` at `:6705-6964`). A press that slid
        // into another cell is dropped: the oracle's rectangle needs the 16 px
        // drag, and a move order must never come from a press cell.
        let Some((map_x, map_y)) = pointer else {
            return Some(Transition::None);
        };
        let viewport = if chrome {
            app.map_viewport()
        } else {
            *app.viewport()
        };
        let press_cell = viewport.screen_to_grid(drag.press_screen.0, drag.press_screen.1);
        let release_cell = viewport.screen_to_grid(map_x, map_y);

        if press_cell != release_cell {
            return Some(Transition::None);
        }

        // A foreign turn: the map inspects but gives no orders
        // (`GameManager_ActiveTurnTeam`).
        if blocked {
            return Some(session_inspect_click(app, &viewport, map_x, map_y));
        }

        return Some(session_map_left_click(
            app,
            &viewport,
            map_x,
            map_y,
            drag.double_click,
        ));
    };

    // A box selection is an order: it never runs on a foreign turn.
    if blocked {
        return Some(Transition::None);
    }

    let upper = max_core::geo::Point::new(
        bounds.0 .0.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
        bounds.0 .1.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
    );
    let lower = max_core::geo::Point::new(
        bounds.1 .0.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
        bounds.1 .1.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
    );

    app.hud_mut().preview = None;
    let team = app.player_team();
    app.hud_mut()
        .pending
        .push(max_core::input::Command::GroupSelect(
            max_core::input::Packet57GroupSelect {
                team,
                mode: max_core::input::GroupSelectMode::Box,
                unit: drag.unit,
                member: None,
                upper,
                lower,
            },
        ));
    apply_session_orders(app);

    // `Access_MultiSelect` → `GameManager_MenuUnitSelect(parent)`
    // (`access.cpp:2249-2251`): the leader of the new group becomes the selected
    // unit.
    if let Some(leader) = app.universe.take_group_selection() {
        app.select_unit(Some(leader));
    }

    let members = app
        .hud()
        .selected
        .and_then(|id| app.state_ref().group_members_of(id))
        .map_or(0, |members| members.len());
    app.hud_mut()
        .push_log(format!("Group: {members} unit(s) selected"));

    Some(Transition::None)
}
