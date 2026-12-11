//! Input of the session windows: menus, help, preferences and dialogs.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

// The `input_menus` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::input_menus::*` paths are unchanged.
mod input_build;

// Re-exports of the moved items keep the crate paths unchanged.
pub(crate) use self::input_build::session_build_menu_input;
pub(crate) use self::input_build::session_build_site_input;

/// The `Done`/`Keys`/scroll buttons of the help window.
pub(crate) fn help_control<D: Dispatcher>(app: &App<D>, x: i32, y: i32) -> Option<PixelRect> {
    let help = app.help_screen()?;

    if help.done_rect().contains(x, y) {
        return Some(help.done_rect());
    }
    if let Some(keys) = help.keys_rect() {
        if keys.contains(x, y) {
            return Some(keys);
        }
    }
    let (up, down) = help.scroll_rects()?;

    if up.contains(x, y) {
        Some(up)
    } else if down.contains(x, y) {
        Some(down)
    } else {
        None
    }
}

/// The `Arm`/`OK`/`Cancel` buttons of the self-destruct dialog.
pub(crate) fn self_destruct_control<D: Dispatcher>(
    app: &App<D>,
    x: i32,
    y: i32,
) -> Option<PixelRect> {
    let menu = app.self_destruct()?;

    if menu.arm_rect().contains(x, y) {
        return Some(menu.arm_rect());
    }
    if menu.cancel_rect().contains(x, y) {
        return Some(menu.cancel_rect());
    }
    if menu.ok_rect().contains(x, y) {
        Some(menu.ok_rect())
    } else {
        None
    }
}

/// The `Done`/`Help` buttons of the unit statistics window (`STATS`).
pub(crate) fn unit_stats_control<D: Dispatcher>(
    _app: &App<D>,
    x: i32,
    y: i32,
) -> Option<PixelRect> {
    if crate::unitstats::DONE_RECT.contains(x, y) {
        Some(crate::unitstats::DONE_RECT)
    } else if crate::unitstats::HELP_RECT.contains(x, y) {
        Some(crate::unitstats::HELP_RECT)
    } else {
        None
    }
}

/// The repair-shop buttons: the paging arrows, `Done`, `Help`, the per-slot
/// `Activate` (`RepairShopMenu::activate_rect`) and — for a repair-shop building —
/// the per-slot `Reload`/`Repair`/`Upgrade` and the `… All` column.
pub(crate) fn repair_shop_control<D: Dispatcher>(
    app: &App<D>,
    x: i32,
    y: i32,
) -> Option<PixelRect> {
    let menu = app.repair_shop()?;

    for rect in [
        crate::repairshopmenu::DONE_RECT,
        crate::repairshopmenu::PAGE_UP_RECT,
        crate::repairshopmenu::PAGE_DOWN_RECT,
        crate::repairshopmenu::HELP_RECT,
    ] {
        if rect.contains(x, y) {
            return Some(rect);
        }
    }

    if menu.is_shop {
        for rect in [
            crate::repairshopmenu::RELOAD_ALL_RECT,
            crate::repairshopmenu::REPAIR_ALL_RECT,
            crate::repairshopmenu::UPGRADE_ALL_RECT,
        ] {
            if rect.contains(x, y) {
                return Some(rect);
            }
        }
    }

    for slot in 0..menu.slots_per_screen {
        for rect in [
            menu.activate_rect(slot),
            menu.reload_rect(slot),
            menu.repair_rect(slot),
            menu.upgrade_rect(slot),
        ] {
            if rect.contains(x, y) {
                return Some(rect);
            }
        }
    }

    None
}

/// The rate/page/queue buttons of the open `BuildMenu` (rows stay press-selected).
pub(crate) fn build_menu_control<D: Dispatcher>(app: &App<D>, x: i32, y: i32) -> Option<PixelRect> {
    let menu = app.build_menu()?;
    let mut rects = vec![
        crate::buildmenu::LIST_UP,
        crate::buildmenu::LIST_DOWN,
        crate::buildmenu::DONE,
        crate::buildmenu::CANCEL,
        crate::buildmenu::DESCRIPTION,
    ];

    if menu.factory {
        rects.extend([
            crate::buildmenu::QUEUE_UP,
            crate::buildmenu::QUEUE_DOWN,
            crate::buildmenu::QUEUE_DELETE,
            crate::buildmenu::QUEUE_REPEAT,
            crate::buildmenu::FACTORY_ADD,
        ]);
    }

    if menu.builder_type == max_core::enums::UnitType::Engineer {
        rects.push(crate::buildmenu::PATH_BUILD);
    }

    rects.extend(if menu.factory {
        crate::buildmenu::FACTORY_RATES
    } else {
        crate::buildmenu::MOBILE_RATES
    });
    rects.into_iter().find(|rect| rect.contains(x, y))
}

/// The item buttons of the selected-unit command menu (`UNTBTN_U/D`).
pub(crate) fn unit_menu_control<D: Dispatcher>(app: &App<D>, x: i32, y: i32) -> Option<PixelRect> {
    let menu = app.unit_menu()?;

    (0..menu.items.len())
        .map(|index| menu.button_rect(index))
        .find(|rect| rect.contains(x, y))
}

/// Input in the open selected unit command menu (C++ `GameManager_PopupButtons`).
///
/// The menu is modal: `Esc`/a click outside/a right click close it
/// (`GameManager_DeinitPopupButtons`), a click on an item and its hotkey
/// (`GameManager_ProcessPopupMenuInput`) invoke the item handler
/// (`App::activate_unit_menu_item`). Arrows and Enter do not work in the C++ menu —
/// neither here (they go to `MenuEvent::None`).
pub(crate) fn session_unit_menu_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    let Some(outcome) = app.unit_menu_input(event) else {
        return Transition::None;
    };

    match outcome {
        crate::unitmenu::MenuEvent::None | crate::unitmenu::MenuEvent::Hover(_) => {}
        crate::unitmenu::MenuEvent::Close => {
            // `GameManager_ClickUnit` (`game_manager.cpp:6274-6288`): with the popup
            // open the click closes it first (`GameManager_DeinitPopupButtons(false)`)
            // and the same click then walks the cell stack
            // (`Access_GetSelectableUnit`). A click on the selected unit's own cell is
            // that branch; any other click only closes the menu (the port keeps the
            // popup modal for the map, see [`session_unit_menu_input`]).
            let cycle = match event {
                InputEvent::MouseClick(x, y) => popup_click_cell(app, x, y).filter(|cell| {
                    app.hud()
                        .selected
                        .is_some_and(|selected| app.state_ref().units_at(*cell).contains(&selected))
                }),
                _ => None,
            };

            app.close_unit_menu();
            app.hud_mut().push_log("Unit menu closed");

            if let Some(cell) = cycle {
                if let Some(selected) = app.hud().selected {
                    let label = app
                        .state_ref()
                        .unit(selected)
                        .map(unit_label)
                        .unwrap_or_else(|| format!("unit {selected:?}"));

                    return session_click_selected_unit(app, selected, &label, cell, true);
                }
            }
        }
        crate::unitmenu::MenuEvent::Item(index) => {
            // `GameManager_ProcessPopupMenuInput` (`game_manager.cpp:2689`):
            // a popup item — `PlaySfx(KCARG0)`.
            app.play_sfx(Sfx::Click);

            if let Some(line) = app.activate_unit_menu_item(index) {
                app.hud_mut().push_log(line);

                apply_session_orders(app);
            }
        }
    }

    Transition::None
}

/// Input in the open reports screen (C++ `ReportMenu::Run`).
///
/// The window is a full-screen modal (`REP_FRME`, `GameManager_DisableMainMenu`):
/// the map/panels receive no input. `Done`/`Esc`/`Enter` close it
/// (`reportmenu.cpp:480-483` → `button_done` with `GNW_KB_KEY_ESCAPE`), `?`/`Help`
/// open `HelpMenu_Menu("REPORTS_SETUP")` over it (`:446-448`, `:1746`).
pub(crate) fn session_reports_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    let Some(action) = app.reports_input(event) else {
        return Transition::None;
    };

    match action {
        crate::reports::ReportAction::None => {}
        crate::reports::ReportAction::Close => {
            app.close_reports();
        }
        crate::reports::ReportAction::Help => {
            app.open_help(HelpSection::Reports);
            app.hud_mut().push_log("Reports help");
        }
        crate::reports::ReportAction::SelectUnit(id) => {
            app.select_unit(Some(id));
            session_show_unit_status(app, id);
            let label = app
                .state_ref()
                .unit(id)
                .map(unit_label)
                .unwrap_or_else(|| format!("unit {id:?}"));
            app.hud_mut().push_log(format!("Selected {label}"));
        }
    }

    Transition::None
}

/// Input in the open unit statistics window (C++ `UnitStatsMenu::Run`).
///
/// The window is a full-screen modal (`STATS`, `GameManager_DisableMainMenu`):
/// the map/panels receive no input. `Esc`/`Enter`/`Done` close it
/// (`GNW_KB_KEY_ESCAPE`/`GNW_KB_KEY_KP_ENTER`/`BLDONE`), `?`/`Help` open
/// `HelpMenu_Menu("STATS_SETUP", WINDOW_MAIN_WINDOW)` **over** it — in C++
/// the help window returns to `UnitStatsMenu::Run`, so the stats window is
/// not closed.
pub(crate) fn session_unit_stats_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    let Some(action) = app.unit_stats_input(event) else {
        return Transition::None;
    };

    match action {
        crate::unitstats::UnitStatsAction::None => {}
        crate::unitstats::UnitStatsAction::Help => {
            app.open_help(HelpSection::Stats);
            app.hud_mut().push_log("Unit status help");
        }
        crate::unitstats::UnitStatsAction::Close => {
            app.close_unit_stats();
        }
    }

    Transition::None
}

/// Input in the open repair shop slot list (C++ `RepairShopMenu::Run`).
///
/// The screen is a full-screen modal (`DEPOTFRM`/`HANGRFRM`,
/// `GameManager_DisableMainMenu`): the map/panels receive no input. A click on a
/// slot's `Activate` button (or the `1..6` hotkeys) calls
/// `RepairShopMenu::Activate` for **that** stored unit and closes the window
/// (`RepairShopSlot_OnClick_Activate` → `Deinit()`); `Reload`/`Repair`/`Upgrade`
/// (and their `… All` variants) issue the shop order and keep the window open
/// (`RepairShopMenu::Reload`/`Repair`/`Upgrade`, `repairshopmenu.cpp:693-733`).
/// `Done`/`Esc`/`Enter` close it without an order (`RepairShopMenu_OnClick_Done`);
/// `?` opens `HelpMenu_Menu("TRANSFER_SETUP")` over it (the `default` branch of
/// `RepairShopMenu_OnClick_Help`, `repairshopmenu.cpp:944-970`).
pub(crate) fn session_repair_shop_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    let Some(action) = app.repair_shop_input(event) else {
        return Transition::None;
    };
    let apply_local = app.session_channel().is_local();

    match action {
        crate::repairshopmenu::RepairShopAction::None => {}
        crate::repairshopmenu::RepairShopAction::Done => {
            app.close_repair_shop_menu();
        }
        crate::repairshopmenu::RepairShopAction::Help => {
            app.open_help(HelpSection::Transfer);
        }
        crate::repairshopmenu::RepairShopAction::Activate(cargo) => {
            let line = app.repair_shop_activate(cargo);
            app.hud_mut().push_log(line);
        }
        crate::repairshopmenu::RepairShopAction::Reload(target) => {
            if let Some(line) =
                app.repair_shop_order(target, max_core::enums::UnitOrder::Reload, apply_local)
            {
                app.hud_mut().push_log(line);
            }
        }
        crate::repairshopmenu::RepairShopAction::Repair(target) => {
            if let Some(line) =
                app.repair_shop_order(target, max_core::enums::UnitOrder::Repair, apply_local)
            {
                app.hud_mut().push_log(line);
            }
        }
        crate::repairshopmenu::RepairShopAction::Upgrade(target) => {
            if let Some(line) =
                app.repair_shop_order(target, max_core::enums::UnitOrder::Upgrade, apply_local)
            {
                app.hud_mut().push_log(line);
            }
        }
        crate::repairshopmenu::RepairShopAction::ReloadAll => {
            let issued = app.repair_shop_order_all(max_core::enums::UnitOrder::Reload, apply_local);
            app.hud_mut()
                .push_log(format!("Reload All: {issued} unit(s)"));
        }
        crate::repairshopmenu::RepairShopAction::RepairAll => {
            let issued = app.repair_shop_order_all(max_core::enums::UnitOrder::Repair, apply_local);
            app.hud_mut()
                .push_log(format!("Repair All: {issued} unit(s)"));
        }
        crate::repairshopmenu::RepairShopAction::UpgradeAll => {
            let issued =
                app.repair_shop_order_all(max_core::enums::UnitOrder::Upgrade, apply_local);
            app.hud_mut()
                .push_log(format!("Upgrade All: {issued} unit(s)"));
        }
    }

    Transition::None
}

/// Input in the open mine extraction allocation dialog (C++ `AllocMenu`).
///
/// The dialog is modal (C++ `GameManager_DisableMainMenu` around `AllocMenu::Run`):
/// clicks on the map/panels give no orders. `Done`/`Esc`/`KP_Enter` close
/// the window — the values are already applied by clicks (`UpdateRawAllocation`), and on exit
/// C++ broadcasts `Remote_SendNetPacket_11` → `ORDER_NEW_ALLOCATE` (08/P5) to
/// each mine of the complex ([`App::queue_alloc_orders`]).
pub(crate) fn session_alloc_menu_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    let Some(action) = app.alloc_menu_input(event) else {
        return Transition::None;
    };

    match action {
        crate::allocmenu::AllocAction::None => {}
        crate::allocmenu::AllocAction::Help => {
            app.open_help(HelpSection::Allocate);
            app.hud_mut().push_log("Allocate help");
        }
        crate::allocmenu::AllocAction::Close => {
            let queued = app.queue_alloc_orders();

            if let Some(line) = app.close_alloc_menu() {
                app.hud_mut().push_log(line);
            }
            if queued > 0 && app.session_channel().is_local() {
                apply_pending_orders(app);
            }
        }
    }

    Transition::None
}

/// Input in the open X-FER window (C++ `TransferMenu::Run`).
///
/// The window is modal (`GameManager_DisableMainMenu`): the map receives no order.
/// `Done`/`Enter` gives `ORDER_TRANSFER` (08/**P3**, `transfer_cargo`),
/// `Esc`/`Cancel` closes without an order, `?` opens `TRANSFER_SETUP`
/// over the window (in C++ `HelpMenu_Menu` returns to `TransferMenu`).
pub(crate) fn session_transfer_menu_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    let Some(action) = app.transfer_menu_input(event) else {
        return Transition::None;
    };

    match action {
        crate::transfermenu::TransferAction::None => {}
        crate::transfermenu::TransferAction::Help => {
            app.open_help(HelpSection::Transfer);
            app.hud_mut().push_log("Transfer help");
        }
        crate::transfermenu::TransferAction::Cancel => {
            if let Some(line) = app.cancel_transfer() {
                app.hud_mut().push_log(line);
            }
        }
        crate::transfermenu::TransferAction::Confirm => {
            if let Some((line, queued)) = app.confirm_transfer() {
                app.hud_mut().push_log(line);

                // Offline the order is executed immediately (like the other orders from
                // the menu); in the network it goes as packet 08/P3.
                if queued && app.session_channel().is_local() {
                    apply_pending_orders(app);
                }
            }
        }
    }

    Transition::None
}

///
/// Window actions — [`crate::SaveLoadAction`]: write a slot, load a slot or
/// close. File I/O errors remain in the window status line so that the player
/// sees the reason instead of a silent close.
pub(crate) fn session_saveload_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    let Some(menu) = app.save_load_mut() else {
        return Transition::None;
    };
    let action = menu.input(event);

    match action {
        crate::SaveLoadAction::None => Transition::None,
        crate::SaveLoadAction::Help => {
            // `saveloadmenu.cpp:450-457`: `SAVELOAD_SETUP` when saving is
            // allowed, `LOAD_SETUP` otherwise.
            let section = match menu.mode {
                crate::SaveLoadMode::Save => HelpSection::SaveLoad,
                crate::SaveLoadMode::Load => HelpSection::LoadMenu,
            };
            app.open_help(section);
            Transition::None
        }
        crate::SaveLoadAction::Cancel => {
            app.close_save_load();
            app.hud_mut().push_log("Save/Load cancelled");
            Transition::None
        }
        crate::SaveLoadAction::QuitToMainMenu => {
            // `saveloadmenu.cpp:525-529`: `GameManager_GameState =
            // GAME_STATE_3_MAIN_MENU`, exit the loop — back to the main menu.
            app.close_save_load();
            app.hud_mut().push_log("Quit to main menu");
            Transition::LeaveSession
        }
        crate::SaveLoadAction::Save { slot, name } => {
            match app.save_game_to_slot(slot, &name) {
                Ok(path) => {
                    // C++ `saveloadmenu.cpp:440`: a successful write becomes the
                    // quick save/load target.
                    app.set_last_save_slot(slot);
                    app.close_save_load();
                    app.hud_mut().push_log(format!("Saved {}", path.display()));
                }
                Err(error) => {
                    if let Some(menu) = app.save_load_mut() {
                        menu.status = format!("Save failed: {error}");
                    }
                }
            }
            Transition::None
        }
        crate::SaveLoadAction::Load { slot } => {
            // `saveloadmenu.cpp:459-467`: loading is forbidden while remote play
            // is in progress — the message is shown and the window stays open.
            if app.session_channel().is_lockstep() {
                let line = "Unable to load a saved game while remote play in progress.";
                app.hud_mut().push_log(line);
                if let Some(menu) = app.save_load_mut() {
                    menu.status = line.to_string();
                }
                return Transition::None;
            }

            match app.load_game_slot(slot) {
                Ok(path) => {
                    app.close_save_load();
                    app.hud_mut().push_log(format!("Loaded {}", path.display()));
                }
                Err(error) => {
                    if let Some(menu) = app.save_load_mut() {
                        menu.status = format!("Load failed: {error}");
                    }
                }
            }
            Transition::None
        }
    }
}

/// Input in the quick save/load `OKCancelMenu` (`okcancelmenu.cpp`).
///
/// `OK` (`Enter`/the `OK` button) performs the action captured by
/// [`crate::App::quick_save`]/[`crate::App::quick_load`]: write the last slot with
/// the name already stored in it (`GameManager_SaveLoadGame(true)`) or load it
/// (`...false`). `Cancel` (`Esc`/the `Cancel` button) closes the window and changes
/// nothing. The written format is the same as the window's save
/// (both go through [`crate::App::save_game_to_slot`]).
pub(crate) fn session_save_confirm_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    match app.save_confirm_input(event) {
        crate::saveload::ConfirmChoice::None => Transition::None,
        crate::saveload::ConfirmChoice::Cancel => {
            app.close_save_confirm();
            app.hud_mut().push_log("Save/Load cancelled");
            Transition::None
        }
        crate::saveload::ConfirmChoice::Ok => {
            let Some(action) = app.take_save_confirm_action() else {
                return Transition::None;
            };
            match action {
                crate::saveload::SaveConfirmAction::Save { slot, name } => {
                    match app.save_game_to_slot(slot, &name) {
                        Ok(_) => {
                            // C++ `MessageManager_DrawMessage(_(f640), …)` and
                            // `PlayVoice(V_M013, V_F013)` (`saveloadmenu.cpp:621-624`).
                            app.hud_mut().push_log("Game saved.");
                            app.play_sfx(crate::sfx::Sfx::GameSaved);
                        }
                        Err(error) => {
                            app.hud_mut().push_log(format!("Save failed: {error}"));
                        }
                    }
                }
                crate::saveload::SaveConfirmAction::Load { slot } => {
                    match app.load_game_slot(slot) {
                        Ok(path) => {
                            app.hud_mut().push_log(format!("Loaded {}", path.display()));
                        }
                        Err(error) => {
                            app.hud_mut().push_log(format!("Load failed: {error}"));
                        }
                    }
                }
            }
            Transition::None
        }
    }
}

/// Input in the open upgrades screen (modal screen P6).
///
/// `Done`/Enter — `CommitUpgradeChanges`: the changed types are written into
/// `TeamUnits` (packets 10 in the network), gold is debited. `Cancel`/Esc — close
/// without changes (C++ `UpgradeMenu::Run` returns `false`). `Help` —
/// `UPGRADES_SETUP` over the screen (`HelpMenu_Menu`).
pub(crate) fn session_upgrade_menu_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    let action = app.upgrade_menu_input(event);

    match action {
        Some(crate::upgrademenu::UpgradeAction::Commit) => {
            if let Some(line) = app.commit_upgrade_menu(app.session_channel()) {
                app.hud_mut().push_log(line);
            }
        }
        Some(crate::upgrademenu::UpgradeAction::Cancel) => {
            app.close_upgrade_menu();
            app.hud_mut().push_log("Upgrades cancelled");
        }
        Some(crate::upgrademenu::UpgradeAction::Help) => {
            app.open_help(HelpSection::Upgrades);
            app.hud_mut().push_log("Upgrades help");
        }
        _ => {}
    }

    Transition::None
}

/// Input in the help window over the game (`HelpMenu`).
///
/// The window is modal; `Done`/`Enter`/`Esc` close it (`event_click_cancel`), and
/// the screen under it (game/`ResearchMenu`/`UpgradeMenu`) keeps working with the same
/// state.
pub(crate) fn session_help_input<D: Dispatcher>(app: &mut App<D>, event: InputEvent) -> Transition
where
    App<D>: SessionLocal,
{
    // Window buttons: `Done` — `NDONE0`, scrolling/`Keys` — `KCARG0`
    // (`helpmenu.cpp:91/131/135`).
    match event {
        InputEvent::MouseClick(x, y) => {
            if app
                .help_screen()
                .is_some_and(|help| help.done_rect().contains(x, y))
            {
                app.play_sfx(Sfx::Done);
            } else {
                app.play_sfx(Sfx::Click);
            }
        }
        InputEvent::Key(Key::Enter) => app.play_sfx(Sfx::Done),
        InputEvent::Key(Key::PageUp)
        | InputEvent::Key(Key::PageDown)
        | InputEvent::Key(Key::Up)
        | InputEvent::Key(Key::Down) => app.play_sfx(Sfx::Click),
        InputEvent::Key(Key::Char('k' | 'K')) => app.play_sfx(Sfx::Done),
        _ => {}
    }

    if app.help_input(event) == Some(HelpAction::Close) {
        app.close_help();
        app.hud_mut().push_log("Help closed");
    }

    Transition::None
}

/// Input in help mode (`HelpMenu_Menu`, `helpmenu.cpp:315`).
///
/// A click on an element with a `help.json` entry opens the window (`HelpMenu`); a click on
/// an empty place does not open the window and does not disable the mode (C++: empty text —
/// the window is not created). `Esc`, the right button or a repeated `?` disable the mode
/// (`MOUSE_RELEASE_RIGHT`/`GNW_KB_KEY_CTRL_ESCAPE`/`GNW_KB_KEY_SHIFT_DIVIDE`).
pub(crate) fn session_help_mode_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    match event {
        InputEvent::MouseClick(x, y) => {
            if app.help_mode_click(x, y) {
                // `HelpMenu_Menu` (`helpmenu.cpp:331`): choosing an element — `KCARG0`.
                app.play_sfx(Sfx::Click);
                let entry = app
                    .help_screen()
                    .and_then(|help| help.entry_name())
                    .unwrap_or("?");
                app.hud_mut().push_log(format!("Help: {entry}"));
            } else {
                app.hud_mut()
                    .push_log("Help: здесь нет подсказки — выберите элемент");
            }
        }
        InputEvent::RightClick(..)
        | InputEvent::Key(Key::Escape)
        | InputEvent::Key(Key::Char('?')) => {
            app.exit_help_mode();
            app.hud_mut().push_log("Help closed");
        }
        _ => {}
    }

    Transition::None
}

/// Whether the point lies on a slider row of the open `Preferences` dialog.
///
/// The press exception of `OptionsMenu`: a slider is set on the down event and
/// dragged while the button is held (`optionsmenu.cpp:663-667`, `:486-498`).
pub(crate) fn preferences_slider_at<D: Dispatcher>(app: &App<D>, x: i32, y: i32) -> bool {
    app.preferences_dialog()
        .is_some_and(|dialog| dialog.slider_at(x, y).is_some())
}

/// Input in the `Preferences` dialog over the game (C++ `OptionsMenu::Run`, `PREFSPIC`).
///
/// `Done`/`Enter` apply and save the settings, `Esc` restores the opening
/// snapshot, `?` opens the `PREFS_MENU_SETUP` help window. While the dialog is open,
/// `App::local_update` does not tick (the C++ loop sits in `Run`).
pub(crate) fn session_preferences_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    match app.preferences_input(event) {
        Some(preferences::PreferencesAction::Done) => {
            // The values are already in `App::preferences`; for the next frame the frame
            // clock reads the new `effects`.
        }
        Some(preferences::PreferencesAction::Cancel) => {
            app.hud_mut().push_log("Preferences cancelled");
        }
        Some(preferences::PreferencesAction::Help) => {
            let section = app
                .preferences_dialog()
                .map(|dialog| dialog.variant().help_section())
                .unwrap_or(HelpSection::Preferences);
            app.open_help(section);
            app.hud_mut().push_log("Preferences help");
        }
        _ => {}
    }

    Transition::None
}

/// Input in the open research screen (modal screen P7).
///
/// `Done`/`Enter` — `ResearchMenu_OnClick_Done`: the commit becomes packet **09**
/// ([`max_app::App::commit_research_menu`]) — a broadcast command applied by the
/// simulation (`events::apply_packet_09`), not a direct facade write. `Cancel`/`Esc` —
/// close without changes. `Help` — `RESEARCH_SETUP`.
pub(crate) fn session_research_menu_input<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Transition
where
    App<D>: SessionLocal,
{
    let action = app.research_menu_input(event);

    match action {
        Some(ResearchAction::Done) => {
            if let Some(line) = app.commit_research_menu(app.session_channel()) {
                app.hud_mut().push_log(line);
            }
        }
        Some(ResearchAction::Cancel) => {
            app.close_research_menu();
            app.hud_mut().push_log("Research cancelled");
        }
        Some(ResearchAction::Help) => {
            app.open_help(HelpSection::Research);
            app.hud_mut().push_log("Research help");
        }
        _ => {}
    }

    Transition::None
}
