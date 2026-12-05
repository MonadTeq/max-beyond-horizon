//! Input of the build menu and the build site.
//!
//! Split from `input_menus` under HR-2.2; behaviour-neutral.

use super::*;

/// Input in the open `BuildMenu` (modal screen P2).
///
/// `Done`/Enter — `Build()`: the order goes as `Command::Order` with `PayloadP4`
/// (packet 08) — applied locally immediately, in the network it goes to the HUD queue.
/// `Cancel`/Esc — close without an order.
pub(crate) fn session_build_menu_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    let action = app.build_menu_input(event);

    match action {
        Some(crate::buildmenu::BuildMenuAction::Commit) => {
            if let Some(line) = app.commit_build_menu(app.session_channel()) {
                app.hud_mut().push_log(line);
            }
            // `UnitsManager_Popup_OnClick_Build` → `GameManager_AutoSelectNext`
            // (`units_manager.cpp:825-826`): after a construction order C++ clears
            // the selection from the builder if it is no longer interactive.
            app.auto_select_after_order();
        }
        Some(crate::buildmenu::BuildMenuAction::PathBuild) => {
            if let Some(line) = app.commit_build_menu_path(app.session_channel()) {
                app.hud_mut().push_log(line);
            }
            app.auto_select_after_order();
        }
        Some(crate::buildmenu::BuildMenuAction::Close) => {
            app.close_build_menu();
            app.hud_mut().push_log("Build cancelled");
        }
        _ => {}
    }

    Transition::None
}

/// Input in the build site selection mode (`ORDER_STATE_SELECT_SITE`).
///
/// Repeats C++:
/// * **mouse move** — `GameManager_GetBuilderUnitCursor`: the tape ghost
///   is moved under the cursor (the 2×2 anchor is one of the four covering the
///   builder's cell), the window cursor becomes `CURSOR_MAP2`/`CURSOR_UNIT_NO_GO`;
///   the builder itself is already frozen by the `SELECT_SITE` order;
/// * **LMB on the map** — `GameManager_PathBuild`: the site cell goes into the
///   `ORDER_BUILD`/`INIT` packet (`move_to`); on an invalid cell C++
///   (`CURSOR_UNIT_NO_GO` → `ManagePlayerAction`) cancels the selection and the
///   builder's prior orders are restored;
/// * **RMB on the map / Esc** — cancel (`GameManager_SelectBuildSite`): the site is
///   not placed and the prior orders are restored.
///
/// `None` — the event is not ours (a click on a panel/a key other than Esc): the caller
/// will handle it the usual way, like C++ with the main menu enabled.
pub(crate) fn session_build_site_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
    chrome: bool,
) -> Option<Transition>
where
    App<D>: SessionLocal,
{
    // The map cell under the frame point — the same projection as for regular clicks
    // (`session_map_left_click`: `screen_to_map` with chrome).
    let grid_at = |app: &App<D>, x: i32, y: i32| -> Option<max_core::geo::Point> {
        let (gx, gy) = if chrome {
            let (map_x, map_y) = panels::screen_to_map(x, y)?;
            app.map_viewport().screen_to_grid(map_x, map_y)
        } else {
            app.viewport().screen_to_grid(x, y)
        };

        Some(max_core::geo::Point::new(gx, gy))
    };

    match event {
        InputEvent::MouseMove(x, y) => {
            app.hud_mut().mouse_position = Some((x, y));

            if let Some(grid) = grid_at(app, x, y) {
                if let Some(mut site) = app.build_site.take() {
                    site.update_cursor(app.state_ref(), grid);
                    app.build_site = Some(site);
                }
            }

            // Then the usual movement handling (panel label, coordinates).
            None
        }
        InputEvent::MouseClick(x, y) => {
            let grid = grid_at(app, x, y)?;
            let valid = match app.build_site.take() {
                Some(mut site) => {
                    site.update_cursor(app.state_ref(), grid);
                    let valid = site.valid(app.state_ref());
                    app.build_site = Some(site);
                    valid
                }
                None => false,
            };

            let line = if valid {
                // `GameManager_PathBuild` (`game_manager.cpp:4569`): the voice
                // `V_M049`, then `UnitsManager_StartBuild`.
                app.play_sfx(Sfx::Done);
                app.play_sfx(Sfx::BuildSitePlaced);
                app.confirm_build_site(app.session_channel())
            } else {
                // C++: `CURSOR_UNIT_NO_GO` → `GameManager_ManagePlayerAction` —
                // the selection is canceled entirely.
                app.play_sfx(Sfx::Cancel);
                app.cancel_build_site(app.session_channel())
                    .map(|line| format!("{line} (invalid cell {},{} )", grid.x, grid.y))
            };

            if let Some(line) = line {
                app.hud_mut().push_log(line);
            }
            apply_session_orders(app);

            Some(Transition::None)
        }
        InputEvent::RightClick(x, y) => {
            // RMB on the map cancels the build-site selection; on a panel — the usual handling.
            grid_at(app, x, y)?;

            if let Some(line) = app.cancel_build_site(app.session_channel()) {
                app.hud_mut().push_log(line);
            }

            Some(Transition::None)
        }
        InputEvent::Key(Key::Escape) => {
            if let Some(line) = app.cancel_build_site(app.session_channel()) {
                app.hud_mut().push_log(line);
            }

            Some(Transition::None)
        }
        _ => None,
    }
}
