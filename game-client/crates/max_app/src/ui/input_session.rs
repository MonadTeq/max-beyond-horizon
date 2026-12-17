//! Session input: the main dispatcher, modal events and exit dialogs.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

// The `input_session` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::input_session::*` paths are unchanged.
mod goal_dialog;
mod input_modal;

pub(crate) use self::chat_build::session_chat_window;
pub(crate) use self::chat_build::session_quick_build;
mod chat_build;

// Re-exports of the moved items keep the crate paths unchanged.
pub(crate) use self::input_modal::desync_menu_control;
pub(crate) use self::input_modal::exit_dialog_control;
pub(crate) use self::input_modal::gnw_modal_event;
pub(crate) use self::input_modal::pause_dialog_control;
pub(crate) use self::input_modal::save_confirm_control;

/// Input inside a session: map, HUD, orders (M4.3).
///
/// Works with [`App`] directly (not via [`Screen`]): selection and orders
/// live in [`crate::hud::HudState`], which needs access to `GameState` and
/// the camera. A pure function: no network, no SDL, no time — everything is tested
/// headless.
///
/// * **LMB on an own unit** — selection; a repeated LMB opens the command menu,
///   and with the menu already open the focus moves one step down the unit stack of
///   the cell (cyclically, `GameManager_ClickUnit` → `Access_GetSelectableUnit`);
/// * **LMB on an enemy** — attack order (packet `08`, processor `P3`);
/// * **LMB on a free cell** — the `Paths_RequestPath` route +
///   the line preview + packet `38` (`Command::Move`); the same on a
///   bridge/water-platform/road cell and on a landing pad
///   (`CURSOR_UNIT_GO`, `game_manager.cpp:6685-6745`);
/// * **RMB on an own unit** — `GameManager_UnitSelect` / `UnitStats_Menu`;
/// * **RMB on a free cell** — cancel the order modes (`CURSOR_HIDDEN`), the
///   selection stays; **Esc** cancels (a second Esc — exit the session);
/// * **End Turn** — the same path as the timer (`06` + `52`/`finish_turn`);
/// * **Menu** — exit to the main menu.
///
/// # Chat (M4.4)
///
/// **Enter** or **T** open the input line (`ChatInput`): printable ASCII
/// characters go into the buffer, **Backspace** deletes the last one, **Enter** sends
/// `Command::Chat` (packet **18**), **Esc** closes the input without sending. While
/// the line is open, the mouse and other keys are ignored.
///
/// The immediate/queued difference is not an argument (SDL/UI Stage C2): it is the
/// session capability [`crate::local::SessionLocal::session_channel`], derived from
/// the dispatcher — a local match applies through `apply_now` and ticks in the same
/// frame, a lockstep match queues for `net::flush_hud_orders` → `submit`.
pub fn handle_session_input<D: Dispatcher>(app: &mut App<D>, event: InputEvent) -> Transition
where
    App<D>: SessionLocal,
{
    let (width, height) = app.viewport().screen();
    let chrome = app.chrome_active();

    // The window layer sends the double-click marker **before** the press it
    // belongs to: remember it and wait for that press. A marker is not a click —
    // it must not arm a button, open a screen or reach a modal on its own.
    if let InputEvent::MouseDoubleClick(x, y) = event {
        app.note_double_click(x, y);

        return Transition::None;
    }

    // The QoL flag of this press: a real double click is two left presses at the
    // same place no more than 500 ms apart (SDL `button.clicks >= 2`, or the
    // fallback detector). A plain repeated click keeps the oracle's command menu.
    let double_click = match event {
        InputEvent::MouseClick(x, y) => app.take_double_click(x, y),
        _ => false,
    };

    // Mouse for edge camera scrolling (`Preferences`: `click_scroll`):
    // `GameManager_ProcessInput` remembers the position and buttons between frames.
    match event {
        InputEvent::MouseMove(x, y) => {
            app.note_mouse_move(x, y);
            app.track_button_pointer(x, y);
        }
        InputEvent::MouseClick(x, y) => {
            app.note_mouse_click(x, y);
            // GNW press state: the pressed picture appears now, the action runs on
            // the release over the same button (`press::released_in`).
            app.note_button_press(x, y);
            // Every press starts a fresh `GameManager_RenderState`: the rectangle
            // selection is armed only by a press that reaches the map
            // (`game_manager.cpp:6487-6492`). A press consumed by a panel, a popup or
            // a modal window drops a stale frame, so a later release cannot turn it
            // into a box selection.
            app.hud_mut().multi_select = None;
        }
        InputEvent::MouseRelease(x, y) => app.release_button_press_at(x, y),
        _ => {}
    }

    // Desync popup (`DesyncMenu`, `desyncmenu.cpp`) — the topmost modal: a CRC-45
    // mismatch has already stopped the lockstep loop between turns, so nothing else
    // may receive input while the player decides. `Restart` is remembered for the
    // session driver (packet 51 + restart), `Quit` returns to the main menu.
    if app.desync_menu().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| desync_menu_control(app, x, y)) else {
            return Transition::None;
        };

        return match app.desync_input(event) {
            crate::desyncmenu::DesyncChoice::Quit => Transition::LeaveSession,
            crate::desyncmenu::DesyncChoice::Restart | crate::desyncmenu::DesyncChoice::None => {
                Transition::None
            }
        };
    }

    // Mission-goal modal (`GameManager_MenuClickChatGoalButton` → the modal
    // `MessageBox` → `DialogMenu::Run`): it consumes the input before the
    // quick-build shortcuts, pause and the map/panels.
    if app.goal_dialog().is_some() {
        return goal_dialog::session_goal_input(app, event);
    }

    // Debug quick-build panel/preview (`QWKBUILD`, `QuickBuild_Menu`) and the
    // `Alt+Z` entry (`game_manager.cpp:5552-5564`).
    if let Some(transition) = session_quick_build(app, event) {
        return transition;
    }

    // `Alt+P` — `PauseMenu_Menu` (`game_manager.cpp:5542`): the "Game Paused" dialog
    // over everything, local match ticks stop.
    if matches!(event, InputEvent::Key(Key::Alt('p' | 'P'))) {
        if app.pause_dialog().is_some() {
            return Transition::None;
        }
        if app.local_active() && app.open_pause_dialog() {
            app.hud_mut().push_log("Paused");
        }
        return Transition::None;
    }

    if app.pause_dialog().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| pause_dialog_control(app, x, y)) else {
            return Transition::None;
        };

        return session_pause_input(app, event);
    }

    // Match-exit confirmation (`OKCancelMenu` on `Esc`, `game_manager.cpp:5478`):
    // modal over the match; `Ok` leaves to the main menu, `Cancel`/`Esc`/`Enter`
    // (the owner's default button) return to the match.
    if app.exit_dialog().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| exit_dialog_control(app, x, y)) else {
            return Transition::None;
        };

        return session_exit_dialog_input(app, event);
    }

    // Quick save/load `OKCancelMenu` (`okcancelmenu.cpp`, C++ `GameManager_SaveLoadGame`):
    // modal over the game; `Enter` — confirm, `Esc` — cancel.
    if app.save_confirm().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| save_confirm_control(app, x, y)) else {
            return Transition::None;
        };

        return session_save_confirm_input(app, event);
    }

    // M-HS: the turn-transition window is modal — like `DialogMenu::Run()` in C++, it
    // accepts only confirmation (a click on `OK`, Enter, Esc). The mouse moves
    // (button highlight), everything else is ignored, including chat and orders.
    if app.local_notice().is_some() {
        return match event {
            InputEvent::Key(Key::Enter) | InputEvent::Key(Key::Escape) => {
                app.local_acknowledge_turn();
                Transition::None
            }
            InputEvent::MouseClick(_x, _y) if crate::hotseat::ok_at(_x, _y) => {
                // GNW: the press only arms the picture.
                Transition::None
            }
            InputEvent::MouseRelease(x, y) if crate::hotseat::ok_at(x, y) => {
                if crate::press::released_in(crate::hotseat::ok_rect_frame()) {
                    app.local_acknowledge_turn();
                }
                Transition::None
            }
            _ => Transition::None,
        };
    }

    // In-game chat window (`ChatMenu`, `CHATWNDO`) — a modal over the map.
    if app.chat_menu().is_some() {
        return session_chat_window(app, event);
    }

    // Modal windows: help (`HelpMenu`) — topmost, then the research
    // screen, then `BuildMenu` (like `GameManager_DisableMainMenu` in C++):
    // the map/panels/chat receive no order input while they are open.
    if app.help_screen().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| help_control(app, x, y)) else {
            return Transition::None;
        };

        return session_help_input(app, event);
    }

    // C++ help mode (`HelpMenu_Menu`): modal, a click on an element with a
    // `help.json` entry opens the window; `Esc`/RMB/`?` disable the mode.
    if app.help_mode().is_some() {
        return session_help_mode_input(app, event);
    }

    // Building self-destruct (`UnitsManager_SelfDestructMenu`) — a modal window
    // over everything, including the command menu (`GameManager_DeinitPopupButtons`
    // is called before opening).
    if app.self_destruct().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| self_destruct_control(app, x, y)) else {
            return Transition::None;
        };

        return session_self_destruct_input(app, event);
    }

    // `Preferences` (`OptionsMenu::Run`, `PREFSPIC`) — a modal dialog: the map and
    // panels receive no input (`GameManager_DisableMainMenu`).
    if app.preferences_dialog().is_some() {
        // The slider is the dialog's press exception: `OptionsMenu` sets the value on
        // the down event and follows the pointer while the left button is held
        // (`optionsmenu.cpp:663-667`, `:486-498`). Every other control is a `GNW`
        // button and acts on the release over the same control.
        let press_on_slider = matches!(event, InputEvent::MouseClick(x, y)
            if preferences_slider_at(app, x, y));

        let forwarded = if press_on_slider {
            Some(event)
        } else {
            gnw_modal_event(event, |x, y| {
                app.preferences_dialog()
                    .and_then(|dialog| dialog.control_at(x, y))
            })
        };

        let Some(event) = forwarded else {
            return Transition::None;
        };

        return session_preferences_input(app, event);
    }

    // Research screen (P7) — modal, like `ResearchMenu::Run`.
    if app.research_menu().is_some() {
        // The topic sliders are `Button::SetPFunc` controls: `GNW` runs the press
        // function while the button is held (`button.c:508-531`), so the press acts at
        // once and the pointer drags the value (`ResearchMenu_OnClick_Slider`).
        let map_area = app.map_rect();
        let press_on_slider = matches!(event, InputEvent::MouseClick(x, y)
            if crate::researchmenu::ResearchMenu::slider_row_at_in(map_area, x, y));

        let forwarded = if press_on_slider {
            Some(event)
        } else {
            gnw_modal_event(event, |x, y| {
                crate::researchmenu::ResearchMenu::control_at_in(map_area, x, y)
            })
        };

        let Some(event) = forwarded else {
            return Transition::None;
        };

        return session_research_menu_input(app, event);
    }

    // Mine extraction allocation (C++ `AllocMenu`, window `ALLOCFRM`) —
    // a modal dialog: the map/panels receive no input.
    if app.alloc_menu().is_some() {
        let Some(event) = gnw_modal_event(event, crate::allocmenu::AllocMenu::control_at) else {
            return Transition::None;
        };

        return session_alloc_menu_input(app, event);
    }

    // X-FER (C++ `TransferMenu`, window `XFERPIC`) — a modal quantity window:
    // `GameManager_DisableMainMenu` around `TransferMenu::Run`.
    if app.transfer_menu().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| {
            app.transfer_menu().and_then(|menu| menu.control_at(x, y))
        }) else {
            return Transition::None;
        };

        return session_transfer_menu_input(app, event);
    }

    if app.build_menu().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| build_menu_control(app, x, y)) else {
            return Transition::None;
        };

        return session_build_menu_input(app, event);
    }

    // Purchasable upgrades screen (P6) — modal, like `UpgradeMenu::Run`.
    if app.upgrade_menu().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| {
            app.upgrade_menu().and_then(|menu| menu.button_at(x, y))
        }) else {
            return Transition::None;
        };

        return session_upgrade_menu_input(app, event);
    }

    // The V70 save/load window (P3) is modal too: while it is open,
    // the map/panels/order chat receive no input (`GameManager_DisableMainMenu`).
    if app.save_load().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| {
            app.save_load().and_then(|menu| menu.button_at(x, y))
        }) else {
            return Transition::None;
        };

        return session_saveload_input(app, event);
    }

    // Reports screen (C++ `ReportMenu`, `REP_FRME`) — a full-screen modal over the
    // disabled main menu (`GameManager_MenuClickReportButton`).
    if app.reports().is_some() {
        return session_reports_input(app, event);
    }

    // Unit statistics window (`UnitStats_Menu`, `STATS`) — a full-screen modal
    // above the command menu; `Esc`/`Enter`/`Done` close it, `?`/`Help` opens
    // `STATS_SETUP` over it (`HelpMenu_Menu` from `UnitStatsMenu::Run`).
    if app.unit_stats().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| unit_stats_control(app, x, y)) else {
            return Transition::None;
        };

        return session_unit_stats_input(app, event);
    }

    // Repair shop slot list (C++ `RepairShopMenu`, `DEPOTFRM`/`HANGRFRM`) — a
    // full-screen modal opened by `activate`: the map/panels receive no input
    // (`GameManager_DisableMainMenu` around `Run`), including the wheel.
    if app.repair_shop().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| repair_shop_control(app, x, y)) else {
            return Transition::None;
        };

        return session_repair_shop_input(app, event);
    }

    // Mouse wheel — `GameManager_ProcessInput` (`game_manager.cpp:6404-6414`).
    // The oracle handles the wheel while `GameManager_IsMainMenuEnabled`, i.e. also
    // over the command popup (`GameManager_DeinitPopupButtons` runs on a real zoom
    // change), but not while a modal `GameManager_DisableMainMenu` window is open —
    // those are checked above and return early.
    if let InputEvent::MouseWheel(notches) = event {
        return session_mouse_wheel(app, notches);
    }

    // Keyboard map zoom — `KP+`/`=` and `KP-`/`-` (`game_manager.cpp:5489-5500`).
    // Like the wheel it runs while `GameManager_IsMainMenuEnabled`, i.e. also over
    // the command popup (a real change closes it, `:1769`), so it sits before the
    // popup block. The chat line and the rename field own the keyboard while they
    // are open (`GameManager_ProcessKey` offers the key to the `TextEdit` first,
    // `:5371-5381`), hence the two guards.
    if !app.hud().chat.is_active() && app.unit_rename().is_none() {
        if let InputEvent::Key(key) = event {
            if let Some(zoom_in) = session_zoom_key(key) {
                return session_keyboard_zoom(app, zoom_in);
            }
        }
    }

    // In-place unit rename (C++ `GameManager_TextEditUnitName`,
    // `game_manager.cpp:5371-5381`): while the field is open every key is offered
    // to the `TextEdit` first — printable input edits, `Backspace` deletes,
    // `Enter` commits (packet 43), `Esc` restores. Mouse events pass through, as
    // in C++ (a map click still gives orders, and a selection change closes the
    // field — `GameManager_MenuUnitSelect`).
    if app.unit_rename().is_some() {
        if let InputEvent::Key(key) = event {
            return session_rename_input(app, key);
        }
    }

    // Selected unit command menu (C++ `GameManager_PopupButtons`) — modal:
    // while it is open, the map/panels/chat receive no orders, and a click outside the menu
    // or Esc closes it (like `GameManager_DeinitPopupButtons`).
    if app.unit_menu().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| unit_menu_control(app, x, y)) else {
            return Transition::None;
        };

        return session_unit_menu_input(app, event, double_click);
    }

    // While the computer moves/a transition runs, orders and selection are impossible:
    // in C++ the map is not redrawn at this time (`game_manager.cpp:1179`),
    // and orders are discarded by `GameManager_ActiveTurnTeam`. A Turn Based
    // network match adds the oracle's per-team law (`App::network_foreign_turn`).
    let blocked = (app.local_active() && app.local_input_blocked()) || app.network_foreign_turn();

    // While the chat line is open (M4.4), the keyboard belongs to it: printable
    // ASCII characters go into the buffer, Backspace/Enter/Esc control the input. The mouse
    // is ignored so that a click during typing does not give an order.
    if app.hud().chat.is_active() {
        return match event {
            InputEvent::Key(key) => session_chat_key(app, key),
            _ => Transition::None,
        };
    }

    // Build site selection mode (`ORDER_STATE_SELECT_SITE`) — a port of
    // `GameManager_GetBuilderUnitCursor`/`PathBuild`/`ManagePlayerAction`:
    // LMB places the site in the cell under the cursor, Esc/RMB cancel. The C++ panels
    // remain enabled at this time, so clicks outside the map go
    // the usual way (`None`). Modal screens and the chat above take precedence.
    if app.build_site().is_some() && !blocked {
        if let Some(transition) = session_build_site_input(app, event, chrome) {
            return transition;
        }
    }

    match event {
        InputEvent::MouseMove(x, y) => {
            if chrome {
                // Panels: label/highlight and the cell under the cursor for the bottom
                // coordinates line.
                app.hud_mut().hover_button = None;
                app.hud_mut().hover_panel = app.panel_button_at(x, y);
                let grid = app.screen_to_map(x, y).and_then(|(map_x, map_y)| {
                    let (grid_x, grid_y) = app.map_viewport().screen_to_grid(map_x, map_y);

                    (grid_x >= 0 && grid_y >= 0 && grid_x < MAP_WIDTH && grid_y < MAP_HEIGHT)
                        .then_some((grid_x, grid_y))
                });

                app.hud_mut().panels.cursor_grid = grid;
            } else {
                app.hud_mut().hover_button = hud::hud_button_at(width, height, x, y);
            }

            // The zoom slider follows the pointer while the left button is held:
            // `GameManager_ProcessInput` runs its `WINDOW_ZOOM_SLIDER_BUTTON` case on
            // every frame with `MOUSE_PRESS_LEFT` (`game_manager.cpp:6651-6672`).
            if chrome && crate::press::held() {
                let pressed_slider = crate::press::origin()
                    .and_then(|(origin_x, origin_y)| app.panel_button_at(origin_x, origin_y));

                if pressed_slider == Some(PanelButton::ZoomSlider) {
                    session_panel_zoom_drag(app, x);

                    return Transition::None;
                }
            }

            // The rectangle selection follows the pointer — `GameManager_GetWindowCursor`
            // (`game_manager.cpp:4280-4303`) sets `RenderState = 2` once the drag
            // passes the 16 px threshold.
            session_multi_select_track(app, x, y, chrome);

            Transition::None
        }
        InputEvent::MouseRelease(x, y) => {
            // GNW buttons run their action on the release **over the pressed**
            // button (`button.c:670-760`); the zoom pair is the same release path
            // through `GameManager_ProcessInput` (`game_manager.cpp:6645-6679`).
            if chrome {
                if let Some(button) = app.panel_button_at(x, y) {
                    // The release belongs to the panel, not to an armed map drag:
                    // the oracle maps the point to another window, so `RenderState`
                    // never turns the release into a box (`:6705-6709`).
                    app.hud_mut().multi_select = None;

                    if crate::press::started_in(app.panel_button_rect(button)) {
                        return match button {
                            PanelButton::ZoomPlus | PanelButton::ZoomMinus => {
                                session_panel_zoom_release(app, button)
                            }
                            _ => session_panel_button(app, button, x),
                        };
                    }

                    // Released over a button that was not pressed: no action.
                    return Transition::None;
                }

                // `WINDOW_CORNER_FLIC` (`game_manager.cpp:6637-6642`): on the left
                // release, a click below the 14 px name strip toggles the FLC
                // playback (`GameManager_PlayFlic`). The top strip is the rename
                // button and is handled on the press.
                let portrait = max_render::layout::CORNER_FLIC;

                if portrait.contains(x, y) && y >= portrait.uly + crate::portrait::NAME_STRIP_HEIGHT
                {
                    let playing = app.toggle_portrait_animation();
                    app.hud_mut().push_log(format!(
                        "Portrait animation: {}",
                        if playing { "playing" } else { "paused" }
                    ));
                    return Transition::None;
                }
            } else if let Some(button) = hud::hud_button_at(width, height, x, y) {
                let layout = hud::hud_layout(width, height);
                let rect = layout.button(button);
                let rect = PixelRect::new(rect.x, rect.y, rect.width, rect.height);

                app.hud_mut().multi_select = None;

                if crate::press::started_in(rect) {
                    return match button {
                        HudButton::EndTurn => {
                            session_end_turn(app);
                            Transition::None
                        }
                        HudButton::Menu => Transition::LeaveSession,
                    };
                }

                return Transition::None;
            }

            // Rectangle selection release (`game_manager.cpp:6513-6525`); a plain
            // click runs the map action here (`:6705-6964`).
            if let Some(transition) = session_multi_select_release(app, x, y, chrome, blocked) {
                return transition;
            }

            Transition::None
        }
        InputEvent::MouseClick(x, y) => {
            if chrome {
                if let Some(button) = app.panel_button_at(x, y) {
                    // The GNW press only arms the `*D` picture; the action runs on
                    // the release. The zoom slider is the oracle's press exception
                    // (`game_manager.cpp:6651`).
                    if button == PanelButton::ZoomSlider {
                        return session_panel_button(app, button, x);
                    }

                    return Transition::None;
                }

                // A press on the map only arms the selection (`:6473-6493`); the
                // map action runs on the release (`:6705-6964`).
                if let Some((map_x, map_y)) = app.screen_to_map(x, y) {
                    let viewport = app.map_viewport();
                    session_map_left_press(app, &viewport, map_x, map_y, double_click);

                    return Transition::None;
                }

                // Panels/minimap are view controls; during a foreign turn the map
                // gives no orders but still supports inspection (manual-run defect 2).
                session_chrome_left_click(app, x, y)
            } else if hud::hud_button_at(width, height, x, y).is_some() {
                // The procedural HUD buttons are GNW buttons as well: act on the
                // release over the pressed one.
                Transition::None
            } else {
                session_left_click(app, width, height, x, y, double_click)
            }
        }
        InputEvent::RightClick(x, y) => {
            // A right click selects/inspects (and opens `UnitStats_Menu`) or cancels
            // a mode — the oracle has no active-team gate on it
            // (`game_manager.cpp:6747-6776`). The minimap right click is an order and
            // stays blocked during a foreign turn.
            if chrome {
                session_chrome_right_click(app, x, y, blocked)
            } else {
                session_right_click(app, x, y)
            }
        }
        // `G`/`Shift+G` (`GNW_KB_KEY_G`/`GNW_KB_KEY_SHIFT_G`) — the grid toggle:
        // `GameManager_MenuClickGridButton(!GameManager_DisplayButtonGrid)`
        // (`game_manager.cpp:5513-5518`), sfx `IGRID0`.
        InputEvent::Key(Key::Char('g' | 'G')) => session_toggle_grid(app),
        // `F`/`Shift+F` (`GNW_KB_KEY_F`/`GNW_KB_KEY_SHIFT_F`) — Find
        // (`game_manager.cpp:5507-5511`): centre the selected unit, otherwise select
        // the next own unit (`GameManager_MenuClickFindButton`, `:3876-3889`).
        InputEvent::Key(Key::Char('f' | 'F')) => session_find(app),
        // `O` — power of the selected unit (the `Power On`/`Power Off` popup in C++;
        // for `RESEARCH` the default topic research is started). The oracle has no
        // `O` caption in the popup, so this stays a client convenience: the oracle's
        // own key for the item is its position (`2`/`7`) or caption initial
        // (`start`/`stop`).
        InputEvent::Key(Key::Char('o' | 'O')) if !blocked => {
            let Some(id) = app.hud().selected else {
                app.hud_mut().push_log("Power: select a unit first");
                return Transition::None;
            };
            let Some(command) = hud::build_power_order(app.state_ref(), id) else {
                app.hud_mut().push_log("Power: unit cannot be powered");
                return Transition::None;
            };
            let label = "Power toggled";
            app.hud_mut().pending.push(command);
            app.hud_mut().push_log(label);
            apply_session_orders(app);
            Transition::None
        }
        // `?` — the C++ help mode (`GNW_KB_KEY_SHIFT_DIVIDE`): the `GAME_SCREEN_SETUP`
        // window over the game (the `HELP_OF` panel does the same).
        InputEvent::Key(Key::Char('?')) if !blocked => {
            app.open_help(HelpSection::GameScreen);
            app.hud_mut().push_log("Help: game screen");
            Transition::None
        }
        // `T` — the chat input line. In the oracle the chat opens from the Chat
        // button (`GameManager_MenuClickChatGoalButton`, `game_manager.cpp:3898`);
        // the key is a client convenience, `Enter` belongs to End Turn below.
        InputEvent::Key(Key::Char('t' | 'T')) if !blocked => {
            app.hud_mut().chat.open();
            app.hud_mut()
                .push_log("Chat: type a message, Enter sends, Esc cancels");
            Transition::None
        }
        // `Enter`/`KP_Enter` — End Turn (`game_manager.cpp:5420-5453`): the same path
        // as the `ENDTRN` button (`GameManager_ResetRenderState` +
        // `GameManager_RefreshOrders`, falling back to
        // `GameManager_MenuClickEndTurnButton`). The oracle requires the active team
        // to be the player's; `Esc`/`?` keep their own branches above/below.
        InputEvent::Key(Key::Enter)
            if !blocked && app.state_ref().active_turn_team() == app.state_ref().player_team() =>
        {
            session_end_turn(app);
            Transition::None
        }
        // `F1` — centre on the last spotted enemy and select it while visible
        // (`GameManager_ProcessKey`, `game_manager.cpp:5574-5590`). The oracle
        // allows it on a foreign turn too, so there is no `!blocked` gate.
        InputEvent::Key(Key::F1) => session_focus_spotted_enemy(app),
        InputEvent::Key(Key::Escape) => {
            if app.hud().selected.is_some() || app.hud().preview.is_some() {
                app.hud_mut().clear_interaction();
                app.hud_mut().push_log("Cancelled");
                Transition::None
            } else if app.open_exit_dialog() {
                // `OKCancelMenu_Menu(_(d2f1))` (`game_manager.cpp:5478`): the
                // window asks before the match is left; only `Ok` leaves.
                app.hud_mut().push_log("Exit to the main menu?");
                Transition::None
            } else {
                Transition::LeaveSession
            }
        }
        // `Alt+F` — the Load/Save game menu (`GameManager_MenuClickFileButton`,
        // `game_manager.cpp:5524-5529`); the `FILES_OF` panel button is the same
        // path. Plain `S`/`L` belong to the unit-command hotkeys below, exactly as in
        // the oracle (saving is `Alt+S`, loading `Alt+L`).
        InputEvent::Key(Key::Alt('f' | 'F')) if !blocked => {
            app.open_save_menu(app.session_channel());
            Transition::None
        }
        // `Alt+S`/`Alt+L` — quick save/load into the last slot: the `OKCancelMenu`
        // confirmation of `GameManager_SaveLoadGame` (`game_manager.cpp:5546-5550`).
        InputEvent::Key(Key::Alt('s' | 'S')) if !blocked => {
            app.quick_save(app.session_channel());
            Transition::None
        }
        InputEvent::Key(Key::Alt('l' | 'L')) if !blocked => {
            app.quick_load(app.session_channel());
            Transition::None
        }
        // `Alt+X` — exit to the main menu after the `OKCancelMenu` confirmation
        // (`game_manager.cpp:5567-5572`): the same dialog as the `Esc` fallback.
        InputEvent::Key(Key::Alt('x' | 'X')) => {
            if app.open_exit_dialog() {
                app.hud_mut().push_log("Exit to the main menu?");
            }
            Transition::None
        }
        // A printable key that is not a global shortcut — the unit command keys.
        // `GameManager_ProcessKey`'s `default:` arm calls
        // `GameManager_ProcessPopupMenuInput` (`game_manager.cpp:5808-5809`), which
        // also works with the popup **closed**: it builds the item list on the fly and
        // calls the item. This is how `S`/`8` reach sentry, `A`/`3` attack, `B`/`1`
        // build, `E`/`5` enter, `D`/`9` done, `L`/`2` load, etc.
        InputEvent::Key(Key::Char(character)) if !blocked && app.build_site().is_none() => {
            // A matched item plays `KCARG0` (`game_manager.cpp:2689`).
            if let Some(line) = app.unit_command(character) {
                app.play_sfx(Sfx::Click);
                app.hud_mut().push_log(line);
                apply_session_orders(app);
            } else {
                // No popup item carries this key: the client conveniences of the
                // earlier builds remain (`B` — BuildMenu, `U` — UpgradeMenu,
                // `R` — ResearchMenu, `P` — pause). They never shadow an oracle
                // item — the item branch above runs first.
                session_client_shortcut(app, character);
            }
            Transition::None
        }
        InputEvent::Key(_) => Transition::None,
        // The double-click marker is consumed at the top of the session input; the arm
        // keeps the match exhaustive.
        InputEvent::MouseDoubleClick(..) => Transition::None,
        // The wheel is handled above (before the command popup), so it never
        // reaches this match; the arm keeps the match exhaustive.
        InputEvent::MouseWheel(_) => Transition::None,
    }
}

/// Input in the self-destruct dialog (`UnitsManager_SelfDestructMenu`).
///
/// The window is modal: `Arm`/`Enter` starts the `SLFDOPN1..6` animation, after it
/// `OK`/`Enter` gives `ORDER_EXPLODE`, `Esc`/`Cancel` closes without an order
/// (C++ `UnitsManager_SelfDestructMenu` returns `false`).
pub(crate) fn session_self_destruct_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    let unit = app.self_destruct().map(|menu| menu.unit);
    let stage_before = app.self_destruct().map(|menu| menu.stage);

    match app.self_destruct_input(event) {
        Some(crate::selfdestruct::SelfDestructAction::None) => {
            // `Arm` (`units_manager.cpp:312`): sfx `MBUTT0`.
            let armed = stage_before == Some(crate::selfdestruct::Stage::Confirm)
                && app
                    .self_destruct()
                    .is_some_and(|menu| menu.stage == crate::selfdestruct::Stage::Armed);
            if armed {
                app.play_sfx(Sfx::Button);
            }
        }
        Some(crate::selfdestruct::SelfDestructAction::Cancel) => {
            // `NCANC0` (`units_manager.cpp:278/319`).
            app.play_sfx(Sfx::Cancel);
            app.hud_mut().push_log("Self destruct: cancelled");
        }
        Some(crate::selfdestruct::SelfDestructAction::Explode) => {
            // `SLFDOK` sfx `NDONE0` (`units_manager.cpp:254`).
            app.play_sfx(Sfx::Done);

            apply_session_orders(app);
            let name = unit
                .and_then(|unit| app.state_ref().unit(unit))
                .map(unit_label)
                .unwrap_or_else(|| "unit".to_string());
            app.hud_mut()
                .push_log(format!("Self destruct: {name} — ORDER_EXPLODE"));
        }
        None => {}
    }

    Transition::None
}

/// Input in the pause dialog (`PauseMenu_Menu` → `DialogMenu`, `Alt+P`).
pub(crate) fn session_pause_input<D: Dispatcher>(app: &mut App<D>, event: InputEvent) -> Transition
where
    App<D>: SessionLocal,
{
    if let Some(crate::dialog::DialogAction::Close) = app.pause_dialog_input(event) {
        app.hud_mut().push_log("Resumed");
    }

    Transition::None
}

/// Input in the match-exit confirmation (`OKCancelMenu`, `Esc`).
///
/// `Ok` leaves the match (`GAME_STATE_3_MAIN_MENU` in `game_manager.cpp:5479`);
/// `Cancel`/`Esc`/`Enter` close the window and return to the match.
pub(crate) fn session_exit_dialog_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    use crate::exit_dialog::ExitChoice;

    match app.exit_dialog_input(event) {
        Some(ExitChoice::Ok) => {
            app.hud_mut().push_log("Left the match");
            Transition::LeaveSession
        }
        _ => Transition::None,
    }
}
