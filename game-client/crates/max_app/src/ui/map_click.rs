//! The map left click: press handling and the click interpretation.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

/// LMB **press** on the map — `GameManager_ProcessInput`
/// (`game_manager.cpp:6473-6493`).
///
/// The oracle only arms the rectangle selection here: `GameManager_RenderState = 1`
/// and both corners of `GameManager_MultiSelectBounds` are the press pixel. The map
/// action (selection, attack, move, ...) runs in the release branch
/// (`:6705-6964`, gated by `!(MouseButtons & (MOUSE_PRESS_LEFT | MOUSE_PRESS_RIGHT))`),
/// and a drag past 16 px turns the release into `Access_MultiSelect`
/// (`:6513-6525`) instead of a click. Keeping the press action-free is what stops a
/// focused unit from walking to the corner the player starts a group box from.
pub(crate) fn session_map_left_press<D: Dispatcher>(
    app: &mut App<D>,
    viewport: &Viewport,
    x: i32,
    y: i32,
    double_click: bool,
) where
    App<D>: SessionLocal,
{
    // `GameManager_ScaledMousePosition` — the press point in map pixels; the frame
    // corners are compared against it on the release.
    let press_world = viewport.screen_to_world(x, y);
    let press_unit = app.hud().selected;
    app.hud_mut()
        .begin_multi_select((x, y), press_world, press_unit, double_click);
}

/// LMB **release** on the map — the click action of the oracle
/// (`game_manager.cpp:6705-6964`): select/attack/command, order an air/naval/ground
/// move or an activation
/// (`CURSOR_UNIT_GO`/`CURSOR_FRIEND`/`CURSOR_ENEMY`/`CURSOR_ACTIVATE`).
pub(crate) fn session_map_left_click<D: Dispatcher>(
    app: &mut App<D>,
    viewport: &Viewport,
    x: i32,
    y: i32,
    double_click: bool,
) -> Transition
where
    App<D>: SessionLocal,
{
    // `GameManager_ProcessPlayerInput` (`game_manager.cpp:6711`): releasing LMB
    // on the map — `PlaySfx(KCARG0)`.
    app.play_sfx(Sfx::Click);

    let team = app.player_team();
    let grid = viewport.screen_to_grid(x, y);
    if debug_input() {
        let at = app
            .state_ref()
            .units_at(max_core::geo::Point::new(grid.0, grid.1))
            .len();
        let origin = viewport.origin();
        eprintln!(
            "[click] map=({x},{y}) grid=({},{}) units_at={at} viewport_origin=({},{})",
            grid.0, grid.1, origin.0, origin.1
        );
    }
    // `Access_GetTeamUnit`/`Access_GetEnemyUnit` with the `Hash_MapHash` rotation
    // cache of `Access_GetSelectableUnit`: while the own unit of this cell is
    // selected, C++ keeps it at the front of the cell list, so the click resolves to
    // it again (`GameManager_ClickUnit`, `unit1 == unit2`) — see
    // [`hud::unit_at_screen_preferring_selected`].
    let Some(id) = hud::unit_at_screen_preferring_selected(
        app.state_ref(),
        viewport,
        team,
        x,
        y,
        app.hud().selected,
    ) else {
        // `GameManager_GetBuilderUnitCursor` (`game_manager.cpp:5832-5843`):
        // the selected builder in `ORDER_STATE_UNIT_READY` + a cell next to the
        // completed building (the `BLDMRK*` ring) — cursor `CURSOR_UNIT_GO`, and
        // LMB gives `ORDER_ACTIVATE`/`IN_TRANSITION` (`:6879-6890`) instead of
        // clearing the selection. The hint `_(276c)` asks to click exactly "the cell
        // with the symbol".
        let exit_cell = max_core::geo::Point::new(grid.0, grid.1);
        if let Some(selected) = app.hud().selected {
            if let Some(command) =
                hud::build_builder_exit_click_order(app.state_ref(), selected, exit_cell)
            {
                app.hud_mut().preview = None;
                app.hud_mut().pending.push(command);
                app.hud_mut().push_log(format!(
                    "Leave construction site: click ({}, {})",
                    exit_cell.x, exit_cell.y
                ));

                apply_session_orders(app);

                return Transition::None;
            }
        }

        // `GameManager_ProcessPlayerInput`: a click on the map closes the message
        // window (`MessageManager_ClearMessageBox`).
        app.hud_mut().clear_hint();

        // `targeting_mode` and an empty cell: `GameManager_SetUnitOrder`
        // (`game_manager.cpp:6360`) — if the target is not found and there are shots,
        // `fire_on = (x,y)` and `ORDER_FIRE`/`INIT` (area fire).
        if app.hud().targeting_mode {
            if let Some(selected) = app.hud().selected {
                let cell = max_core::geo::Point::new(grid.0, grid.1);
                let in_range = app.state_ref().unit(selected).is_some_and(|unit| {
                    app.state_ref().is_within_attack_range(
                        unit,
                        cell,
                        unit.base_values
                            .get_attribute(max_core::unit_values::ATTRIB_RANGE),
                    )
                });

                if in_range {
                    match hud::build_ground_fire_order(app.state_ref(), selected, cell) {
                        Some(command) => {
                            app.hud_mut().pending.push(command);
                            app.hud_mut()
                                .push_log(format!("Attack ground: ({}, {})", grid.0, grid.1));
                            apply_session_orders(app);
                            return Transition::None;
                        }
                        None => {
                            app.hud_mut().push_log("Attack: нет выстрелов");
                            return Transition::None;
                        }
                    }
                }
            }
        }

        // Oracle `game_manager.cpp:6685-6745`: LMB on the map is the **order**
        // button. With a unit selected the cursor is `CURSOR_UNIT_GO` over an
        // accessible cell and `GameManager_SetUnitOrder` gives `ORDER_MOVE`
        // (`:6894-6902`), `ORDER_ACTIVATE` for a ready unit in a container
        // (`:6918-6926`). Without a selection C++ does nothing (there is no
        // "deselect on empty click"; the selection is cleared by Esc/a turn change).
        if app.hud().selected.is_none() {
            return Transition::None;
        }

        return session_map_order_click(app, viewport, x, y);
    };

    let (unit_team, label) = match app.state_ref().unit(id) {
        Some(unit) => (unit.team, unit_label(unit)),
        None => return Transition::None,
    };

    if unit_team == team {
        let selected = app.hud().selected;

        // Shift+click — the multi-selection add/remove branch of
        // `GameManager_UpdateSelection` (`game_manager.cpp:6303-6334`). The oracle
        // runs it **before** `GameManager_ClickUnit` and returns `false`, so the
        // click gives no other action: the clicked unit joins the selected unit's
        // group (limit 10), leaves it, or the group dissolves when its head is
        // clicked. The selection stays the leader (`Access_UpdateMultiSelection`
        // moves it to the front).
        if app.hud().shift_pressed {
            if let Some(leader) = selected {
                app.hud_mut().preview = None;
                app.hud_mut()
                    .pending
                    .push(max_core::input::Command::GroupSelect(
                        max_core::input::Packet57GroupSelect {
                            team,
                            mode: max_core::input::GroupSelectMode::Toggle,
                            unit: Some(leader),
                            member: Some(id),
                            upper: max_core::geo::Point::ZERO,
                            lower: max_core::geo::Point::ZERO,
                        },
                    ));
                apply_session_orders(app);

                if let Some(leader) = app.universe.take_group_selection() {
                    app.select_unit(Some(leader));
                }

                let count = app.state_ref().group_member_count(id);
                app.hud_mut()
                    .push_log(format!("Group: {count} unit(s) (Shift+click)"));

                return Transition::None;
            }
        }

        // Modes that take priority over the air hover: C++ checks
        // `targeting_mode`/`enter_mode` before the class branch
        // (`game_manager.cpp:4384`/`:4416`); `enter_mode` is cleared below when
        // the click gave no boarding order, so keep the value from this click.
        let targeting_mode = app.hud().targeting_mode;
        let enter_mode = app.hud().enter_mode;

        // `targeting_mode` over an **own** unit — the oracle's attack command takes
        // friendly units as targets:
        //
        // * `GameManager_GetWindowCursor` (`game_manager.cpp:4397-4410`) checks
        //   `Access_IsValidAttackTarget(selected, team_unit, point)` for the unit under
        //   the cursor **without any team test** and returns `CURSOR_ENEMY`;
        // * the LMB of that cursor (`:6854-6862`) is
        //   `GameManager_SetUnitOrder(ORDER_MOVE_TO_ATTACK, ORDER_STATE_EXECUTING_ORDER,
        //   selected, x, y)`, and `GameManager_SetUnitOrder` (`:4156-4172`) takes the
        //   `Access_GetAttackTarget` branch only for a **foreign** unit: for an own one
        //   the target stays `None`, so the order becomes `ORDER_FIRE`/`INIT` at the
        //   cell (`fire_on = (x, y)`);
        // * the shot itself resolves the unit standing there —
        //   `UnitInfo::Attack` (`unitinfo.cpp:2711-2743`) finds it with
        //   `Access_GetTeamUnit(grid, unit->team, SELECTABLE)` and damages it when
        //   `Access_IsValidAttackTarget` accepts the type.
        //
        // The port refused the click (`build_attack_order` rejects a same-team target,
        // and the own-unit branch below only selected the unit), so a friendly target
        // could not be attacked at all. The order is the same area shot the empty-cell
        // targeting click issues ([`hud::build_ground_fire_order`], packet 08/P3
        // `ORDER_FIRE`/`INIT`); the team check of the *unit* target is deliberately
        // absent, exactly like the oracle's type-only
        // `Access_IsValidAttackTarget` (`access.cpp:1968-1993`).
        if targeting_mode {
            if let Some(selected) = selected.filter(|selected| *selected != id) {
                let cell = max_core::geo::Point::new(grid.0, grid.1);
                let shots = app
                    .state_ref()
                    .unit(selected)
                    .map(|unit| unit.shots)
                    .unwrap_or(0);
                let in_range = app.state_ref().unit(selected).is_some_and(|unit| {
                    app.state_ref().is_within_attack_range(
                        unit,
                        cell,
                        unit.base_values
                            .get_attribute(max_core::unit_values::ATTRIB_RANGE),
                    )
                });
                let valid_target = match (app.state_ref().unit(selected), app.state_ref().unit(id))
                {
                    (Some(attacker), Some(target)) => {
                        app.state_ref().is_valid_attack_target(attacker, target)
                    }
                    _ => false,
                };

                if shots > 0 && in_range && valid_target {
                    match hud::build_ground_fire_order(app.state_ref(), selected, cell) {
                        Some(command) => {
                            app.hud_mut().pending.push(command);
                            app.hud_mut().push_log(format!(
                                "Attack (own unit): {label} ({}, {})",
                                grid.0, grid.1
                            ));
                            apply_session_orders(app);
                            return Transition::None;
                        }
                        None => {
                            app.hud_mut().push_log("Attack: нет выстрелов");
                            return Transition::None;
                        }
                    }
                }

                // Out of range, no ammo or a type the weapon cannot hit:
                // `CURSOR_UNIT_NO_GO` (`game_manager.cpp:4390-4399`) — the click is not
                // an order and falls through to the selection below.
            }
        }

        // `GameManager_GetWindowCursor`/`GetUnitActionCursor`/`GetAirUnitCursor`
        // (`game_manager.cpp:4436-4465/5937-5962`): with a mobile own unit
        // selected, an own unit standing on the clicked cell does **not** win
        // the click when the cell itself is enterable. `Access_IsAccessible`
        // comes first in the oracle: ground cover (road/bridge/water platform), a
        // connector (pipe), rubble and a slab stay passable, so C++ reports
        // `CURSOR_UNIT_GO` and LMB is a move onto that cell; for aircraft the
        // landing pad is the one own unit the cursor treats as a move target
        // (`team_unit->GetUnitType() != LANDPAD`). Without this the click
        // selected the bridge/road/pad/pipe and the unit could neither cross a
        // bridge, land on a pad nor walk over a pipeline.
        if let Some(selected) = selected.filter(|selected| *selected != id) {
            if clicks_through_unit_to_move(app.state_ref(), selected, id, team) {
                return session_map_order_click(app, viewport, x, y);
            }
        }

        // Cursor mode of the selected unit (C++ `UnitInfo::cursor` 4/6, command
        // menu): a click on an own unit gives `ORDER_REPAIR`/`ORDER_RELOAD`
        // (`GameManager_RepairUnit`/`GameManager_ReloadUnit`).
        let cursor = app.hud().cursor_mode;
        if cursor != 0 {
            if let Some(selected) = selected.filter(|selected| *selected != id) {
                // X-FER: `GameManager_ProcessMouse` → CURSOR_TRANSFER →
                // `GameManager_TransferCargo` → `TransferMenu_Menu`.
                if cursor == crate::unitmenu::CURSOR_TRANSFER {
                    match crate::transfermenu::resolve_target(app.state_ref(), selected, id) {
                        Ok(Some(target)) => {
                            if app.open_transfer_menu(selected, target) {
                                let label = app
                                    .state_ref()
                                    .unit(target)
                                    .map(unit_label)
                                    .unwrap_or_else(|| format!("unit {target:?}"));
                                app.hud_mut()
                                    .push_log(format!("x-fer: цель {label} — выберите количество"));
                            } else {
                                app.hud_mut().push_log("x-fer: окно не открылось");
                            }
                        }
                        Ok(None) => {
                            // C++ silently does nothing: the target has no
                            // compatible storage/cargo type.
                        }
                        Err(message) => app.hud_mut().push_log(message),
                    }
                    return Transition::None;
                }

                match crate::unitmenu::cursor_mode_click(app.state_ref(), selected, id, cursor) {
                    Ok(Some(command)) => {
                        app.hud_mut().pending.push(command);
                        let label = match cursor {
                            crate::unitmenu::CURSOR_REPAIR => "Repair",
                            _ => "Reload",
                        };
                        // `GameManager_RepairUnit`/`ReloadUnit`
                        // (`game_manager.cpp:4609/4626`): `V_M210`/`V_M085`.
                        app.play_sfx(if cursor == crate::unitmenu::CURSOR_REPAIR {
                            Sfx::Repair
                        } else {
                            Sfx::Reload
                        });
                        app.hud_mut().push_log(format!("{label}: приказ отдан"));
                        apply_session_orders(app);
                        return Transition::None;
                    }
                    Ok(None) => {}
                    Err(message) => {
                        // Unavailable action — `NCANC0` (`game_manager.cpp:4612`).
                        app.play_sfx(Sfx::Cancel);
                        app.hud_mut().push_log(message);
                        return Transition::None;
                    }
                }

                // `load` (`cursor = 7`) — `GameManager_ProcessMouse`,
                // `CURSOR_LOAD` branch (`game_manager.cpp:6807`).
                if cursor == crate::unitmenu::CURSOR_LOAD {
                    // C++ gives the order only when the cursor is `CURSOR_LOAD`
                    // (`load_mode_applies`); otherwise the target is not accepted.
                    let applies = match (app.state_ref().unit(selected), app.state_ref().unit(id)) {
                        (Some(transport), Some(passenger)) => {
                            crate::unitmenu::load_mode_applies(transport, passenger)
                        }
                        _ => false,
                    };

                    if !applies {
                        app.play_sfx(Sfx::Cancel);
                        app.hud_mut()
                            .push_log("load: цель не принимается транспортом");
                        return Transition::None;
                    }

                    match app.load_mode_click(selected, id) {
                        Ok(Some(command)) => {
                            app.hud_mut().pending.push(command);
                            app.hud_mut()
                                .push_log(format!("load: погрузка ({label}) — приказ отдан"));
                            apply_session_orders(app);
                            return Transition::None;
                        }
                        Ok(None) => {}
                        Err(message) => {
                            app.hud_mut().push_log(message);
                            return Transition::None;
                        }
                    }
                }
            }
        }

        // `enter_mode` (C++ `UnitsManager_Popup_OnClick_Enter`): a click on an own
        // unit — `ORDER_MOVE_TO_UNIT` into its cell (boarding a transport).
        if app.hud().enter_mode {
            if let Some(selected) = selected.filter(|selected| *selected != id) {
                if let Some(command) =
                    crate::unitmenu::enter_mode_click(app.state_ref(), selected, id)
                {
                    app.hud_mut().pending.push(command);
                    app.hud_mut().enter_mode = false;
                    app.hud_mut()
                        .push_log(format!("Enter: move to unit ({label})"));
                    apply_session_orders(app);
                    return Transition::None;
                }
            }
            app.hud_mut().enter_mode = false;
        }

        // An aircraft in focus over its **own** ground/water unit or building:
        // LMB gives `ORDER_MOVE` (`CURSOR_UNIT_GO`), the aircraft hovers above
        // that unit and the focus stays on the aircraft. C++ ends this click on
        // `CURSOR_FRIEND` (`game_manager.cpp:4456-4457`) and
        // `GameManager_ClickUnit` selects the own unit (`:6844-6852`), but the
        // manual allows parking "in any square" (`manual.txt:3365-3367`) and
        // `Access_IsAccessible` blocks an aircraft only with another air unit
        // (`access.cpp:131-137`) — the run owner confirmed the hover. Cursor
        // modes, `targeting_mode` and `enter_mode` keep priority
        // (`:4384`/`:4416` are before the class branch).
        if cursor == 0
            && !targeting_mode
            && !enter_mode
            && selected
                .is_some_and(|selected| hud::air_move_over_own_unit(app.state_ref(), selected, id))
        {
            return session_map_order_click(app, viewport, x, y);
        }

        // A repeated click on the already selected unit: the command menu, and with
        // the menu already open — the next unit of the cell stack
        // (`GameManager_ClickUnit`, [`session_click_selected_unit`]). The QoL direct
        // screen needs a **real** double click (`double_click`), not just a repeat.
        if selected == Some(id) {
            return session_click_selected_unit(
                app,
                id,
                &label,
                GridPoint::new(grid.0, grid.1),
                false,
                double_click,
            );
        }

        app.hud_mut().preview = None;

        // `GameManager_ClickUnit` (`game_manager.cpp:6265-6289`): a click on another
        // own unit clears the clicked unit's list (`unit2->ClearUnitList()`, `:6267`)
        // and then selects it. The port also drops the group focused before the
        // click, so a rectangle selection does not survive the move of the focus to
        // a standalone unit or building (owner rule).
        let focused_group = selected.and_then(|focused| app.state_ref().group_members_of(focused));
        let clicked_group = app.state_ref().group_members_of(id);
        let mut reset = false;

        if let Some(focused) = selected {
            if focused_group.is_some() {
                push_group_dissolve(app, focused);
                reset = true;
            }
        }

        if clicked_group.is_some() && clicked_group != focused_group {
            push_group_dissolve(app, id);
            reset = true;
        }

        if reset {
            app.hud_mut().push_log("Group reset");
            apply_session_orders(app);
        }

        session_focus_unit(app, id);
        app.hud_mut().push_log(format!("Selected {label}"));
        // `GameManager_UnitSelect` → `GameManager_DrawUnitStatusMessage`:
        // the hint above the map about the current construction of the selected builder.
        session_show_unit_status(app, id);
        return Transition::None;
    }

    // Enemy: commando (cursor modes 8/9) or attack (packet 08, P3).
    //
    // A **visible** enemy is the inspection candidate: `GameManager_GetWindowCursor`
    // with no selected unit returns `CURSOR_UNIT_NO_GO`, and
    // `GameManager_ProcessPlayerInput` (`game_manager.cpp:6903-6928`) routes the
    // click to `GameManager_UnitSelectOther` → `GameManager_MenuUnitSelect` — the
    // enemy is selected and its portrait/statistics are shown
    // (`GameManager_UpdateInfoDisplay`, `game_manager.cpp:7667`).
    //
    // A fogged enemy keeps the port's documented simplification (`hud::unit_at_screen`
    // does not filter by visibility): without a own selected unit the click stays a
    // no-op, with one — the old attack path below.
    let enemy_visible = app
        .state_ref()
        .unit(id)
        .is_some_and(|unit| unit.is_visible_to_team(team));

    let Some(selected) = app.hud().selected else {
        if enemy_visible {
            return session_select_enemy(app, id, &label);
        }
        app.hud_mut()
            .push_log("Enemy unit — select your unit first");
        return Transition::None;
    };

    // `GameManager_ProcessPlayerInput` (`game_manager.cpp:6779-6960`) routes the
    // LMB by `Cursor_GetCursor()`: `CURSOR_STEAL` → `GameManager_StealUnit`
    // (`:6952`), `CURSOR_DISABLE` → `GameManager_DisableUnit` (`:6956`). The
    // commando arm of `GameManager_GetMilitaryCursor` (`:6171-6187`) yields those
    // cursors in the **default** mode (`unit->cursor == CURSOR_HIDDEN`): disable
    // first, and steal for a target that disable rejects — an already disabled
    // **mobile** one (`UnitsManager_IsValidStealthTarget`, `:1385-1393`). The
    // click therefore has to issue the stealth order the hover promises; the
    // explicit menu mode (8/9) keeps the old forced action.
    let cursor = app.hud().cursor_mode;
    if matches!(
        cursor,
        crate::unitmenu::CURSOR_STEAL | crate::unitmenu::CURSOR_DISABLE
    ) {
        return session_stealth_click(app, selected, id, cursor);
    }

    if let Some(cursor) = stealth_cursor_over(app, grid) {
        return session_stealth_click(app, selected, id, cursor);
    }

    // C++ branch 3 (`game_manager.cpp:4305-4338`): an aircraft that is moving /
    // firing / disabled / loading — or a foreign (inspected) one
    // (`team != GameManager_PlayerTeam`) — is served by
    // `CURSOR_FRIEND`/`CURSOR_UNIT_NO_GO` and gets no attack order; a visible
    // enemy is only inspected (`CURSOR_UNIT_NO_GO` arm, `:6903-6930`).
    if app.state_ref().unit(selected).is_some_and(|unit| {
        unit.is_air() && (unit.team != team || !hud::air_ready_for_orders(unit))
    }) {
        return if enemy_visible {
            session_select_enemy(app, id, &label)
        } else {
            Transition::None
        };
    }

    // Owner rule: an **armed** aircraft (`weapon == 2`, i.e. `ATTRIB_ATTACK > 0`,
    // `unitinfo.cpp:304-308`) over a visible foreign unit attacks by default —
    // `ORDER_MOVE_TO_ATTACK` (C++ `CURSOR_ENEMY`/`CURSOR_FAR_TARGET`,
    // `game_manager.cpp:4366-4382`/`:6854-6868`). `Manual`
    // (`disabled_reaction_fire`, `units_manager.cpp:532-541`) is the hover
    // escape; non-combat aircraft never attack (see
    // [`hud::air_attacks_foreign_unit`]).
    if !app.hud().targeting_mode
        && !app.hud().enter_mode
        && hud::air_attacks_foreign_unit(app.state_ref(), selected, id)
    {
        match hud::build_attack_order(app.state_ref(), selected, id) {
            Some(command) => {
                app.hud_mut().preview = None;
                app.hud_mut().pending.push(command);
                app.hud_mut().push_log(format!("Attack: {label}"));
                apply_session_orders(app);
            }
            None => app.hud_mut().push_log("Cannot attack this unit"),
        }

        return Transition::None;
    }

    // An aircraft in focus over a **foreign** unit: C++ `GameManager_GetWindowCursor`
    // has no own `SELECTABLE` unit in the cell (`team_unit == nullptr`, otherwise
    // the own-unit branch above took the click), so its `MOBILE_AIR_UNIT` branch
    // (`game_manager.cpp:4441-4465`) yields `CURSOR_UNIT_GO` and LMB is
    // `ORDER_MOVE`/`INIT` (`:6892-6898`) — the aircraft hovers above the unit.
    // `Access_IsAccessible` blocks an aircraft only with another **air** unit
    // (`access.cpp:131-137`), and the air path never avoids units (`paths.cpp:97`).
    // The `targeting_mode`/`enter_mode` branches (`:4384`/`:4416`) keep priority;
    // a valid attack target stays an attack (the block above).
    if !app.hud().targeting_mode
        && !app.hud().enter_mode
        && hud::air_move_over_foreign_unit(app.state_ref(), selected, id)
    {
        return session_map_order_click(app, viewport, x, y);
    }

    // `GameManager_GetMilitaryCursor` (`game_manager.cpp:6150`): the click is an
    // attack (`CURSOR_ENEMY`/`CURSOR_FAR_TARGET`) only when the selected unit can
    // actually attack the target. On `CURSOR_UNIT_NO_GO` C++ selects the visible
    // enemy instead (`GameManager_UpdateSelection` → `GameManager_UnitSelectOther`,
    // `:6292-6298`) and shows its portrait/statistics. A fogged enemy keeps the
    // port's old attack path (see above).
    if !enemy_visible || hud::attack_cursor_active(app.state_ref(), selected, id) {
        match hud::build_attack_order(app.state_ref(), selected, id) {
            Some(command) => {
                app.hud_mut().preview = None;
                app.hud_mut().pending.push(command);
                app.hud_mut().push_log(format!("Attack: {label}"));
                apply_session_orders(app);
            }
            None => app.hud_mut().push_log("Cannot attack this unit"),
        }

        return Transition::None;
    }

    session_select_enemy(app, id, &label)
}
