//! Reports, repair shop, allocation and transfer windows.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// Opens the reports screen — `GameManager_MenuClickReportButton`
    /// (`game_manager.cpp:3792-3798`): a full-screen modal over the disabled
    /// main menu. The unit lists are built from the current state
    /// (`ReportMenu::UpdateStatistics`); the command menu is closed first.
    pub fn open_reports(&mut self) -> bool {
        let team = self.player_team();
        let mut menu = reports::ReportsMenu::new(self.state_ref(), team);

        // `ReportMenu::Run` captures `GameManager_SelectedUnit` before the loop
        // (`reportmenu.cpp:408`); the close path compares it with the final
        // selection to decide whether the map must be re-centred (`:499-506`).
        menu.selected_at_open = self.hud.selected;
        self.unit_menu = None;
        self.reports = Some(Box::new(menu));

        true
    }
    /// The open reports screen, if any.
    pub fn reports(&self) -> Option<&reports::ReportsMenu> {
        self.reports.as_deref()
    }
    /// `ReportMenu` destructor — `Done`/`Esc`/`Enter`/a repeated click on the
    /// selected row (`reportmenu.cpp:480-483`, `:1148-1152`).
    ///
    /// After the `Run` loop the oracle re-centres the map when the selection
    /// changed during the report (`reportmenu.cpp:499-506`): `GameManager_MenuUnitSelect`
    /// plus `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, grid_x, grid_y)`. The
    /// `SelectUnit` path already updated the HUD selection and the portrait, so the
    /// close only adds the camera move — and only when `selected_at_open` differs
    /// from the final `GameManager_SelectedUnit` (the oracle's `selected_unit`
    /// captured at `Run` entry, `:408`).
    pub fn close_reports(&mut self) {
        let Some(menu) = self.reports.take() else {
            return;
        };
        let selected = self.hud.selected;

        if menu.selected_at_open != selected {
            if let Some(id) = selected {
                self.center_camera_on_unit(id);
            }
        }
    }
    /// Input in the open reports screen ([`reports::ReportsMenu::input`]).
    pub fn reports_input(&mut self, event: InputEvent) -> Option<reports::ReportAction> {
        let selected = self.hud.selected;
        let mut menu = self.reports.take()?;
        let action = menu.input(event, self.state_ref(), selected);
        self.reports = Some(menu);

        Some(action)
    }
    /// Open the slot list of the selected container; `false` — not a repair shop.
    ///
    /// `UnitsManager_Popup_OnClick_Activate` (`units_manager.cpp:997-1009`) →
    /// `RepairShopMenu_Menu(unit)` (`repairshopmenu.cpp:735`). The command menu
    /// is closed first (`GameManager_DeinitPopupButtons`), the map stays modal
    /// until `Done`/`Esc` (`GameManager_DisableMainMenu`/`EnableMainMenu`).
    pub fn open_repair_shop_menu(&mut self) -> bool {
        let Some(id) = self.hud.selected else {
            return false;
        };
        let Some(unit) = self.state_ref().unit(id) else {
            return false;
        };
        if unit.team != self.state_ref().player_team() {
            return false;
        }

        let Some(menu) = repairshopmenu::RepairShopMenu::new(self.state_ref(), id) else {
            return false;
        };

        self.unit_menu = None;
        self.repair_shop = Some(menu);
        true
    }
    /// The open slot list, if any.
    pub fn repair_shop(&self) -> Option<&repairshopmenu::RepairShopMenu> {
        self.repair_shop.as_ref()
    }
    /// `RepairShopMenu_OnClick_Done` (`repairshopmenu.cpp:908-916`): the window
    /// closes, the selection stays (`GameManager_EnableMainMenu`).
    pub fn close_repair_shop_menu(&mut self) {
        self.repair_shop = None;
    }
    /// Input in the open slot list ([`repairshopmenu::RepairShopMenu::input`]).
    pub fn repair_shop_input(
        &mut self,
        event: InputEvent,
    ) -> Option<repairshopmenu::RepairShopAction> {
        let mut menu = self.repair_shop.take()?;
        let action = menu.input(self.state_ref(), event);
        self.repair_shop = Some(menu);

        Some(action)
    }
    /// `RepairShopMenu::Reload`/`Repair`/`Upgrade` (`repairshopmenu.cpp:693-733`):
    /// stage the shop with `parent = target` and issue
    /// `ORDER_RELOAD`/`ORDER_REPAIR`/`ORDER_UPGRADE`/`ORDER_STATE_INIT`.
    ///
    /// The order travels as packet 08/**P2** ([`unitmenu::p2_order`] — the level
    /// whose payload carries the parent). `apply_local` repeats the offline path of
    /// `RepairShopMenu_ProcessOrders` (`:972-982`): the command is applied at once
    /// and the shop's order is processed, so the slot statistics and the material
    /// bar show the result before the menu redraws. In a network match the command
    /// stays in [`hud::HudState::pending`] and goes out with the next packet.
    ///
    /// Returns the UI log line.
    pub fn repair_shop_order(
        &mut self,
        target: UnitId,
        order: UnitOrder,
        apply_local: bool,
    ) -> Option<String> {
        let shop = self.repair_shop.as_ref()?.shop;
        let command = unitmenu::p2_order(
            self.state_ref(),
            shop,
            order,
            UnitOrderState::Init,
            Some(target),
        )?;

        self.hud.pending.push(command);

        if apply_local {
            self.flush_orders();
            self.universe.process_order(shop);
        }

        let name = self
            .state_ref()
            .unit(target)
            .map(crate::unit_names::unit_display_name)
            .unwrap_or_default();

        Some(format!("{order:?}: {name} ({})", target.0))
    }
    /// `RepairShopMenu_OnClick_ReloadAll`/`RepairAll`/`UpgradeAll` (`:854-906`):
    /// issue the order for every stored unit whose predicate still holds, in the
    /// list order (`RepairShopMenu::units`).
    ///
    /// The predicates are re-evaluated before every unit: each action spends raw
    /// materials, so a later unit may no longer be viable — exactly the loop of
    /// the original. Returns how many orders were issued.
    pub fn repair_shop_order_all(&mut self, order: UnitOrder, apply_local: bool) -> usize {
        let Some(menu) = self.repair_shop.as_ref() else {
            return 0;
        };
        let targets = menu.units.clone();
        let mut issued = 0;

        for target in targets {
            let viable = match order {
                UnitOrder::Reload => self
                    .repair_shop
                    .as_ref()
                    .is_some_and(|menu| menu.is_reload_viable(self.state_ref(), target)),
                UnitOrder::Repair => self
                    .repair_shop
                    .as_ref()
                    .is_some_and(|menu| menu.is_repair_viable(self.state_ref(), target)),
                UnitOrder::Upgrade => self
                    .repair_shop
                    .as_ref()
                    .is_some_and(|menu| menu.is_upgrade_viable(self.state_ref(), target)),
                _ => false,
            };

            if viable && self.repair_shop_order(target, order, apply_local).is_some() {
                issued += 1;
            }
        }

        issued
    }
    /// `RepairShopMenu::Activate` (`repairshopmenu.cpp:661-690`) for the stored
    /// unit the player picked in the slot list.
    ///
    /// The screen is closed first (C++ `Deinit()` at the top of `Activate`).
    /// * `AIRTRANS`: the carrier releases the unit on its own cell —
    ///   `Access_IsAccessible(cargo type, cargo team, repairshop->grid,
    ///   SameClassBlocks)`, then `SetParent(target)` +
    ///   `SetNewOrder(ORDER_UNLOAD, ORDER_STATE_INIT)`;
    /// * `CLNTRANS`/`SEATRANS`/`BARRACKS`/`DEPOT`/`HANGAR`/`DOCK`: only
    ///   `Access_FindReachableSpot` is a go/no-go; on success the stored unit is
    ///   selected (`GameManager_EnableMainMenu(target_unit)`) and `_(755b)` asks
    ///   for the drop cell. The next LMB next to the container is
    ///   `CURSOR_ACTIVATE` (`game_manager.cpp:5937-5962`) and gives the container
    ///   `ORDER_ACTIVATE`/`EXECUTING_ORDER` (`:6936-6946`);
    ///   `UnitsManager_ActivateUnit` (`units_manager.cpp:3826`) sets the unit down
    ///   on that cell.
    ///
    /// Returns the UI log line (`App::activate_unit_menu_item` contract).
    pub fn repair_shop_activate(&mut self, cargo: max_core::unit::UnitId) -> String {
        let Some(menu) = self.repair_shop.take() else {
            return "activate: экран не открыт".to_string();
        };
        let shop = menu.shop;

        let Some(transport) = self.state_ref().unit(shop).cloned() else {
            return "activate: юнит исчез".to_string();
        };
        let Some(cargo_unit) = self.state_ref().unit(cargo).cloned() else {
            return "activate: груз не найден".to_string();
        };

        if cargo_unit.parent_unit != Some(shop) {
            return "activate: юнит не в трюме".to_string();
        }

        if transport.unit_type == max_core::enums::UnitType::AirTransport {
            // `Access_IsAccessible(target->type, target->team, repairshop->grid,
            // SameClassBlocks)` — the carrier must be able to drop the unit on its
            // own cell.
            if self.state_ref().is_accessible(
                cargo_unit.unit_type,
                cargo_unit.team,
                transport.grid,
                max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
            ) == 0
            {
                self.hud
                    .set_notice(unitmenu::UNABLE_TO_ACTIVATE, crate::hud::NoticeKind::Hint);

                return "activate: место выгрузки недоступно".to_string();
            }

            return match unitmenu::p2_order(
                self.state_ref(),
                shop,
                max_core::enums::UnitOrder::Unload,
                max_core::enums::UnitOrderState::Init,
                Some(cargo),
            ) {
                Some(command) => {
                    self.hud.pending.push(command);
                    format!("activate: выгрузка — ORDER_UNLOAD ({})", cargo.0)
                }
                None => "activate: юнит исчез".to_string(),
            };
        }

        // `Access_FindReachableSpot(passenger type, passenger, grid = container
        // cell, range 1, exclusion = building, mode 0)`.
        if !self
            .state_ref()
            .transport_drop_possible(&transport, &cargo_unit)
        {
            self.hud
                .set_notice(unitmenu::UNABLE_TO_ACTIVATE, crate::hud::NoticeKind::Hint);

            return "activate: некуда высадить — рядом с контейнером нет подходящей клетки"
                .to_string();
        }

        // `GameManager_EnableMainMenu(target_unit)` → `MenuUnitSelect`: the stored
        // unit becomes the selected one (portrait + reset of
        // `cursor`/`enter_mode`/`targeting_mode` — `HudState::select`), and
        // `_(755b)` asks for the drop cell.
        self.select_unit(Some(cargo));
        self.hud.set_hint(unitmenu::SELECT_DROP_SQUARE);

        format!("activate: выберите клетку высадки ({})", cargo.0)
    }
    /// Open extraction allocation dialog; `None` — closed.
    pub fn alloc_menu(&self) -> Option<&allocmenu::AllocMenu> {
        self.alloc_menu.as_ref()
    }
    /// Complex of the selected unit (`unit->GetComplex()`), for QA/log.
    pub fn selected_complex(&self) -> Option<u16> {
        let id = self.hud.selected?;

        Some(self.state_ref().unit(id)?.complex?.0 as u16)
    }
    /// Complex for QA economic checks: of the selected unit, and if it has no
    /// complex (or nothing is selected) — the first complex of the player team
    /// (the smallest id, like `TeamUnits::complexes[0]` in the C++ list).
    pub fn economy_complex(&self) -> Option<u16> {
        if let Some(complex) = self.selected_complex() {
            return Some(complex);
        }

        self.state_ref()
            .team_units()
            .get(self.state_ref().player_team().0 as usize)
            .and_then(|units| units.complexes().first())
            .map(|complex| complex.id as u16)
    }
    /// Open allocation dialog for input/QA.
    pub fn alloc_menu_mut(&mut self) -> Option<&mut allocmenu::AllocMenu> {
        self.alloc_menu.as_mut()
    }
    /// Opens the dialog for the selected mine — C++ `AllocMenu_Menu(unit)`.
    ///
    /// The command menu `allocate` item (`UnitsManager_Popup_OnClick_Allocate`)
    /// calls this. `false` — the unit is not a mine, not own team, disabled or
    /// has no complex.
    ///
    /// **B2 audit — documented exception (allocator protocol gap).** The dialog and
    /// its `alloc_menu_input`/`alloc_menu_set`/`alloc_menu_adjust` writers drive the
    /// facade allocator calls on every click, because the dialog reads the complex
    /// stock and the mine distribution back before the next tick and
    /// `AllocMenu_Balance` (the distribution normalization) has no packet carrier.
    /// The broadcast side is the 08/P5 queue (`queue_alloc_orders`). Full rationale:
    /// [`allocmenu::AllocMenu`].
    pub fn open_alloc_menu(&mut self) -> bool {
        let Some(id) = self.hud.selected else {
            return false;
        };
        let Some(unit) = self.state_ref().unit(id) else {
            return false;
        };
        if unit.team != self.state_ref().player_team() {
            return false;
        }

        let Some(menu) = allocmenu::AllocMenu::new(&mut self.universe, id) else {
            return false;
        };

        self.unit_menu = None;
        self.alloc_menu = Some(menu);
        true
    }
    /// Closes the dialog (`AllocMenu::Run` → `GameManager_EnableMainMenu`).
    ///
    /// The values are already applied by clicks (as in C++): `Done`/`Esc` only
    /// close the window. Returns a log line.
    pub fn close_alloc_menu(&mut self) -> Option<String> {
        let menu = self.alloc_menu.take()?;
        let [raw, fuel, gold] = allocmenu::totals(&menu);

        Some(format!("allocate: raw {raw}, fuel {fuel}, gold {gold}"))
    }
    /// Input in the open dialog — [`allocmenu::AllocMenu::input`].
    pub fn alloc_menu_input(&mut self, event: InputEvent) -> Option<allocmenu::AllocAction> {
        let mut menu = self.alloc_menu.take()?;
        let action = menu.input(&mut self.universe, event);
        self.alloc_menu = Some(menu);
        Some(action)
    }
    /// `allocate set N`/QA: the resource extraction level in the complex.
    pub fn alloc_menu_set(&mut self, kind: max_core::alloc::MiningKind, target: i32) -> bool {
        let Some(mut menu) = self.alloc_menu.take() else {
            return false;
        };
        menu.set_level(&mut self.universe, kind, target);
        self.alloc_menu = Some(menu);
        true
    }
    /// `allocate row …`/QA: `+1`/`−1` resource unit.
    pub fn alloc_menu_adjust(&mut self, kind: max_core::alloc::MiningKind, increase: bool) -> bool {
        let Some(mut menu) = self.alloc_menu.take() else {
            return false;
        };
        let changed = if increase {
            menu.increase(&mut self.universe, kind)
        } else {
            menu.decrease(&mut self.universe, kind)
        };
        self.alloc_menu = Some(menu);
        changed
    }
    /// `ORDER_NEW_ALLOCATE` commands (packet 08, **P5**) for all mines of the complex —
    /// `Remote_SendNetPacket_11` (`remote.cpp:2195`) at the end of `AllocMenu::Run`.
    ///
    /// C++ sends them only in the network; here the orders are always put into
    /// [`hud::HudState::pending`] — offline they are applied by
    /// [`App::flush_orders`] (the fields are already set by the dialog, the order is only
    /// a transient `ORDER_NEW_ALLOCATE`, as in C++), in the network they go
    /// as packet 08/P5 and deliver the extraction to the other clients. Returns the number
    /// commands.
    ///
    /// Call **before** [`Self::close_alloc_menu`] — the complex is taken from
    /// the open dialog.
    pub fn queue_alloc_orders(&mut self) -> usize {
        let Some(menu) = self.alloc_menu.as_ref() else {
            return 0;
        };
        let complex_id = menu.complex.0;
        let team = menu.team;
        let ids = self
            .state_ref()
            .unit_list(max_core::unit::UnitListKind::Stationary)
            .to_vec();
        let mut packets = Vec::new();

        for id in ids {
            let Some(unit) = self.state_ref().unit(id) else {
                continue;
            };
            if unit.team != team
                || unit.complex.map(|complex| complex.0) != Some(complex_id)
                || !max_core::alloc::is_active_mine(unit)
            {
                continue;
            }
            // `UnitsManager_SetNewOrderInt` does not touch `prior_order` if
            // the current order is already `ORDER_NEW_ALLOCATE`.
            let (prior_order, prior_state) =
                if unit.orders == max_core::enums::UnitOrder::NewAllocate {
                    (unit.prior_orders, unit.prior_state)
                } else {
                    (unit.orders, unit.state)
                };
            let fire_on = self.state_ref().order_data(id).fire_on;

            packets.push(max_core::input::Command::Order(
                max_core::input::Packet08Order {
                    unit: id,
                    payload: max_core::input::OrderPayload::P5(max_core::input::PayloadP5 {
                        p3: max_core::input::PayloadP3 {
                            p2: max_core::input::PayloadP2 {
                                p1: max_core::input::PayloadP1 {
                                    order: max_core::enums::UnitOrder::NewAllocate,
                                    state: max_core::enums::UnitOrderState::Init,
                                    prior_order,
                                    prior_state,
                                    disabled_reaction_fire: unit.disabled_reaction_fire,
                                },
                                parent_unit: unit.parent_unit,
                                experience: unit.experience,
                            },
                            move_to: unit.target_grid,
                            fire_on,
                            enemy_unit: None,
                            transfer_cargo: unit.transfer_cargo,
                            stealth_dice_roll: unit.stealth_dice_roll,
                        },
                        total_mining: unit.total_mining,
                        raw_mining: unit.raw_mining,
                        fuel_mining: unit.fuel_mining,
                        gold_mining: unit.gold_mining,
                    }),
                },
            ));
        }

        let count = packets.len();
        self.hud.pending.extend(packets);
        count
    }
    /// Open X-FER window; `None` — closed.
    pub fn transfer_menu(&self) -> Option<&transfermenu::TransferMenu> {
        self.transfer_menu.as_ref()
    }
    /// X-FER window for input/QA.
    pub fn transfer_menu_mut(&mut self) -> Option<&mut transfermenu::TransferMenu> {
        self.transfer_menu.as_mut()
    }
    /// Opens the X-FER window between `source` and `target` —
    /// `GameManager_TransferCargo` (`game_manager.cpp:4634`).
    ///
    /// C++ first does `unit1->SetParent(unit2)`; this field travels in packet
    /// 08/P3, so it is set immediately (as in the original — cancelling the dialog does not
    /// restore the parent). `false` — the window did not open (no
    /// complex/cargo type).
    ///
    /// **B2 audit — documented exception (no packet at open).** This is C++-exact
    /// pre-order staging: the original writes `parent_unit` when the window opens
    /// and keeps it after `Cancel` — there is no packet for "set the parent" on its
    /// own, so a command cannot carry it (the same field *does* travel in the P3
    /// command that `Done` builds). Kept as the documented direct write; removing it
    /// would change the observable `Cancel` semantics.
    pub fn open_transfer_menu(&mut self, source: UnitId, target: UnitId) -> bool {
        let Some(menu) = transfermenu::TransferMenu::new(self.state_ref(), source, target) else {
            return false;
        };

        if let Some(unit) = self.universe.unit_mut(source) {
            unit.parent_unit = Some(target);
        }

        self.unit_menu = None;
        self.transfer_menu = Some(menu.with_area(self.map_rect()));
        true
    }
    /// Takes the open X-FER window out of the screen (every closing path) and
    /// returns the camera to the transport.
    ///
    /// # Owner specification
    ///
    /// Leaving the cargo (load/unload) screen — `Done` with either transfer
    /// direction, `Cancel`, `Esc` or a right click — must leave the camera on the
    /// unit that opened it: the transport being loaded or unloaded
    /// ([`transfermenu::TransferMenu::unit`], the C++ `source_unit`,
    /// `transfermenu.cpp:148-166`). The window keeps one unit id for both directions
    /// (the bar value only changes the sign), so the focus target needs no branch.
    ///
    /// # Oracle
    ///
    /// The C++ port does **not** move the camera on this path: `TransferMenu::Run`
    /// (`transfermenu.cpp:289-303`) only ends the modal loop, and `~TransferMenu`
    /// calls `GameManager_EnableMainMenu(SelectedUnit)` → `GameManager_MenuUnitSelect`
    /// (`game_manager.cpp:5242-5277`, `:7141`), which re-enables the buttons and
    /// resets `cursor`/`enter_mode` — neither touches `GameManager_MapViewCenter`.
    /// C++ centres the map view only on explicit requests
    /// (`GameManager_SelectNextUnit` `:1556-1558`, `UnitInfo::FollowUnit`
    /// `unitinfo.cpp:3600-3602`, the minimap/report screens and team switches). Like
    /// the build-menu centring (`ba20fb9e`), this is a port addition by the owner's
    /// decision (2026-12-01), not a 1:1 oracle path.
    ///
    /// Presentation only: the camera is not part of the match state, so the snapshot
    /// and the CRC do not change (`state-model.md`). A unit that has left the match
    /// has no cell to show, and the camera stays where it is.
    pub(crate) fn leave_transfer_menu(&mut self) -> Option<transfermenu::TransferMenu> {
        let menu = self.transfer_menu.take()?;

        self.center_camera_on_unit(menu.unit);

        Some(menu)
    }
    /// Closes the X-FER window without an order (C++ `Esc`/`Cancel`) and returns the
    /// camera to the transport ([`App::leave_transfer_menu`]).
    pub fn cancel_transfer(&mut self) -> Option<String> {
        let menu = self.leave_transfer_menu()?;
        // `TransferMenu::~TransferMenu` → `GameManager_EnableMainMenu(&*SelectedUnit)`
        // → `GameManager_MenuUnitSelect` resets `cursor`/`enter_mode`.
        self.hud.cursor_mode = 0;
        self.hud.enter_mode = false;

        Some(format!(
            "x-fer: отменено (было {})",
            transfermenu::amount_to_transfer(&menu)
        ))
    }
    /// `Done`/`Enter` — `unit1->transfer_cargo = cargo_transferred;
    /// ORDER_TRANSFER` (packet 08/**P3**).
    ///
    /// A zero amount, as in C++, gives no order (the menu simply
    /// closes). Returns a log line and the flag "the order was put into
    /// [`hud::HudState::pending`]».
    ///
    /// SDL/UI Stage B (B2): the two fields C++ stages on the unit before
    /// `Remote_SendNetPacket_08` (`transfer_cargo`, `parent_unit`) are carried **by
    /// packet 08/P3 itself** ([`transfermenu::transfer_order`] writes both), so the
    /// order command is the only mutation path here — no `unit_mut` write. Applied
    /// by [`App::flush_orders`] in a demo match or by the session driver in a
    /// network one.
    pub fn confirm_transfer(&mut self) -> Option<(String, bool)> {
        let menu = self.leave_transfer_menu()?;
        // As in `~TransferMenu`: `EnableMainMenu` → `MenuUnitSelect` resets
        // the cursor mode of the selected unit.
        self.hud.cursor_mode = 0;
        self.hud.enter_mode = false;
        let amount = transfermenu::amount_to_transfer(&menu);

        if amount == 0 {
            return Some(("x-fer: 0 — приказ не отдан".to_string(), false));
        }

        let Some(command) =
            transfermenu::transfer_order(self.state_ref(), menu.unit, menu.target, amount)
        else {
            return Some(("x-fer: юнит исчез".to_string(), false));
        };

        self.hud.pending.push(command);
        // `GameManager_TransferCargo` (`game_manager.cpp:4675`): voice `V_M224`
        // after a successful transfer.
        self.play_sfx(sfx::Sfx::Transfer);

        Some((
            format!("x-fer: {amount} ({:?} → {:?})", menu.cargo, menu.target),
            true,
        ))
    }
    /// `transfer amount N`/QA: the bar value with clipping (like a click on the bar).
    pub fn transfer_set_amount(&mut self, amount: i32) -> bool {
        let Some(menu) = self.transfer_menu.as_mut() else {
            return false;
        };
        menu.set_amount(amount);
        true
    }
    /// `transfer right|left`/QA: one bar step.
    pub fn transfer_adjust(&mut self, increase: bool) -> bool {
        let Some(menu) = self.transfer_menu.as_mut() else {
            return false;
        };
        menu.adjust(increase)
    }
    /// Input in the open X-FER window — [`transfermenu::TransferMenu::input`].
    ///
    /// A right click cancels the transfer like `Esc`: in C++ the window does not
    /// assign `RMB` (`TransferMenu::ProcessKey`, `transfermenu.cpp:101-154`), so this
    /// is a port addition by the owner's decision (2026-12-01), the same as the
    /// `RightClick` close of `BuildMenu` ([`crate::buildmenu`]).
    pub fn transfer_menu_input(
        &mut self,
        event: InputEvent,
    ) -> Option<transfermenu::TransferAction> {
        let mut menu = self.transfer_menu.take()?;
        let action = match event {
            InputEvent::RightClick(..) => {
                // `Esc` zeroes the amount before closing (`:105-107`); the right click
                // takes the same path so the log line reads the same.
                menu.amount = 0;
                transfermenu::TransferAction::Cancel
            }
            other => menu.input(other),
        };
        self.transfer_menu = Some(menu);
        Some(action)
    }
}
