//! Window cursors: the chrome hit map, grid cursor and session cursor.
//!
//! Split from `cursor` under HR-2.2; behaviour-neutral.

use super::*;

/// `GameManager_GetWindowCursor` (`game_manager.cpp:4215-4564`) — the exact
/// table of cursors by map context.
///
/// The branch order is 1:1 C++ (the first suitable one wins):
/// 1. a cell outside the map → `HANDPTR`;
/// 2. the rectangle selection is being dragged (`RenderState == 2`) → `HANDPTR`
///    (`game_manager.cpp:4300-4302`);
/// 3. no unit selected (the HUD focus is empty, or the selected id is stale) →
///    `HANDPTR` (owner rule; the oracle's branch 3 would show `FRND_PTR`/
///    `UNIT_NGO` for `SelectedUnit == nullptr`);
/// 4. end of turn or not the player's turn → `FRND_PTR`/`UNIT_NGO`;
/// 5. the unit is not "ready for orders" (moving, firing, exploding,
///    disabled, loading, scaling, foreign) → `FRND_PTR`/`UNIT_NGO`;
/// 6. an interrupted group order → `FRND_PTR`/`UNIT_NGO`;
/// 7. `ORDER_BUILD`/`AWAIT_TAPE_POSITIONING` of a ground builder →
///    [`builder_unit_cursor`];
/// 8. `ORDER_IDLE` → [`air_unit_cursor`] (`ACTVTPTR`);
/// 9. `ORDER_STATE_EXECUTING_ORDER` and a valid target → [`military_cursor`];
/// 10. `targeting_mode` → `FRND_PTR`/`UNIT_NGO`/`ENMY_PTR`;
/// 11. `enter_mode` → `UNIT_GO`/`UNIT_NGO`;
/// 12. by class: air — `LOAD`/`FRND_PTR`/`WAY`/`UNIT_GO`;
///     ground/sea — [`unit_action_cursor`]; stationary — `LOAD` (by the building
///     type), `TRANSFER`/`RELOAD` by the cursor mode, otherwise
///     `FRND_PTR`/`UNIT_NGO`.
pub fn window_cursor<D: max_core::universe::Dispatcher>(
    app: &crate::App<D>,
    grid: Point,
) -> CursorId {
    let state = app.state_ref();
    let player_team = state.player_team();
    // C++ `unit->cursor` (X-FER/repair/reload/load/steal/disable modes).
    let cursor_mode = app.hud().cursor_mode;
    // C++ `targeting_mode`/`enter_mode` live in `UnitInfo`; in the port — in the HUD
    // (`HudState::targeting_mode`/`enter_mode`, `unitmenu` toggles them).
    let targeting_mode = app.hud().targeting_mode;
    let enter_mode = app.hud().enter_mode;
    let team_unit_id = state.get_team_unit(grid, player_team, unit_flags::SELECTABLE);
    let team_unit = team_unit_id.and_then(|id| state.unit(id));
    let active_kind = state
        .teams()
        .get(usize::from(state.active_turn_team().0))
        .map(|team| team.team_type)
        .unwrap_or(TeamKind::None);

    if grid.x < 0
        || grid.y < 0
        || grid.x >= max_core::geo::MAP_WIDTH
        || grid.y >= max_core::geo::MAP_HEIGHT
    {
        return CursorId::Hand;
    }

    // `GameManager_GetWindowCursor` (`game_manager.cpp:4289-4302`): while the
    // rectangle selection is dragged (`RenderState == 2`) the window cursor is the
    // hand, regardless of the unit that was selected at the press.
    if app.hud().multi_select_frame().is_some() {
        return CursorId::Hand;
    }

    // Owner rule: with no unit in focus the pointer over the map is the plain hand
    // (`HANDPTR`), not the "no-go" sign of the oracle's `SelectedUnit == nullptr`
    // arm (`game_manager.cpp:4305-4335`). A stale id (the unit died) is the same
    // "nothing selected" case.
    let Some(selected_id) = app.hud().selected else {
        return CursorId::Hand;
    };
    let Some(selected) = state.unit(selected_id) else {
        return CursorId::Hand;
    };

    // `GameManager_GetWindowCursor` (`game_manager.cpp:4245-4256`): a passed turn
    // or a foreign active team shows `FRND_PTR`/`UNIT_NGO`. The passed-turn test is
    // the local team's `finished_turn` (`panels::end_turn_turn_passed`), not the
    // `GAME_STATE_9_END_TURN` phase: a peer's packet 06 enters that phase in
    // `TurnBased` (`remote.cpp:1949`) while the local turn is still open, and the
    // cue of a turn that is not over must not hide the local player's own cursor.
    if crate::panels::end_turn_turn_passed(state) || active_kind != TeamKind::Player {
        return if team_unit.is_some() {
            CursorId::Friend
        } else {
            CursorId::UnitNoGo
        };
    }

    // C++ branch 3: the unit does not accept orders.
    let not_ready = matches!(
        selected.orders,
        UnitOrder::Fire
            | UnitOrder::Explode
            | UnitOrder::Disable
            | UnitOrder::AwaitDisableUnit
            | UnitOrder::AwaitStealUnit
            | UnitOrder::Load
            | UnitOrder::AwaitScaling
    ) || selected.state == UnitOrderState::Destroy
        || (matches!(
            selected.orders,
            UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack
        ) && selected.state != UnitOrderState::ExecutingOrder)
        || selected.team != player_team;

    if not_ready {
        if Some(selected.id) == team_unit_id && selected.orders != UnitOrder::Disable {
            return CursorId::UnitNoGo;
        }

        if let Some(team_unit) = team_unit {
            if selected.unit_list == team_unit.unit_list && selected.orders != UnitOrder::Idle {
                return CursorId::UnitNoGo;
            }
        }

        return if team_unit.is_some_and(|unit| unit.flags & unit_flags::GROUND_COVER == 0) {
            CursorId::Friend
        } else {
            CursorId::UnitNoGo
        };
    }

    if is_group_order_interrupted(state, selected) {
        if let Some(team_unit) = team_unit {
            if team_unit.unit_list == selected.unit_list && selected.orders != UnitOrder::Idle {
                return CursorId::UnitNoGo;
            }
        }

        return if team_unit.is_some_and(|unit| unit.flags & unit_flags::GROUND_COVER == 0) {
            CursorId::Friend
        } else {
            CursorId::UnitNoGo
        };
    }

    if matches!(
        selected.orders,
        UnitOrder::Build | UnitOrder::AwaitTapePositioning
    ) && (selected.is_ground() || selected.is_amphibious())
    {
        return builder_unit_cursor(state, player_team, selected, grid, team_unit);
    }

    if selected.orders == UnitOrder::Idle {
        return air_unit_cursor(state, player_team, selected, grid, team_unit);
    }

    if selected.state == UnitOrderState::ExecutingOrder {
        if let Some(enemy) = get_enemy_unit(state, player_team, grid, unit_flags::SELECTABLE) {
            if let Some(enemy) = state.unit(enemy) {
                if enemy.unit_type != UnitType::Connector
                    && (enemy.flags & unit_flags::GROUND_COVER == 0
                        || matches!(enemy.unit_type, UnitType::LandMine | UnitType::SeaMine))
                    && state.is_valid_attack_target(selected, enemy)
                {
                    let result =
                        military_cursor(state, selected, grid, cursor_mode, targeting_mode);

                    if result != CursorId::UnitNoGo || team_unit.is_none() {
                        return result;
                    }
                }
            }
        }
    }

    if targeting_mode {
        if Some(selected.id) == team_unit_id {
            return CursorId::Friend;
        }

        if selected.shots == 0 {
            return CursorId::UnitNoGo;
        }

        let range = selected
            .base_values
            .get_attribute(max_core::unit_values::ATTRIB_RANGE);

        if !state.is_within_attack_range(selected, grid, range) {
            return CursorId::UnitNoGo;
        }

        if let Some(team_unit) = team_unit {
            if !state.is_valid_attack_target(selected, team_unit) {
                return CursorId::UnitNoGo;
            }
        }

        // `Cursor_DrawAttackPowerCursor` in the SDL layer (the attack power bar).
        return CursorId::Enemy;
    }

    if enter_mode {
        if Some(selected.id) == team_unit_id {
            return CursorId::Friend;
        }

        return if state.get_receiver_unit(selected, grid).is_some() {
            CursorId::UnitGo
        } else {
            CursorId::UnitNoGo
        };
    }

    // The class selects the cursor branch (`Environment` + shape); the order is 1:1 C++.
    if selected.is_air() {
        // Loading: a transport in `load` mode (`CURSOR_ARROW_SW`) with room.
        if cursor_mode == crate::unitmenu::CURSOR_LOAD
            && selected.state == UnitOrderState::ExecutingOrder
            && i32::from(selected.storage)
                < selected
                    .base_values
                    .get_attribute(max_core::unit_values::ATTRIB_STORAGE)
        {
            let land = state
                .get_team_unit_by_environments(
                    grid,
                    player_team,
                    &[Environment::Ground, Environment::Amphibious],
                )
                .and_then(|id| state.unit(id));

            if let Some(land) = land {
                if land.orders != UnitOrder::Clear
                    && land.orders != UnitOrder::Build
                    && state
                        .get_team_unit_by_environments(grid, player_team, &[Environment::Air])
                        .is_none()
                {
                    return CursorId::Load;
                }
            }
        }

        // An aircraft may enter a cell with an own ground/water unit or an own
        // building — it hovers above it (manual "park in any square",
        // `manual.txt:3365-3367`; `Access_IsAccessible` blocks air only with
        // air, `access.cpp:131-137`), so the cursor is the move cursor there.
        // `CURSOR_FRIEND` stays for an own **aircraft** in the cell (air over air
        // is blocked), for the aircraft's own cell (the click is the unit menu)
        // and for every active cursor mode (`targeting_mode`/`enter_mode` were
        // handled above; the load arm of the C++ branch is above this one too).
        let own_cell_is_move = team_unit.is_some_and(|unit| {
            unit.unit_type == UnitType::LandingPad
                || unit.flags & unit_flags::GROUND_COVER != 0
                || (cursor_mode == 0 && crate::hud::air_hovers_over_own(selected, unit))
        });

        if own_cell_is_move {
            return if app.shift_pressed() {
                CursorId::Way
            } else {
                CursorId::UnitGo
            };
        }

        // Owner rule: an **armed** aircraft over a visible enemy offers the
        // attack (`CURSOR_ENEMY` in range, `CURSOR_FAR_TARGET` otherwise) instead
        // of the hover move; `Manual` (`disabled_reaction_fire`) and non-combat
        // aircraft keep `CURSOR_UNIT_GO`. The owner's rule uses the combat flag
        // (`UnitInfo::weapon == 2`, `unitinfo.cpp:304-308`) where the raw C++
        // air arm (`game_manager.cpp:4441-4464`) would fall back to a move.
        if team_unit.is_none()
            && get_enemy_unit(state, player_team, grid, unit_flags::SELECTABLE).is_some_and(
                |enemy| crate::hud::air_attacks_foreign_unit(state, selected.id, enemy),
            )
        {
            let range = selected
                .base_values
                .get_attribute(max_core::unit_values::ATTRIB_RANGE);

            return if state.is_within_attack_range(selected, grid, range) {
                CursorId::Enemy
            } else {
                CursorId::FarTarget
            };
        }

        return if team_unit.is_some() {
            CursorId::Friend
        } else if app.shift_pressed() {
            CursorId::Way
        } else {
            CursorId::UnitGo
        };
    }

    if selected.is_ground() || selected.is_sea() || selected.is_amphibious() {
        return unit_action_cursor(
            state,
            player_team,
            selected,
            grid,
            team_unit,
            app.shift_pressed(),
            cursor_mode,
        );
    }

    if !selected.is_mobile() {
        // Loading into a building (`CURSOR_ARROW_SW` = `load` mode).
        if cursor_mode == crate::unitmenu::CURSOR_LOAD
            && i32::from(selected.storage)
                < selected
                    .base_values
                    .get_attribute(max_core::unit_values::ATTRIB_STORAGE)
        {
            // C++ bits: `Depot`/`Barracks` — `MOBILE_LAND_UNIT` (land +
            // amphibians), `Hangar` — `MOBILE_AIR_UNIT`, `Dock` —
            // `MOBILE_SEA_UNIT` (sea + amphibians).
            let (environments, only_special): (&[Environment], bool) = match selected.unit_type {
                UnitType::Depot => (&[Environment::Ground, Environment::Amphibious], false),
                UnitType::Hangar => (&[Environment::Air], false),
                UnitType::Dock => (&[Environment::Sea, Environment::Amphibious], false),
                UnitType::Barracks => (&[Environment::Ground, Environment::Amphibious], true),
                _ => (&[], false),
            };

            if !environments.is_empty() {
                let candidate = state
                    .get_team_unit_by_environments(grid, player_team, environments)
                    .and_then(|id| state.unit(id));

                if let Some(candidate) = candidate {
                    let special = matches!(
                        candidate.unit_type,
                        UnitType::Infiltrator | UnitType::Infantry
                    );

                    let ready = if selected.unit_type == UnitType::Barracks {
                        special
                    } else {
                        ready_to_take_orders(state, candidate)
                    };

                    let sea_ok = selected.unit_type != UnitType::Dock
                        || !(candidate.is_ground() || candidate.is_amphibious());

                    if ready && sea_ok && (!only_special || special) {
                        return CursorId::Load;
                    }
                }
            }
        }

        if cursor_mode != 0 {
            let target = state
                .get_team_unit(grid, player_team, unit_flags::SELECTABLE)
                .and_then(|id| state.unit(id));

            if let Some(target) = target {
                if is_valid_transfer_target(state, target, selected) {
                    match cursor_mode {
                        crate::unitmenu::CURSOR_TRANSFER => {
                            let cargo = max_core::victory::cargo_type_of(selected.unit_type);

                            if max_core::victory::cargo_type_of(target.unit_type) == cargo
                                && target.orders != UnitOrder::Clear
                                && target.orders != UnitOrder::Build
                            {
                                return CursorId::Transfer;
                            }
                        }
                        crate::unitmenu::CURSOR_RELOAD => {
                            if i32::from(target.ammo)
                                < target
                                    .base_values
                                    .get_attribute(max_core::unit_values::ATTRIB_AMMO)
                            {
                                return CursorId::Reload;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        return if team_unit.is_some() {
            CursorId::Friend
        } else {
            CursorId::UnitNoGo
        };
    }

    CursorId::UnitNoGo
}

/// Grid of the map under a window point of the match — the conversion of
/// `GameManager_ProcessInput` (`game_manager.cpp:6359-6468`, `screen_to_map` +
/// `WindowManager_ScreenToMap`), shared by [`session_cursor`] and the
/// attack-power bar ([`attack_power_under_cursor`]).
///
/// `None` — the point is not on the map (`screen_to_map` fails: panels, chrome,
/// outside the map window).
pub fn cursor_grid<D: max_core::universe::Dispatcher>(
    app: &crate::App<D>,
    mouse: Option<(i32, i32)>,
) -> Option<Point> {
    let (x, y) = mouse?;
    let (map_x, map_y) = crate::panels::screen_to_map(x, y)?;
    let viewport = crate::panels::map_viewport(app.viewport());
    let (grid_x, grid_y) = viewport.screen_to_grid(map_x, map_y);

    Some(Point::new(grid_x, grid_y))
}

/// Cursor for a window point in the match — `GameManager_ProcessInput`
/// (`game_manager.cpp:6359-6468`): menu/panel/minimap — `HANDPTR`
/// (`Cursor_GetDefaultWindowCursor`), map — [`window_cursor`].
///
/// Before the map table there are two port branches that C++ does not have in this
/// form: the help mode (`HelpMenu_Menu`, `helpmenu.cpp:318`) and the build site
/// ghost (`GameManager_TempTape`; in C++ it is handled by
/// `GameManager_GetBuilderUnitCursor`/`SELECT_SITE`, in the port — [`crate::buildsite`],
/// where the builder is frozen by the `SELECT_SITE` order and the tape is a UI ghost).
pub fn session_cursor<D: max_core::universe::Dispatcher>(
    app: &crate::App<D>,
    mouse: Option<(i32, i32)>,
) -> (CursorId, usize) {
    let Some((x, y)) = mouse else {
        return (CursorId::Hand, 0);
    };

    // Help mode (`HelpMenu_Menu`): `Cursor_SetCursor(CURSOR_HELP)`
    // (`helpmenu.cpp:318`).
    if app.help_mode().is_some() {
        return (CursorId::Help, 0);
    }

    // An open window (popup command menu, modal menu) is a window: `HANDPTR` over
    // its actionable elements (`Cursor_GetDefaultWindowCursor`, `cursor.cpp:57-73`),
    // the "no" sign over the elements that cannot be activated.
    if let Some(cursor) = open_window_cursor(app, x, y) {
        return (cursor, 0);
    }

    if crate::panels::panel_button_at(x, y).is_some() || max_render::layout::MINIMAP.contains(x, y)
    {
        return (CursorId::Hand, 0);
    }

    // `WINDOW_CORNER_FLIC` — the unit portrait. It is a window of the match, and
    // `Cursor_GetDefaultWindowCursor` (`cursor.cpp:63-73`) maps every window but the
    // map and the scroll strips to `HANDPTR`; the corner flic is
    // `WINDOW_CORNER_FLIC` (index 6 of `window_manager.hpp:30-91`), whose entry in
    // `Cursor_DefaultWindowCursorLut` is `CURSOR_HAND`. The window is interactive:
    // its top 14 px is the `Gamemanager_FlicButton` rename strip
    // (`game_manager.cpp:4088-4092`, `:3992-4030`) and a left click below it
    // toggles the FLC playback (`:6637-6642`), so the pointer over the portrait is
    // the hand, not the "forbidden" sign of a non-interactive display.
    if app.chrome_active() && max_render::layout::CORNER_FLIC.contains(x, y) {
        return (CursorId::Hand, 0);
    }

    // Procedural HUD buttons of the fallback frame (no `FRAMEPIC` chrome).
    let (width, height) = app.viewport().screen();
    if crate::hud::hud_button_at(width, height, x, y).is_some() {
        return (CursorId::Hand, 0);
    }

    let Some(grid) = cursor_grid(app, mouse) else {
        // Not the map and not a control of the panel: a non-interactive window area
        // (`STAT_WINDOW`, the message log, the coordinates, the turn counter, the
        // frame). `Cursor_GetDefaultWindowCursor` (`cursor.cpp:63-73`,
        // `Cursor_DefaultWindowCursorLut`) maps **every** window except
        // `WINDOW_MAIN_MAP` (index 38 — `CURSOR_MAP`) and the scroll strips
        // (`WINDOW_SCROLL_*` — the arrows) to `CURSOR_HAND`, so the pointer over such
        // an area is the blue hand of the original, not the "forbidden" sign. The
        // forbidden cursor stays where the oracle shows it: an inactive popup item
        // ([`open_window_cursor`]) and an impossible order on the map
        // ([`window_cursor`]).
        return (CursorId::Hand, 0);
    };

    // The build site selection mode is more important than hovering over units:
    // `GameManager_GetBuilderUnitCursor` returns `CURSOR_MAP2`/`UNIT_NO_GO`.
    if let Some(site) = app.build_site() {
        let anchor = site.anchor_at(app.state_ref(), grid);
        let valid = site.is_valid_at(app.state_ref(), anchor, grid);

        return (cursor_for_context(CursorContext::BuildSite { valid }), 0);
    }

    (window_cursor(app, grid), 0)
}

/// Cursor over an open UI window — `Cursor_GetDefaultWindowCursor`
/// (`cursor.cpp:57-73`: every window maps to `HANDPTR`, only the map and the scroll
/// strips have their own cursors).
///
/// `None` — the point is over no open window (the map/panel logic decides).
///
/// The command popup (`GameManager_PopupButtons`) hangs **over the map window**, so
/// without this branch its buttons got the map cursor instead of the hand; and an
/// item that cannot be picked (`UnitMenuItem::enabled == false`, e.g. `build` for a
/// building) shows the forbidden cursor, which is exactly the playtest complaint
/// "no hand over the clickable buttons / no forbidden look over the inactive ones".
pub(crate) fn open_window_cursor<D: max_core::universe::Dispatcher>(
    app: &crate::App<D>,
    x: i32,
    y: i32,
) -> Option<CursorId> {
    if let Some(menu) = app.unit_menu() {
        if menu.rect.contains(x, y) {
            return Some(match menu.item_at(x, y) {
                Some(index) => match menu.items.get(index) {
                    Some(item) if item.enabled => CursorId::Hand,
                    Some(_) => CursorId::UnitNoGo,
                    None => CursorId::Hand,
                },
                // The popup margin — a window area, not a control.
                None => CursorId::Hand,
            });
        }
    }

    // Modal menus opened from the match: `AbstractMenu` calls
    // `Cursor_SetCursor(CURSOR_HAND)` in its constructor (`menu.cpp:469`).
    let modal_open = app.build_menu().is_some()
        || app.upgrade_menu().is_some()
        || app.research_menu().is_some()
        || app.alloc_menu().is_some()
        || app.transfer_menu().is_some()
        || app.unit_stats().is_some()
        || app.self_destruct().is_some()
        || app.pause_dialog().is_some()
        || app.save_load().is_some()
        || app.preferences_dialog().is_some()
        || app.help_screen().is_some();

    modal_open.then_some(CursorId::Hand)
}
