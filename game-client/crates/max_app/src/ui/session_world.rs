//! Session map input: orders, minimap right click and shortcuts.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

/// Right click on the minimap — a move order (`game_manager.cpp:6688-6699`):
///
/// ```text
/// } else if (GameManager_MouseButtons & MOUSE_RELEASE_RIGHT) {
///     cursor = GameManager_GetWindowCursor(minimap_position.x, minimap_position.y);
///     if (cursor == CURSOR_UNIT_GO || cursor == CURSOR_WAY) {
///         if (GameManager_SelectedUnit->GetOrderState() != ORDER_STATE_UNIT_READY) {
///             GameManager_SetUnitOrder(ORDER_MOVE, ...);
/// ```
///
/// `GetWindowCursor` over the minimap has no unit under the cursor, so
/// `CURSOR_UNIT_GO` is returned for an own mobile unit when the cell is
/// enterable (`Access_IsAccessible` for a ground/sea unit,
/// `GetAirUnitCursor`/the air branch for an aircraft — an `ORDER_IDLE` aircraft
/// is `CURSOR_UNIT_NO_GO`). A foreign selected unit is `CURSOR_UNIT_NO_GO` too.
/// The left button on the minimap only centers the camera (the caller).
pub(crate) fn session_minimap_right_click<D: Dispatcher>(
    app: &mut App<D>,
    x: i32,
    y: i32,
) -> Transition
where
    App<D>: SessionLocal,
{
    let state = app.state_ref();
    let map_width = i32::from(state.map().size.width);
    let map_height = i32::from(state.map().size.height);
    let two_x = app.hud().panels.minimap_2x;

    let Some((grid_x, grid_y)) =
        panels::minimap_grid_at(x, y, map_width, map_height, app.viewport(), two_x)
    else {
        return Transition::None;
    };

    let Some(selected) = app.hud().selected else {
        return Transition::None;
    };
    let Some(unit) = app.state_ref().unit(selected).cloned() else {
        return Transition::None;
    };

    if unit.team != app.player_team() || unit.state == max_core::enums::UnitOrderState::UnitReady {
        return Transition::None;
    }

    // The cursor C++ would report over the minimap cell: with no unit under it
    // only the accessibility of the cell matters (and `ORDER_IDLE` aircraft,
    // whose `GetAirUnitCursor` finds no parent).
    let destination = GridPoint::new(grid_x, grid_y);
    let cursor_go = if unit.is_air() {
        unit.orders != max_core::enums::UnitOrder::Idle
    } else {
        app.state_ref().is_accessible(
            unit.unit_type,
            unit.team,
            destination,
            max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
        ) != 0
    };

    if !cursor_go {
        return Transition::None;
    }

    if unit.is_air() {
        match hud::build_air_move_order(app.state_ref(), selected, destination) {
            Some(command) => {
                app.hud_mut().preview = None;
                app.hud_mut().pending.push(command);
                app.hud_mut().push_log(format!(
                    "Move (air): ({}, {})",
                    destination.x, destination.y
                ));
                apply_session_orders(app);
            }
            None => {
                app.hud_mut().push_log("Air move refused");
            }
        }

        return Transition::None;
    }

    match hud::build_move_order(app.state_ref(), selected, destination) {
        Some(order) => {
            let steps = order.preview.len();
            app.hud_mut().preview = Some(order.preview);
            app.hud_mut().pending.push(order.command);
            app.hud_mut().push_log(format!(
                "Move: {steps} steps to ({}, {})",
                destination.x, destination.y
            ));
            apply_session_orders(app);
        }
        None => {
            app.hud_mut().preview = None;
            app.hud_mut()
                .push_log(format!("No path to ({}, {})", destination.x, destination.y));
            // `PathRequest` failure for the selected unit — `pathrequest.cpp:181-182`.
            app.play_sfx(crate::sfx::Sfx::PathBlocked);
        }
    }

    Transition::None
}

/// Right click on the map: statistics of the selected unit, select/inspect a
/// unit, otherwise drop the focus and cancel the order modes.
///
/// Oracle `game_manager.cpp:6747-6776` (`MOUSE_RELEASE_RIGHT` on `WINDOW_MAIN_MAP`):
///
/// * `GameManager_SelectedUnit == unit || == unit2` — `UnitStats_Menu`
///   (`STATS`, [`crate::unitstats::UnitStatsMenu`]) — the full statistics window
///   of the **selected** unit (own or the inspected enemy);
/// * otherwise an own unit — `GameManager_UnitSelect` (select **without** opening
///   the command menu; the repeated LMB opens it, `GameManager_ClickUnit`);
/// * otherwise a visible enemy — `GameManager_UnitSelectOther` (inspection);
/// * otherwise — `targeting_mode`/`enter_mode`/`cursor` reset (`CURSOR_HIDDEN`)
///   plus `GameManager_MenuUnitSelect(nullptr)` (`game_manager.cpp:7247-7253`):
///   `GameManager_SelectedUnit = nullptr`, the corner FLC/portrait and the
///   information display go back to black. An empty cell under the right button
///   therefore releases the focus (manual-run defect: RMB did not deselect).
pub(crate) fn session_map_right_click<D: Dispatcher>(
    app: &mut App<D>,
    viewport: &Viewport,
    x: i32,
    y: i32,
) -> Transition
where
    App<D>: SessionLocal,
{
    let team = app.player_team();
    let (grid_x, grid_y) = viewport.screen_to_grid(x, y);

    if debug_input() {
        let origin = viewport.origin();
        eprintln!(
            "[rclick] map=({x},{y}) grid=({grid_x},{grid_y}) viewport_origin=({},{}) selected={:?}",
            origin.0,
            origin.1,
            app.hud().selected
        );
    }

    // `Access_GetTeamUnit`/`Access_GetEnemyUnit` with the `Hash_MapHash` rotation
    // cache: the selected own unit of this cell stays the one under the right
    // button (`GameManager_SelectedUnit == unit2` → `UnitStats_Menu`), exactly like
    // the left button ([`hud::unit_at_screen_preferring_selected`]).
    if let Some(id) = hud::unit_at_screen_preferring_selected(
        app.state_ref(),
        viewport,
        team,
        x,
        y,
        app.hud().selected,
    ) {
        let (unit_team, label, visible) = match app.state_ref().unit(id) {
            Some(unit) => (unit.team, unit_label(unit), unit.is_visible_to_team(team)),
            None => return Transition::None,
        };

        // `GameManager_SelectedUnit == unit || GameManager_SelectedUnit == unit2`:
        // the clicked cell holds the selected unit — `UnitStats_Menu` of it.
        if app.hud().selected == Some(id) {
            app.hud_mut().preview = None;
            session_show_unit_status(app, id);

            if app.open_unit_stats(id) {
                app.hud_mut().push_log(format!("Unit stats: {label}"));
            } else {
                app.hud_mut().push_log("Unit stats: no data");
            }

            return Transition::None;
        }

        // `GameManager_UnitSelect` is reachable only for an own, non-idle unit;
        // a foreign one goes through `Access_GetEnemyUnit` (visibility needed).
        if unit_team == team {
            app.hud_mut().preview = None;
            // `GameManager_UnitSelect` — no popup (`GameManager_ClickUnit`
            // opens it on the repeated LMB instead).
            session_focus_unit(app, id);
            app.hud_mut().push_log(format!("Selected {label}"));
            session_show_unit_status(app, id);

            return Transition::None;
        }

        if visible {
            // The selected enemy is `unit2` in C++: its statistics window opens
            // on the same right click (`GameManager_SelectedUnit == unit2`).
            if app.hud().selected == Some(id) {
                app.hud_mut().preview = None;

                if app.open_unit_stats(id) {
                    app.hud_mut().push_log(format!("Unit stats: {label}"));
                } else {
                    app.hud_mut().push_log("Unit stats: no data");
                }

                return Transition::None;
            }

            // `GameManager_UnitSelectOther` → `GameManager_MenuUnitSelect`.
            return session_select_enemy(app, id, &label);
        }

        app.hud_mut().push_log("Enemy unit — not visible");
        return Transition::None;
    }

    // `GameManager_ManagePlayerAction` + the empty-cell branch
    // (`game_manager.cpp:6747-6776`): `targeting_mode = 0`, `enter_mode = 0`,
    // `cursor = CURSOR_HIDDEN`. The focus is then released exactly like
    // `GameManager_MenuUnitSelect(nullptr)` (`game_manager.cpp:7247-7253`):
    // `GameManager_SelectedUnit = nullptr`, the corner FLC/portrait and the
    // statistics window are restored to black. Without a target the right button
    // is the original's "no unit selected" action (manual-run defect — RMB on an
    // empty cell did not drop the selection).
    //
    // The focused unit's group is reset with the focus (owner rule): the oracle
    // only clears the list of a unit it selects (`GameManager_ClickUnit`,
    // `:6267`), but a group left behind by the rectangle would come back on the
    // next click of a member and change the formation of the next group order.
    if let Some(selected) = app.hud().selected {
        if app.state_ref().group_members_of(selected).is_some() {
            push_group_dissolve(app, selected);
            app.hud_mut().push_log("Group reset");
            apply_session_orders(app);
        }
    }

    app.select_unit(None);
    app.hud_mut().clear_interaction();
    app.hud_mut().push_log("Cancelled");

    Transition::None
}

/// LMB order on the map (`CURSOR_UNIT_GO`/`CURSOR_ACTIVATE`): activate a ready
/// unit from its container, an air move, or a ground/sea move to the cell.
///
/// Oracle `game_manager.cpp:6685-6745` — the **left** button is the order button:
/// `case CURSOR_UNIT_GO/CURSOR_WAY` → `ORDER_MOVE` (or `ORDER_ACTIVATE` for an
/// `ORDER_STATE_UNIT_READY` unit), `CURSOR_ACTIVATE` → `ORDER_ACTIVATE`,
/// `CURSOR_ENEMY`/`CURSOR_FAR_TARGET` → `ORDER_MOVE_TO_ATTACK`.
pub(crate) fn session_map_order_click<D: Dispatcher>(
    app: &mut App<D>,
    viewport: &Viewport,
    x: i32,
    y: i32,
) -> Transition
where
    App<D>: SessionLocal,
{
    let (grid_x, grid_y) = viewport.screen_to_grid(x, y);

    session_map_order_at(app, grid_x, grid_y)
}

/// The order itself ([`session_map_order_click`] on an already known cell) —
/// shared with the minimap right click, where the cell comes from
/// `GameManager_GetMinimapPosition` instead of the camera.
pub(crate) fn session_map_order_at<D: Dispatcher>(
    app: &mut App<D>,
    grid_x: i16,
    grid_y: i16,
) -> Transition
where
    App<D>: SessionLocal,
{
    let team = app.player_team();
    let debug = debug_input();

    let Some(selected) = app.hud().selected else {
        return Transition::None;
    };

    // A selected **enemy** unit is an inspection target, not an order source:
    // `GameManager_GetWindowCursor` returns `CURSOR_UNIT_NO_GO` for a foreign
    // selected unit (`game_manager.cpp:4305-4338`, `SelectedUnit->team !=
    // GameManager_PlayerTeam`), so the map order gives no
    // `ORDER_MOVE`/`ORDER_ACTIVATE`.
    let selected_own = app
        .state_ref()
        .unit(selected)
        .is_some_and(|unit| unit.team == team);

    if !selected_own {
        if debug {
            eprintln!("[order] result=enemy-selected selected={}", selected.0);
        }
        app.hud_mut().push_log("Enemy unit — no orders");
        return Transition::None;
    }

    let destination = GridPoint::new(grid_x, grid_y);

    if grid_x < 0
        || grid_y < 0
        || grid_x >= max_core::geo::MAP_WIDTH
        || grid_y >= max_core::geo::MAP_HEIGHT
    {
        if debug {
            eprintln!("[order] result=outside-map grid=({grid_x},{grid_y})");
        }
        app.hud_mut().push_log("Outside the map");
        return Transition::None;
    }

    // A ready unit in a container (factory/transport: `ORDER_IDLE`, the parent — the
    // container): a click on the adjacent cell — `CURSOR_ACTIVATE`, the `ORDER_ACTIVATE`
    // order goes to the container (`game_manager.cpp:6918-6926`),
    // `UnitsManager_ActivateUnit` brings the unit out. Checked **before**
    // `unit_can_move`: a ready aircraft in AIRPLT is also `ORDER_IDLE`.
    if let Some(command) = hud::build_activate_order(app.state_ref(), selected, destination) {
        app.hud_mut().preview = None;
        app.hud_mut().pending.push(command);
        app.hud_mut().push_log(format!(
            "Launch: click ({}, {})",
            destination.x, destination.y
        ));

        if debug {
            eprintln!(
                "[order] result=activate selected={} to=({},{})",
                selected.0, destination.x, destination.y
            );
        }

        apply_session_orders(app);

        return Transition::None;
    }

    // Shift+click on an accessible cell — `CURSOR_WAY`: the route is **plotted**,
    // the unit stays where it is.
    //
    // Oracle: `GameManager_GetUnitActionCursor` (`game_manager.cpp:5989`) and the
    // air branch of `GameManager_GetWindowCursor` (`:4459`) return `CURSOR_WAY` for
    // an accessible cell while Shift is held, and the LMB of that cursor
    // (`:6893-6898`) sends `ORDER_MOVE` in **`ORDER_STATE_MOVE_INIT`** — not
    // `ORDER_STATE_INIT`. `UnitsManager_InitUnitPath` (`units_manager.cpp:4787-4801`)
    // requests the path in that branch and `PathRequest::Finish`
    // (`pathrequest.cpp:193-205`) answers with `RestoreOrders()`: the unit keeps the
    // `path` and returns to its previous order, so no cell is entered. The plotted
    // route is then drawn for the selected unit by
    // `GameManager_RenderScanRangeIndicators` (`:936-946`): green markers for the
    // cells the current movement points reach, blue for the following turns
    // (`GroundPath::Draw`, `groundpath.cpp:436-556`). [`hud::build_route_plot_order`]
    // builds the packet; `Done` starts the route (`UnitsManager_PerformAction`,
    // `units_manager.cpp:779-796`).
    //
    // The oracle's cursor gives `CURSOR_FRIEND`/`CURSOR_UNIT_NO_GO` (not `CURSOR_WAY`)
    // over an own unit and over a cell the unit cannot enter, so only an accessible,
    // unoccupied cell plots a route — every other Shift+click keeps the normal
    // branches below.
    if app.hud().shift_pressed {
        // The air branch of the oracle's cursor (`game_manager.cpp:4456-4464`) keeps
        // `CURSOR_FRIEND` for an own unit standing on the cell — except a landing pad
        // and ground cover (the aircraft hovers over them) — and only then falls to
        // `CURSOR_WAY`. For ground/sea units the accessibility check already refuses
        // the cell of an own unit (`AccessModifier_SameClassBlocks`), so the extra
        // test is the air-only rule.
        let own_unit_blocks = app.state_ref().units_at(destination).iter().any(|id| {
            app.state_ref().unit(*id).is_some_and(|unit| {
                unit.team == team
                    && unit.unit_type != max_core::enums::UnitType::LandingPad
                    && unit.flags & max_core::enums::unit_flags::GROUND_COVER == 0
            })
        });

        let plot = app.state_ref().unit(selected).is_some_and(|unit| {
            unit.hits > 0
                && unit.grid != destination
                && (hud::unit_can_move(unit) || unit.is_air())
                && (!unit.is_air() || !own_unit_blocks)
                && app.state_ref().is_accessible(
                    unit.unit_type,
                    team,
                    destination,
                    max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                ) > 0
        });

        if plot {
            match hud::build_route_plot_order(app.state_ref(), selected, destination) {
                Some(command) => {
                    app.hud_mut().preview = None;
                    app.hud_mut().pending.push(command);
                    app.hud_mut().push_log(format!(
                        "Route plotted: ({}, {})",
                        destination.x, destination.y
                    ));

                    if debug {
                        eprintln!(
                            "[order] result=route-plot selected={} to=({},{})",
                            selected.0, destination.x, destination.y
                        );
                    }

                    apply_session_orders(app);
                }
                None => {
                    app.hud_mut().push_log(format!(
                        "Route: no plot to ({}, {})",
                        destination.x, destination.y
                    ));
                }
            }

            return Transition::None;
        }
    }

    // A unit inside a container (`ORDER_IDLE` with a parent — a factory's ready
    // unit or a transport's stored passenger) accepts only the launch/drop cell:
    // `GameManager_GetWindowCursor` sends `ORDER_IDLE` to
    // `GameManager_GetAirUnitCursor` (`game_manager.cpp:4362/5937-5962`), which
    // gives `CURSOR_ACTIVATE` next to the container and `CURSOR_UNIT_NO_GO`
    // everywhere else. Without this guard the click fell through to the ground
    // path and could give a stored passenger an `ORDER_MOVE` out of the hold.
    if app.state_ref().unit(selected).is_some_and(|unit| {
        unit.orders == max_core::enums::UnitOrder::Idle && unit.parent_unit.is_some()
    }) {
        app.hud_mut().preview = None;
        app.hud_mut()
            .push_log("No-go: click a cell next to the container to set the unit down");

        if debug {
            eprintln!(
                "[order] result=no-go-container selected={} to=({},{})",
                selected.0, destination.x, destination.y
            );
        }

        return Transition::None;
    }

    // A group leader gets the order the way the oracle gives it — packet 08 with
    // `ORDER_MOVE`/`INIT` and **no** path (`GameManager_SetUnitOrder`,
    // `game_manager.cpp:4152-4194`): the simulation's `UnitsManager_InitUnitPath`
    // sees the group and runs `Access_GroupAttackOrder` (`units_manager.cpp:4804-4805`),
    // which assigns the formation targets and starts the members only after every
    // path is ready (`Access_ProcessNewGroupOrder`). A packet-38 order would arrive
    // in `IN_PROGRESS`, skip that branch and leave the members behind.
    if app.state_ref().group_member_count(selected) > 1 {
        match hud::build_group_move_order(app.state_ref(), selected, destination) {
            Some(command) => {
                let members = app.state_ref().group_member_count(selected);
                app.hud_mut().preview = None;
                app.hud_mut().pending.push(command);
                app.hud_mut().push_log(format!(
                    "Move (group {members}): ({}, {})",
                    destination.x, destination.y
                ));
                apply_session_orders(app);
            }
            None => {
                app.hud_mut().push_log(format!(
                    "No group move to ({}, {})",
                    destination.x, destination.y
                ));
            }
        }

        return Transition::None;
    }

    // Aviation moves via `ORDER_MOVE`/`INIT` (packet 08/P3): the `AirPath` is built
    // by the simulation (`Paths_GetAirPath`), and `unit_can_move` deliberately
    // excludes `MOBILE_AIR_UNIT` (the ground `Packet38Move` does not suit it).
    if app
        .state_ref()
        .unit(selected)
        .is_some_and(|unit| unit.is_air())
    {
        match hud::build_air_move_order(app.state_ref(), selected, destination) {
            Some(command) => {
                app.hud_mut().preview = None;
                app.hud_mut().pending.push(command);
                app.hud_mut().push_log(format!(
                    "Move (air): ({}, {})",
                    destination.x, destination.y
                ));

                apply_session_orders(app);
            }
            None => {
                app.hud_mut().push_log("Air move refused");
            }
        }

        return Transition::None;
    }

    let can_move = app
        .state_ref()
        .unit(selected)
        .is_some_and(hud::unit_can_move);

    if !can_move {
        if debug {
            eprintln!("[order] result=cannot-move selected={}", selected.0);
        }
        app.hud_mut().push_log("Unit cannot move (air/stationary)");
        return Transition::None;
    }

    // A completed builder stands on the site (`ORDER_BUILD`/`UNIT_READY`,
    // building `ORDER_IDLE`/`BUILDING_READY`): the click gives `ORDER_ACTIVATE`/
    // `IN_TRANSITION` — exactly `game_manager.cpp:6879-6890`, and only under the
    // oracle cursor gate: the cell must be in the 4×4 zone **and** accessible for
    // the builder (`GameManager_GetBuilderUnitCursor`, `game_manager.cpp:5832-5843`).
    // A far or blocked click is `CURSOR_UNIT_NO_GO` and creates no order.
    if let Some(command) =
        hud::build_builder_exit_click_order(app.state_ref(), selected, destination)
    {
        app.hud_mut().preview = None;
        app.hud_mut().pending.push(command);
        app.hud_mut().push_log(format!(
            "Leave construction site: click ({}, {})",
            destination.x, destination.y
        ));

        if debug {
            eprintln!(
                "[order] result=leave-site selected={} to=({},{})",
                selected.0, destination.x, destination.y
            );
        }

        apply_session_orders(app);

        return Transition::None;
    }

    // A builder on an unfinished site: C++ gives no move order
    // (`GameManager_GetBuilderUnitCursor`, `game_manager.cpp:5927-5931` —
    // `CURSOR_UNIT_NO_GO` for all states except `UNIT_READY`/`SELECT_SITE`).
    // It can only be taken away by an explicit `stop` in the popup
    // (`UnitsManager_Popup_OnClick_BuildStop` → `ORDER_BUILD`/`BUILD_CANCEL`).
    if let Some(site) = app
        .state_ref()
        .unit(selected)
        .and_then(max_core::unit_order::active_build_site)
    {
        app.hud_mut().preview = None;
        app.play_sfx(Sfx::Cancel);
        app.hud_mut().push_log(format!(
            "Cannot move while building at ({}, {}) — use stop",
            site.x, site.y
        ));

        if debug {
            eprintln!(
                "[order] result=no-go-building selected={} site=({},{})",
                selected.0, site.x, site.y
            );
        }

        return Transition::None;
    }

    match hud::build_move_order(app.state_ref(), selected, destination) {
        Some(order) => {
            let steps = order.preview.len();
            app.hud_mut().preview = Some(order.preview);
            app.hud_mut().pending.push(order.command);
            app.hud_mut().push_log(format!(
                "Move: {steps} steps to ({}, {})",
                destination.x, destination.y
            ));

            if debug {
                eprintln!(
                    "[order] result=move selected={} steps={steps} to=({},{})",
                    selected.0, destination.x, destination.y
                );
            }

            apply_session_orders(app);
        }
        None => {
            if debug {
                eprintln!(
                    "[order] result=no-path selected={} to=({},{})",
                    selected.0, destination.x, destination.y
                );
            }
            app.hud_mut().preview = None;
            app.hud_mut()
                .push_log(format!("No path to ({}, {})", destination.x, destination.y));
            // `PathRequest` failure for the selected unit — `pathrequest.cpp:181-182`.
            app.play_sfx(crate::sfx::Sfx::PathBlocked);
        }
    }

    Transition::None
}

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

/// Applies this frame's orders through the session capability (SDL/UI Stage C2).
///
/// A local match applies them now (`apply_now`) and ticks them in the same frame; a
/// lockstep match leaves them in [`crate::hud::HudState::pending`] for the session
/// driver (`net::flush_hud_orders` → `submit`).
pub(crate) fn apply_session_orders<D: Dispatcher>(app: &mut App<D>)
where
    App<D>: SessionLocal,
{
    if app.session_channel().is_local() {
        apply_pending_orders(app);
    }
}

/// Applies the accumulated orders locally (local match/demo) and logs it.
pub(crate) fn apply_pending_orders<D: Dispatcher>(app: &mut App<D>)
where
    App<D>: SessionLocal,
{
    let applied = app.flush_orders();

    if applied > 0 {
        let line = format!("{applied} order(s) applied locally");
        app.hud_mut().push_log(line);
    }
}

/// Unit caption for the log: the name (if set) and the type.
///
/// Without an own name ([`UnitInfo::name`] is `None`) the caption is the type UFN
/// ([`crate::unit_names::unit_user_friendly_name`]), not the variant's `Debug` name;
/// with one — `"<name> [Type]"`. The instance number stays a presentation detail of
/// the 1:1 windows ([`crate::panels::unit_name`]), so the log lines of the QA
/// scenarios (`assert log=Selected`) keep their shape.
pub(crate) fn unit_label(unit: &UnitInfo) -> String {
    match &unit.name {
        None => crate::unit_names::unit_user_friendly_name(unit.unit_type).to_string(),
        Some(name) => format!("{name} [{:?}]", unit.unit_type),
    }
}
