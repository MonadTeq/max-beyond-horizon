//! The unit menu and stats screens, and the unit command dispatch.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

// The `menus_unit` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::menus_unit::*` paths are unchanged.
mod unit_actions;

// Re-exports of the moved items keep the crate paths unchanged.

impl<D: Dispatcher> App<D> {
    /// Open unit command menu; `None` — closed.
    pub fn unit_menu(&self) -> Option<&unitmenu::UnitMenu> {
        self.unit_menu.as_ref()
    }
    /// Open command menu for input.
    pub fn unit_menu_mut(&mut self) -> Option<&mut unitmenu::UnitMenu> {
        self.unit_menu.as_mut()
    }
    /// Opens the selected unit command menu — C++ `GameManager_InitPopupButtons`.
    ///
    /// `false` if there is no unit, it is foreign, or no items were collected (C++
    /// `popup_count == 0`, `unit->GetOrder() == ORDER_DISABLE`, `UNIT_READY`
    /// for a ground unit — see [`unitmenu::can_open`]).
    pub fn open_unit_menu(&mut self) -> bool {
        let Some(id) = self.hud.selected else {
            return false;
        };
        let Some(unit) = self.state_ref().unit(id).cloned() else {
            return false;
        };

        if unit.team != self.state_ref().player_team() {
            return false;
        }

        if unit.team != self.state_ref().active_turn_team() {
            return false;
        }

        // A finished builder still releasing its site offers no command menu
        // either: the oracle popup would register `Build` again and the click
        // would reopen the build selection while the completed building waits.
        if unitmenu::builder_leaving_site(self.state_ref(), id, &unit) {
            return false;
        }

        // `UnitsManager_Popup_InitFactories` (`units_manager.cpp:869-872`): for
        // a factory in `ORDER_STATE_UNIT_READY` the menu does not open —
        // `UnitsManager_Popup_PlaceNewUnit` (`:833`) immediately selects the **ready
        // unit** (`GameManager_EnableMainMenu(parent)`, `parent` — the one whose
        // parent the factory is) and waits for a click on the adjacent cell: the same click
        // later gives `CURSOR_ACTIVATE` → `ORDER_ACTIVATE`
        // (`game_manager.cpp:6918-6926`).
        if unit.orders == UnitOrder::Build && unit.state == UnitOrderState::UnitReady {
            if let Some(stored) = unit.parent_unit {
                if let Some(stored_unit) = self.state_ref().unit(stored) {
                    if stored_unit.orders == UnitOrder::Idle {
                        self.hud.select(Some(stored));
                        self.hud.preview = None;
                        // `GameManager_MenuUnitSelect` → `DrawUnitStatusMessage`:
                        // a ready unit has no hint of its own, the previous
                        // («Finished building …») is cleared.
                        self.hud.clear_hint();
                        self.hud.push_log(format!(
                            "Unit ready in {}: click a cell next to the plant to launch it",
                            crate::buildmenu::unit_name(unit.unit_type)
                        ));
                        self.unit_menu = None;

                        return true;
                    }
                }
            }
        }

        let area = if self.chrome_active() {
            self.map_rect()
        } else {
            let (width, height) = self.viewport.screen();
            max_render::buffer::PixelRect::new(0, 0, width as i32, height as i32)
        };

        // Popup anchor — exactly like C++ `GameManager_InitPopupButtons`:
        // `ulx = (unit->x + 32)`, `uly = unit->y - height / 2`, where `unit->x/y`
        // — the cell center (`UnitInfo::SetPosition`: `grid*64 + 32`), i.e.
        // the menu stands to the right of the unit cell and centered on its height.
        let viewport = self.map_viewport();
        let (center_x, center_y) = crate::hud::tile_center(&viewport, unit.grid);
        let zoom = viewport.zoom();
        let anchor = (center_x + zoom as i32 / 2 + area.ulx, center_y + area.uly);

        let Some(mut menu) = unitmenu::UnitMenu::new(self.state_ref(), &unit, anchor, area, zoom)
        else {
            return false;
        };

        // C++ `state[i]`: the item is pressed if its mode is on
        // (`unit->cursor == 3/4/6/7`, `unit->enter_mode`).
        for item in &mut menu.items {
            item.pressed = match item.id {
                unitmenu::ItemId::Transfer => self.hud.cursor_mode == unitmenu::CURSOR_TRANSFER,
                unitmenu::ItemId::Repair => self.hud.cursor_mode == unitmenu::CURSOR_REPAIR,
                unitmenu::ItemId::Reload => self.hud.cursor_mode == unitmenu::CURSOR_RELOAD,
                unitmenu::ItemId::Load => self.hud.cursor_mode == unitmenu::CURSOR_LOAD,
                unitmenu::ItemId::Disable => self.hud.cursor_mode == unitmenu::CURSOR_DISABLE,
                unitmenu::ItemId::Steal => self.hud.cursor_mode == unitmenu::CURSOR_STEAL,
                unitmenu::ItemId::Attack => self.hud.targeting_mode,
                unitmenu::ItemId::Enter => self.hud.enter_mode,
                _ => item.pressed,
            };
        }

        self.unit_menu = Some(menu);
        true
    }
    /// Closes the command menu (`GameManager_DeinitPopupButtons`).
    pub fn close_unit_menu(&mut self) {
        self.unit_menu = None;
    }
    /// A map view change (scroll/zoom/center) closes the command popup.
    ///
    /// Oracle: `GameManager_UpdateMainMapView` (`game_manager.cpp:1745-1775`) runs
    /// `GameManager_DeinitPopupButtons(false)` after a **successful**
    /// `MAP_VIEW_ZOOM`/`MAP_VIEW_CENTER`/`MAP_VIEW_SCROLL` — the popup buttons would
    /// otherwise hang in screen space while the map moves under them (the playtest
    /// defect: scrolling the map left the unit/building command menu open).
    pub fn deinit_popup_buttons(&mut self) {
        self.unit_menu = None;
    }
    /// Input in the open command menu — [`unitmenu::menu_event`].
    pub fn unit_menu_input(&mut self, event: InputEvent) -> Option<unitmenu::MenuEvent> {
        let mut menu = self.unit_menu.take()?;
        let outcome = unitmenu::menu_event(&menu, event);
        menu.hover = match outcome {
            unitmenu::MenuEvent::Hover(index) => index,
            _ => menu.hover,
        };
        self.unit_menu = Some(menu);
        Some(outcome)
    }
    /// Open unit statistics window; `None` — closed.
    pub fn unit_stats(&self) -> Option<&unitstats::UnitStatsMenu> {
        self.unit_stats.as_ref()
    }
    /// Opens `UnitStats_Menu` for the unit (`game_manager.cpp:6747-6753`).
    ///
    /// It is a full-screen modal (`STATS`); the command menu is closed first
    /// (`GameManager_ManagePlayerAction`). `false` — no such unit.
    pub fn open_unit_stats(&mut self, id: max_core::unit::UnitId) -> bool {
        let Some(menu) = unitstats::open_for(self.state_ref(), id, self.assets.as_ref()) else {
            return false;
        };

        self.unit_menu = None;
        self.unit_stats = Some(menu);

        true
    }
    /// Closes the statistics window (`UnitStatsMenu::~UnitStatsMenu`).
    pub fn close_unit_stats(&mut self) {
        self.unit_stats = None;
    }
    /// Input in the open statistics window ([`unitstats::UnitStatsMenu::input`]).
    pub fn unit_stats_input(&mut self, event: InputEvent) -> Option<unitstats::UnitStatsAction> {
        let menu = self.unit_stats.as_ref()?;

        Some(menu.input(event))
    }
    /// Triggers the command-menu item selected by a printable key on the selected
    /// unit, without the menu being open.
    ///
    /// Oracle: `GameManager_ProcessPopupMenuInput` (`game_manager.cpp:2607-2700`) is
    /// reached from the `default:` arm of `GameManager_ProcessKey` for every key a
    /// global shortcut did not take. When the popup is closed it still builds the item
    /// list on the fly (`:2661-2665`), matches the key against the position character
    /// or the first letter of the caption (`:2670-2680`), drops the temporary list and
    /// calls the item's `r_func` (`:2688-2692`). So `S`/`8` reach the sentry item,
    /// `A`/`3` the attack item, and so on — exactly the original unit-command hotkeys.
    ///
    /// `None` — no selected own unit in the active player turn, the key matches no
    /// item, or the unit is in a state where the oracle's matcher refuses
    /// ([`unitmenu::accepts_command_keys`]).
    pub fn unit_command(&mut self, key: char) -> Option<String> {
        let unit_id = self.hud.selected?;
        let unit = self.state_ref().unit(unit_id)?.clone();
        let active = self.state_ref().active_turn_team();

        // `GameManager_ProcessPopupMenuInput` (`game_manager.cpp:2608-2613`): only the
        // player's own unit in the active turn of a player team; foreign units (an
        // inspected enemy) never take a command hotkey.
        if unit.team != active
            || !self
                .state_ref()
                .teams()
                .get(active.0 as usize)
                .is_some_and(|team| team.team_type == TeamKind::Player)
            || !unitmenu::accepts_command_keys(&unit)
        {
            return None;
        }

        let items = unitmenu::items_for(self.state_ref(), &unit);
        let index = unitmenu::item_index_by_key(&items, key)?;

        self.activate_unit_item(unit_id, items[index].clone())
    }
    /// Activates a menu item — C++ `GameManager_PopupButtons.r_func[i]`.
    ///
    /// The menu closes (like `GameManager_DeinitPopupButtons(true)` in each
    /// C++ handler). The order, if the item gives one, is put into
    /// [`hud::HudState::pending`] — then [`App::flush_orders`] (offline) or
    /// the network layer. Returns a log line.
    ///
    /// `None` — the item is absent/disabled (the mechanics are not ported, see
    /// [`unitmenu::UnitMenuItem::note`]).
    pub fn activate_unit_menu_item(&mut self, index: usize) -> Option<String> {
        let menu = self.unit_menu.take()?;
        let item = menu.items.get(index)?.clone();
        let unit_id = menu.unit;

        if !item.enabled {
            // A disabled item remains in the menu (like a C++ button without a handler).
            self.unit_menu = Some(menu);
            return Some(unitmenu::disabled_line(&item));
        }

        self.activate_unit_item(unit_id, item)
    }
    /// Triggers one command item of `unit_id` — the C++ `r_func` call of
    /// `GameManager_ProcessPopupMenuInput` (`game_manager.cpp:2690`).
    ///
    /// Extracted from [`App::activate_unit_menu_item`] so that a global command
    /// hotkey (the same oracle matcher reached from `GameManager_ProcessKey`) can
    /// trigger an item without an open menu.
    pub(crate) fn activate_unit_item(
        &mut self,
        unit_id: UnitId,
        item: unitmenu::UnitMenuItem,
    ) -> Option<String> {
        let line = match item.id {
            unitmenu::ItemId::Build => {
                if self.open_build_menu() {
                    format!("{} — BuildMenu", item.caption)
                } else {
                    format!("{}: юнит не умеет строить", item.caption)
                }
            }
            unitmenu::ItemId::BuyUpgrade => {
                if self.open_upgrade_menu() {
                    "buy upg — UpgradeMenu".to_string()
                } else {
                    "buy upg: экран апгрейдов недоступен".to_string()
                }
            }
            unitmenu::ItemId::Research => {
                if self.open_research_menu() {
                    "resrch — ResearchMenu".to_string()
                } else {
                    "resrch: экран исследований недоступен".to_string()
                }
            }
            unitmenu::ItemId::PowerOn | unitmenu::ItemId::PowerOff => {
                match crate::hud::build_power_order(self.state_ref(), unit_id) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        format!("{} — {}", item.caption, "Power toggled")
                    }
                    None => format!("{}: питание недоступно", item.caption),
                }
            }
            unitmenu::ItemId::Sentry => {
                // `UnitsManager_Popup_OnClick_Sentry` (`units_manager.cpp:385-406`):
                // every click drops the route (`:389`), the Manual flag (`:390`) and
                // Auto mode (`:391`), and only then flips SENTRY ↔ AWAIT (`:397-405`).
                let Some(unit) = self.state_ref().unit(unit_id).cloned() else {
                    return Some("sentry: юнит исчез".to_string());
                };

                let sentry = unit.orders == max_core::enums::UnitOrder::Sentry;
                let (order, order_state) = if sentry {
                    (
                        max_core::enums::UnitOrder::Await,
                        max_core::enums::UnitOrderState::ExecutingOrder,
                    )
                } else {
                    (
                        max_core::enums::UnitOrder::Sentry,
                        max_core::enums::UnitOrderState::ExecutingOrder,
                    )
                };

                // `unit->path = nullptr` (`:389`) — packet 38, the one the oracle sends
                // right after the reset (`Remote_SendNetPacket_38`, `:394`). It still
                // carries the *old* order/state: C++ calls `UnitsManager_SetNewOrder`
                // after the send (`:397`).
                self.hud.pending.push(Command::Move(Packet38Move {
                    unit: unit_id,
                    order: unit.orders,
                    state: unit.state,
                    grid: unit.grid,
                    move_to: unit.target_grid,
                    group_speed: unit.group_speed,
                    path: None,
                }));

                // `unit->auto_survey = false` (`:391`) is the owner-local control flag:
                // C++ never transmits it (`remote.cpp` does not touch the field) — see
                // the `Auto` item below.
                if let Some(unit) = self.universe.unit_mut(unit_id) {
                    unit.auto_survey = false;
                }

                // `unit->disabled_reaction_fire = false` (`:390`) and the order change
                // (`:397-405`) ride one packet 08/P1 — the oracle's `SetNewOrder`
                // broadcasts it too (`Remote_SendNetPacket_08`, `units_manager.cpp:1989-1991`).
                match unitmenu::order_with_reaction_fire(
                    self.state_ref(),
                    unit_id,
                    order,
                    order_state,
                    false,
                ) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        if sentry {
                            "sentry off — Await".to_string()
                        } else {
                            "sentry — ORDER_SENTRY".to_string()
                        }
                    }
                    None => "sentry: юнит исчез".to_string(),
                }
            }
            unitmenu::ItemId::Stop => {
                let move_to = self
                    .state_ref()
                    .unit(unit_id)
                    .map(|unit| unit.target_grid)
                    .unwrap_or(Point::ZERO);

                match unitmenu::p3_order(
                    self.state_ref(),
                    unit_id,
                    max_core::enums::UnitOrder::Await,
                    max_core::enums::UnitOrderState::ClearPath,
                    move_to,
                    None,
                ) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        "stop — ORDER_AWAIT/CLEAR_PATH".to_string()
                    }
                    None => "stop: юнит исчез".to_string(),
                }
            }
            unitmenu::ItemId::Upgrade => {
                match unitmenu::p2_order(
                    self.state_ref(),
                    unit_id,
                    max_core::enums::UnitOrder::Upgrade,
                    max_core::enums::UnitOrderState::Init,
                    Some(unit_id),
                ) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        "upgrade — ORDER_UPGRADE".to_string()
                    }
                    None => "upgrade: юнит исчез".to_string(),
                }
            }
            unitmenu::ItemId::Done => {
                // `UnitsManager_PerformAction` to the extent present in our
                // stack: `Await` + `STATIONARY` → `READY_TO_EXECUTE_ORDER`
                // (by an order, so that the state goes to the network too), then the selection
                // is cleared (`auto_select` in C++).
                let ready = self.state_ref().unit(unit_id).is_some_and(|unit| {
                    unit.orders == max_core::enums::UnitOrder::Await
                        && !unit.is_mobile()
                        && unit.state != max_core::enums::UnitOrderState::ReadyToExecuteOrder
                });

                if ready {
                    if let Some(command) = unitmenu::p3_order(
                        self.state_ref(),
                        unit_id,
                        max_core::enums::UnitOrder::Await,
                        max_core::enums::UnitOrderState::ReadyToExecuteOrder,
                        self.state_ref()
                            .unit(unit_id)
                            .map(|unit| unit.target_grid)
                            .unwrap_or(Point::ZERO),
                        None,
                    ) {
                        self.hud.pending.push(command);
                    }
                }

                // `UnitsManager_PerformAction` (`units_manager.cpp:779-796`): a unit
                // that carries a **plotted** route and still has movement points
                // starts walking it on `Done` —
                //
                // ```c
                // if (unit->path != nullptr && unit->speed > 0 && unit->GetOrder() != ORDER_CLEAR &&
                //     unit->GetOrder() != ORDER_BUILD && !unit->GetUnitList()) {
                //     … UnitsManager_SetNewOrder(unit, ORDER_MOVE, ORDER_STATE_INIT);
                // }
                // ```
                //
                // This is how the Shift+click route of the original is executed: the
                // plot leaves the unit in its previous order (`AWAIT`) with the
                // finished `path` (`PathRequest::Finish` → `RestoreOrders`,
                // `pathrequest.cpp:193-205`), so nothing else would ever walk it.
                let plotted = self.state_ref().unit(unit_id).is_some_and(|unit| {
                    unit.path.is_some()
                        && unit.speed > 0
                        && unit.orders != max_core::enums::UnitOrder::Clear
                        && unit.orders != max_core::enums::UnitOrder::Build
                }) && self.state_ref().group_members_of(unit_id).is_none();

                if plotted {
                    if let Some(command) = unitmenu::p3_order(
                        self.state_ref(),
                        unit_id,
                        max_core::enums::UnitOrder::Move,
                        max_core::enums::UnitOrderState::Init,
                        self.state_ref()
                            .unit(unit_id)
                            .map(|unit| unit.target_grid)
                            .unwrap_or(Point::ZERO),
                        None,
                    ) {
                        self.hud.pending.push(command);
                        self.hud.push_log("Route: walk the plotted route");
                    }
                }

                self.hud.clear_interaction();
                "Done".to_string()
            }
            unitmenu::ItemId::Manual => {
                let unit = self.state_ref().unit(unit_id).cloned()?;

                // `UnitsManager_Popup_OnClick_Manual` (`units_manager.cpp:532-541`):
                // the click toggles `disabled_reaction_fire` (`:534`), and a unit on
                // `ORDER_SENTRY` leaves the stance for
                // `ORDER_AWAIT`/`ORDER_STATE_EXECUTING_ORDER` (`:536-538`) — the modes
                // are mutually exclusive. Without the order change the flag stayed
                // inert: `UnitsManager_ShouldAttack` fires on sentry before it ever
                // looks at `disabled_reaction_fire` (`:4653-4654`).
                let (order, order_state) = if unit.orders == max_core::enums::UnitOrder::Sentry {
                    (
                        max_core::enums::UnitOrder::Await,
                        max_core::enums::UnitOrderState::ExecutingOrder,
                    )
                } else {
                    (unit.orders, unit.state)
                };

                // The flag rides packet 08/P1, so the toggle reaches the peers with
                // the order; the payload level follows the new order
                // (`Remote_SendNetPacket_08`).
                if let Some(command) = unitmenu::order_with_reaction_fire(
                    self.state_ref(),
                    unit_id,
                    order,
                    order_state,
                    !unit.disabled_reaction_fire,
                ) {
                    self.hud.pending.push(command);
                }

                if unit.disabled_reaction_fire {
                    "Manual: ответный огонь включён".to_string()
                } else {
                    "Manual: ответный огонь выключен".to_string()
                }
            }
            unitmenu::ItemId::Auto => {
                // `UnitsManager_Popup_OnClick_Auto` (`units_manager.cpp:590-606`):
                //   1. flip `unit->auto_survey`;
                //   2. a `SENTRY` surveyor goes back to `AWAIT` — otherwise
                //      `UnitsManager_PerformAutoSurvey` (`:2584-2603`), which only
                //      looks at `ORDER_AWAIT`/`ORDER_MOVE`, would never run and the
                //      Auto mode did nothing (defect 2 of the manual 1.2 run);
                //   3. on — `Ai_EnableAutoSurvey(unit)` creates `TaskAutoSurvey`
                //      right away; off — `unit->RemoveTasks()`.
                //
                // `auto_survey` itself is not part of any order payload (P1–P5 carry
                // order/state/parent/target/cargo/mining/build fields only) — C++ does
                // not transmit it either (`unitinfo.cpp` serializes it only into the
                // V70 save, `remote.cpp` never touches it): it is the owner's local
                // control flag for its own surveyor, flipped here as in C++. The order
                // change and the task bookkeeping do go through the command/state
                // channels.
                let Some((order, disabled_reaction_fire)) = self
                    .state_ref()
                    .unit(unit_id)
                    .map(|unit| (unit.orders, unit.disabled_reaction_fire))
                else {
                    return Some("Auto: юнит исчез".to_string());
                };
                let toggled_on = !self
                    .state_ref()
                    .unit(unit_id)
                    .is_some_and(|unit| unit.auto_survey);

                // 1. `unit->auto_survey = !unit->auto_survey`.
                let Some(unit) = self.universe.unit_mut(unit_id) else {
                    return Some("Auto: юнит исчез".to_string());
                };
                unit.auto_survey = toggled_on;

                // 2. `if (unit->GetOrder() == ORDER_SENTRY) SetNewOrder(AWAIT, …)`.
                // The processor follows the *new* order (`Remote_Init`,
                // `remote.cpp:661-724`): `ORDER_AWAIT` is processor 3, so the packet
                // must carry the P3 tail (`Remote_OrderProcessor3_Write`, `:443-460`).
                // The P1 builder wrote a P1 body under an `ORDER_AWAIT` byte, which
                // `events::apply_packet_08` rejects as malformed (`:311`) and the
                // wire decoder cannot read (`read_order_payload` selects the P3
                // shape from the order byte). `Auto` does not touch the Manual flag:
                // it only rides the common processor fields unchanged.
                if order == max_core::enums::UnitOrder::Sentry {
                    match unitmenu::order_with_reaction_fire(
                        self.state_ref(),
                        unit_id,
                        max_core::enums::UnitOrder::Await,
                        max_core::enums::UnitOrderState::ExecutingOrder,
                        disabled_reaction_fire,
                    ) {
                        Some(command) => self.hud.pending.push(command),
                        None => return Some("Auto: юнит исчез".to_string()),
                    }
                }

                // 3. On — `Ai_EnableAutoSurvey(unit)` creates `TaskAutoSurvey` right
                // away (the surveyor re-enters it through the "movement finished"
                // reminder); off — `unit->RemoveTasks()`.
                if toggled_on {
                    self.universe.ai_enable_auto_survey(unit_id);
                } else {
                    self.universe.ai_remove_unit_tasks(unit_id);
                }

                if toggled_on {
                    "Auto: авто-разведка включена".to_string()
                } else {
                    "Auto: авто-разведка выключена".to_string()
                }
            }
            unitmenu::ItemId::Enter => {
                // C++ `UnitsManager_Popup_OnClick_Enter`: the `enter_mode` toggle.
                self.hud.enter_mode = !self.hud.enter_mode;
                if self.hud.enter_mode {
                    "enter: клик по своему транспорту — посадка".to_string()
                } else {
                    "enter: выключено".to_string()
                }
            }
            unitmenu::ItemId::Allocate => {
                // C++ `UnitsManager_Popup_OnClick_Allocate` → `AllocMenu_Menu(unit)`.
                if self.open_alloc_menu() {
                    "allocate — Allocation Menu".to_string()
                } else {
                    "allocate: нужна включённая шахта с комплексом".to_string()
                }
            }
            unitmenu::ItemId::Activate => {
                // C++ `UnitsManager_Popup_OnClick_Activate`
                // (`units_manager.cpp:997-1009`):
                // * `ORDER_POWER_OFF` — power the shop on (`UnitsManager_Popup_OnClick_PowerOn`),
                //   the caption is `_(cec1)` "start";
                // * `MOBILE_AIR_UNIT` — `Popup_OnClick_ActivateAirUnit`;
                // * otherwise — `Popup_OnClick_ActivateNonAirUnit`;
                // both call `RepairShopMenu_Menu(unit)`.
                //
                // `RepairShopMenu` is the slot list of the hold: the player picks the
                // stored unit with the per-slot `Activate` button, so the port opens
                // the screen instead of releasing the first stored unit (the
                // manual-run defect). [`App::repair_shop_activate`] then reproduces
                // `RepairShopMenu::Activate` (`repairshopmenu.cpp:661-690`) for the
                // chosen unit.
                let power_off = self
                    .state_ref()
                    .unit(unit_id)
                    .is_some_and(|unit| unit.orders == max_core::enums::UnitOrder::PowerOff);

                if power_off {
                    match crate::hud::build_power_order(self.state_ref(), unit_id) {
                        Some(command) => {
                            self.hud.pending.push(command);
                            format!("{} — Power on", item.caption)
                        }
                        None => format!("{}: питание недоступно", item.caption),
                    }
                } else if self.open_repair_shop_menu() {
                    format!("{} — RepairShopMenu", item.caption)
                } else {
                    format!("{}: список хранимых юнитов недоступен", item.caption)
                }
            }
            unitmenu::ItemId::Transfer
            | unitmenu::ItemId::Reload
            | unitmenu::ItemId::Repair
            | unitmenu::ItemId::Load
            | unitmenu::ItemId::Disable
            | unitmenu::ItemId::Steal => {
                // C++ cursor modes (`unit->cursor = 3/6/4/7/9/8`).
                let (cursor, label) = match item.id {
                    unitmenu::ItemId::Transfer => (unitmenu::CURSOR_TRANSFER, "x-fer"),
                    unitmenu::ItemId::Reload => (unitmenu::CURSOR_RELOAD, "reload"),
                    unitmenu::ItemId::Repair => (unitmenu::CURSOR_REPAIR, "repair"),
                    unitmenu::ItemId::Disable => (unitmenu::CURSOR_DISABLE, "disable"),
                    unitmenu::ItemId::Steal => (unitmenu::CURSOR_STEAL, "steal"),
                    _ => (unitmenu::CURSOR_LOAD, "load"),
                };

                self.hud.cursor_mode = if self.hud.cursor_mode == cursor {
                    0
                } else {
                    cursor
                };

                if self.hud.cursor_mode == cursor {
                    format!("{label}: выберите цель кликом")
                } else {
                    format!("{label}: режим выключен")
                }
            }
            unitmenu::ItemId::Attack => {
                // `UnitsManager_Popup_OnClick_TargetingMode`
                // (`units_manager.cpp:617`): the `targeting_mode` toggle, the cursor and
                // `enter_mode` are reset.
                self.hud.targeting_mode = !self.hud.targeting_mode;
                self.hud.cursor_mode = 0;
                self.hud.enter_mode = false;

                if self.hud.targeting_mode {
                    "attack: наведение включено — клик по врагу или клетке в радиусе".to_string()
                } else {
                    "attack: наведение выключено".to_string()
                }
            }
            unitmenu::ItemId::RemoveStationary => {
                // `UnitsManager_Popup_OnClick_Remove` → `UnitsManager_SelfDestructMenu`.
                if self.open_self_destruct(unit_id) {
                    format!("{}: подтвердите уничтожение здания", item.caption)
                } else {
                    format!("{}: здание сейчас нельзя уничтожить", item.caption)
                }
            }
            unitmenu::ItemId::RemoveRubble => {
                // `UnitsManager_Popup_OnClick_StopRemove` (`units_manager.cpp:1082`):
                // `Access_GetRemovableRubble` → `parent = rubble`,
                // `build_time` 4/1 and `ORDER_CLEAR`/`INIT`.
                let Some(unit) = self.state_ref().unit(unit_id).cloned() else {
                    return Some("remove: юнит исчез".to_string());
                };
                let team = unit.team;
                let grid = unit.grid;

                let Some(rubble) = unitmenu::removable_rubble(self.state_ref(), team, grid) else {
                    return Some("Unable to clear at current location.".to_string());
                };

                let rubble_is_building = self
                    .state_ref()
                    .unit(rubble)
                    .is_some_and(|unit| unit.is_quad());
                let clearing_time = if rubble_is_building { 4 } else { 1 };

                // The staged parent and `build_time` (4 for a building, 1 for
                // other rubble) are exactly what `UnitsManager_Popup_OnClick_StopRemove`
                // writes before `UnitsManager_SetNewOrder` (`units_manager.cpp:1098-1109`);
                // `ORDER_CLEAR` is processor 4 (`Remote_Init`, `remote.cpp:686-692`),
                // so both travel in the packet's build tail
                // (`Remote_OrderProcessor4_Write`, `:484-500`).
                if let Some(unit) = self.universe.unit_mut(unit_id) {
                    unit.parent_unit = Some(rubble);
                    unit.build_time = clearing_time;
                }

                match unitmenu::clear_order(self.state_ref(), unit_id) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        format!("Number of turns to clear site: {clearing_time}.")
                    }
                    None => "remove: юнит исчез".to_string(),
                }
            }
            unitmenu::ItemId::StopRemove => {
                // `UnitsManager_Popup_OnClick_StopRemove` (`units_manager.cpp:1088`)
                // routes `ORDER_CLEAR` through `GameManager_SelectBuildSite`
                // (`game_manager.cpp:3548-3552`): `move_to = own cell` +
                // `ORDER_BUILD`/`BUILD_CANCEL`; `CancelBuilding` of a
                // non-stationary unit returns `AWAIT`.
                // `ORDER_BUILD` is processor 4 (`Remote_Init`, `remote.cpp:686-692`),
                // so the packet carries the P4 tail (`build_cancel_order`).
                match self.build_cancel_order(unit_id) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        "stop: расчистка отменена".to_string()
                    }
                    None => "stop: юнит исчез".to_string(),
                }
            }
            unitmenu::ItemId::UpgradeAll => {
                // `UnitsManager_Popup_OnClick_UpgradeAll` (`units_manager.cpp:414`).
                match unitmenu::upgrade_all_orders(self.state_ref(), unit_id) {
                    Some(report) => {
                        self.hud.pending.extend(report.commands);
                        report.message
                    }
                    None => "Upg. All: юнит исчез".to_string(),
                }
            }
            unitmenu::ItemId::StartBuild => {
                // C++ `UnitsManager_Popup_OnClick_BuildOrder` →
                // `UnitInfo::BuildOrder`: the queue and `build_time` remained from
                // `CancelBuilding` (factory), so `ORDER_BUILD` +
                // `ORDER_STATE_INIT` is enough — `start_building` resumes the construction.
                // `ORDER_BUILD` is processor 4 (`Remote_Init`, `remote.cpp:686-692`);
                // `order_for_unit` puts the retained queue in the P4 tail.
                match unitmenu::order_for_unit(
                    self.state_ref(),
                    unit_id,
                    max_core::enums::UnitOrder::Build,
                    max_core::enums::UnitOrderState::Init,
                ) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        format!("{} — ORDER_BUILD/INIT (продолжение)", item.caption)
                    }
                    None => format!("{}: юнит исчез", item.caption),
                }
            }
            unitmenu::ItemId::StopBuild => {
                // C++ `GameManager_SelectBuildSite` (`game_manager.cpp:3529-3557`):
                // `move_to = own cell`, then `ORDER_BUILD` +
                // `ORDER_STATE_BUILD_CANCEL` — `CancelBuilding` gives `ORDER_AWAIT`
                // for a mobile builder and `HaltBuilding` for a factory (the
                // construction can be resumed by the `start` item).
                // `ORDER_BUILD` is processor 4 (`Remote_Init`, `remote.cpp:686-692`);
                // `order_for_unit` puts the retained queue in the P4 tail and
                // `build_cancel_order` stages the cell first.
                match self.build_cancel_order(unit_id) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        format!("{} — ORDER_BUILD/BUILD_CANCEL", item.caption)
                    }
                    None => format!("{}: юнит исчез", item.caption),
                }
            }
            unitmenu::ItemId::PlaceMine | unitmenu::ItemId::RemoveMine => {
                let state_order = if item.id == unitmenu::ItemId::PlaceMine {
                    max_core::enums::UnitOrderState::PlacingMines
                } else {
                    max_core::enums::UnitOrderState::RemovingMines
                };

                match unitmenu::p1_order(
                    self.state_ref(),
                    unit_id,
                    max_core::enums::UnitOrder::LayMine,
                    state_order,
                ) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        format!("{} — ORDER_LAY_MINE", item.caption)
                    }
                    None => format!("{}: юнит исчез", item.caption),
                }
            }
            // The other items are disabled when the list is built.
            _ => unitmenu::disabled_line(&item),
        };

        Some(line)
    }
}
