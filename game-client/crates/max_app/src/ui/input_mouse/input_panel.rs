//! Panel button handling of the session input.
//!
//! Split from `input_mouse` under HR-2.2; behaviour-neutral.

use super::*;

/// 1:1 panel button: End Turn, toggles, minimap, menu.
///
/// Zoom `+`/`−` are **not** handled here: the original chrome acts on the release
/// (`GameManager_ProcessInput`, `game_manager.cpp:6645-6679`) — see
/// [`session_panel_zoom_release`]. The zoom slider is not a `GNW` button either and
/// acts on the press (`:6651`).
pub(crate) fn session_panel_button<D: Dispatcher>(
    app: &mut App<D>,
    button: PanelButton,
    x: i32,
) -> Transition
where
    App<D>: SessionLocal,
{
    // The zoom pair has no press action and no `MBUTT0` sound (`game_manager.cpp:6645-6679`).
    if matches!(button, PanelButton::ZoomPlus | PanelButton::ZoomMinus) {
        return Transition::None;
    }

    // Panel buttons — `PlaySfx(MBUTT0)` (`game_manager.cpp:5446/5692/5713`).
    app.play_sfx(Sfx::Button);

    match button {
        PanelButton::EndTurn => {
            session_end_turn(app);
            return Transition::None;
        }
        PanelButton::Center => {
            if let Some(grid) = app.selected_unit().map(|unit| unit.grid) {
                app.viewport_mut().center_on_grid(grid.x, grid.y);
                app.hud_mut().push_log("Center on selected unit");
            }
            return Transition::None;
        }
        PanelButton::ZoomSlider => {
            let zoom = panels::zoom_from_slider_x(x);
            app.zoom_to(zoom);
            return Transition::None;
        }
        PanelButton::Minimap2x => {
            let current = app.hud().panels.minimap_2x;
            app.hud_mut().panels.minimap_2x = !current;
            return Transition::None;
        }
        PanelButton::MinimapTnt => {
            let current = app.hud().panels.minimap_tnt;
            app.hud_mut().panels.minimap_tnt = !current;
            return Transition::None;
        }
        PanelButton::Play => {
            // `GameManager_MenuClickPlayFlicButton` (`game_manager.cpp:3866-3869`):
            // starts the corner portrait animation of the selected unit.
            app.set_portrait_playing(true);
            app.hud_mut().push_log("Portrait animation: playing");
            return Transition::None;
        }
        PanelButton::Pause => {
            // `GameManager_MenuClickPauseFlicButton` (`game_manager.cpp:3871-3874`):
            // stops the portrait animation. This is **not** the match pause —
            // the original pauses a local match with `P`/`Alt+P`.
            app.set_portrait_playing(false);
            app.hud_mut().push_log("Portrait animation: paused");
            return Transition::None;
        }
        PanelButton::Help => {
            // `GameManager_MenuClickHelpButton` → `HelpMenu_Menu("GAME_SCREEN_SETUP")`
            // (`WINDOW_MAIN_MAP`); `?`/Shift+/ in game does the same.
            app.open_help(HelpSection::GameScreen);
            app.hud_mut().push_log("Help: game screen");
            return Transition::None;
        }
        PanelButton::Preferences => {
            // `GameManager_MenuClickPreferencesButton` (`game_manager.cpp:3918`)
            // → `menu_preferences_window` (`OptionsMenu`, `PREFSPIC`).
            if app.open_preferences() {
                app.hud_mut().push_log("Preferences");
            } else {
                app.hud_mut()
                    .push_log("Preferences: close the open dialog first");
            }
            return Transition::None;
        }
        PanelButton::Files => {
            // `GameManager_MenuClickFileButton` (`Alt+F`) — the V70 window.
            app.open_save_menu(app.session_channel());
            return Transition::None;
        }
        PanelButton::Reports => {
            // `GameManager_MenuClickReportButton` (`game_manager.cpp:3792-3798`):
            // `ReportMenu_Menu()` over the disabled main menu.
            if app.open_reports() {
                app.hud_mut().push_log("Reports");
            } else {
                app.hud_mut().push_log("Reports: no data");
            }
            return Transition::None;
        }
        PanelButton::Lock => {
            // `GameManager_MenuClickLockButton` (`game_manager.cpp:3773-3790`):
            // toggle the latch, pin the selected enemy, and enable both radii when
            // neither is showing (`:3784-3787`).
            let enabled = !app.hud().panels.lock;
            app.hud_mut().panels.lock = enabled;

            let player = app.player_team();
            if enabled {
                if let Some(id) = app.hud().selected {
                    let enemy = app
                        .state_ref()
                        .unit(id)
                        .is_some_and(|unit| unit.team != player);

                    if enemy && !app.hud().locked_units.contains(&id) {
                        app.hud_mut().locked_units.push(id);
                    }
                }

                if !app.hud().panels.scan && !app.hud().panels.range {
                    app.hud_mut().panels.scan = true;
                    app.hud_mut().panels.range = true;
                    app.hud_mut().push_log("Scan and Range: on");
                }
            }

            app.hud_mut()
                .push_log(format!("Lock: {}", if enabled { "on" } else { "off" }));
            return Transition::None;
        }
        PanelButton::Chat => {
            // `GameManager_MenuClickChatGoalButton` (`game_manager.cpp:3898-3916`):
            // a network game opens the `CHATWNDO` window; a single-player mission
            // with a description opens the goal box in a modal. An empty description
            // shows nothing (the same branch in the oracle).
            if app.session_channel().is_lockstep() {
                if app.open_chat_menu() {
                    app.hud_mut().push_log("Chat");
                } else {
                    app.hud_mut().push_log("Chat: the window is already open");
                }
            } else {
                app.open_goal_dialog();
            }
            return Transition::None;
        }
        PanelButton::Prev | PanelButton::Done | PanelButton::Next => {
            // The screens of these buttons are not ported yet (items C/E of the plan).
            app.hud_mut()
                .push_log(format!("{button:?}: screen is not ported yet"));
            return Transition::None;
        }
        _ if button.is_toggle() => {
            let enabled = app.hud_mut().panels.toggle(button);
            let caption = button.caption().unwrap_or("toggle");
            app.hud_mut()
                .push_log(format!("{caption}: {}", if enabled { "on" } else { "off" }));
            return Transition::None;
        }
        _ => {}
    }

    Transition::None
}
