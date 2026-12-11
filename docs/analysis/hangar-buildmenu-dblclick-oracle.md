# Hangar repair / Build menu description / Build menu double-click — oracle analysis

Three UI/behaviour divergences between the Klei C++ oracle
(`origins/max-cpp-port/`) and the Rust port (`game-client/`), with the oracle rule
(file:line), the port root cause and the change to make. Screens referenced by the
screen inventory (`game-assets/ui/screens/i/SCR.0000.102.003.png` — Build menu,
`SCR.0000.102.006.png` — Repair shop menu).

---

## 1. Repair / reload / upgrade in repair shops (Hangar / Dock / Depot / Barracks)

### Oracle

The repair-shop screen (`RepairShopMenu`, `repairshopmenu.cpp`) is the single place
where a stored unit is repaired, reloaded or upgraded. It lists the units held by the
shop and gives each slot its own `Activate`/`Reload`/`Repair`/`Upgrade` buttons.

- **Stored-unit list** (`repairshopmenu.cpp:527-538`): for a `HANGAR` the list walks
  `UnitsManager_MobileAirUnits`; for every other container it walks
  `UnitsManager_MobileLandSeaUnits`. A unit is "held" when
  `order == ORDER_IDLE && parent == shop` (`Access_IsHeldByUnit`,
  `access.cpp:1480-1490`).
- **Slots and buttons** (`repairshopmenu.cpp:377-428`): a `HANGAR` gets 4 slots on
  the `HANGRFRM` background with `is_shop = true` (`:394`); the other containers get
  6 slots on `DEPOTFRM` with `is_shop = unit->flags & STATIONARY` (`:423`). Only
  `is_shop == true` slots create the `Reload`/`Repair`/`Upgrade` buttons
  (`repairshopmenu.cpp:173-202`), i.e. the stationary repair-shop buildings
  (`HANGAR`/`DOCK`/`DEPOT`/`BARRACKS`) do, the mobile transports (`AIRTRANS`/
  `SEATRANS`/`CLNTRANS`) do not.
- **Viability predicates** (`repairshopmenu.cpp`):
  - `IsReloadViable` `:608-624` — `target.ammo < ATTRIB_AMMO` and the shop complex
    has `materials.raw > 0`;
  - `IsRepairViable` `:626-642` — `target.hits < ATTRIB_HITS` and
    `materials.raw > 0`;
  - `IsUpgradeViable` `:644-655` — not `REGENERATING_UNIT`, has upgradable
    attributes, and `materials.raw >= GetUpgradeCost()`;
  - `IsActivateViable` `:657-659` — `!(MOBILE_AIR_UNIT) || speed > 0` (an aircraft
    with no movement left cannot leave).
- **Order issuing** (`repairshopmenu.cpp:693-733`): `Reload`/`Repair`/`Upgrade` set
  `repairshop->SetParent(target_unit)` and
  `UnitsManager_SetNewOrder(repairshop, ORDER_RELOAD/ORDER_REPAIR/ORDER_UPGRADE,
  ORDER_STATE_INIT)`, then `UnitsManager_ProcessOrders()`.
- **Order processing** (`units_manager.cpp`):
  `UnitsManager_ProcessOrderRepair` `:3124-3128`,
  `UnitsManager_ProcessOrderReload` `:3130-3134`,
  `UnitsManager_ProcessOrderUpgrade` `:3228-3232` — they delegate to
  `UnitInfo::ProcessRepair` (`unitinfo.cpp:5258-5292`),
  `UnitInfo::Reload` (`unitinfo.cpp:4301-4337`) and `UnitInfo::Upgrade`
  (`unitinfo.cpp:4339-4398`, which calls `UpgradeInt` `unitinfo.cpp:3969-4012`).
  `UnitInfo::Repair` itself is `unitinfo.cpp:4213-4229`.
- **Air vs ground**:
  - `TaskRepair::GetRepairShopType` (`taskrepair.cpp:170-191`) maps `MOBILE_AIR_UNIT`
    → `HANGAR`, `MOBILE_SEA_UNIT` → `DOCK`, `MOBILE_LAND_UNIT` → `DEPOT`,
    `INFANTRY`/`COMMANDO` → `BARRACKS`;
  - `TaskReload::SelectOperator` (`taskreload.cpp:38-39`) returns early for
    `MOBILE_AIR_UNIT`: aircraft have **no mobile reload operator** (no `SPLYTRCK`/
    `CARGOSHP` equivalent), so an aircraft is reloaded/repaired/upgraded only by the
    stationary `HANGAR` itself.

### Port root

There is **no air-specific condition** blocking it — the whole shop repair/reload/
upgrade feature is simply not ported:

- `max_app/src/repairshopmenu.rs:49-52` (module header) states that the
  `Reload`/`Repair`/`Upgrade` buttons (and their `…All` variants) are **not ported**:
  the screen is only the "which stored unit" selector of an earlier manual-run
  defect. `RepairShopAction` (`:209-219`) has only `None`/`Activate`/`Done`/`Help`.
  `is_hangar` only changes the slot geometry (`:263-284`), and `activate_viable`
  (`:635-637`) gates only `Activate`.
- The core processors are stubs: `max_core/src/unit_order/orders_misc.rs:15-27`
  `process_order_repair` and `:228-235` `process_order_upgrade` are `TODO(P3)`.
  `process_order_reload` `:31-58` **is** ported.

So the reason "you cannot repair/reload/upgrade in the hangar" is that the buttons do
not exist and two of the three order processors are empty — for every shop type, not
just for aircraft.

### What to change

1. Extend `RepairShopMenu` (and `RepairShopAction`) with the per-slot
   `Reload`/`Repair`/`Upgrade` buttons plus the `…All` variants, and the viability
   checks `is_reload_viable`/`is_repair_viable`/`is_upgrade_viable` (mirror
   `repairshopmenu.cpp:608-655`). Each action must stage the shop with
   `parent = target` and issue `ORDER_RELOAD`/`ORDER_REPAIR`/`ORDER_UPGRADE`
   (`repairshopmenu.cpp:693-733`).
2. Implement `process_order_repair` and `process_order_upgrade` in
   `max_core/src/unit_order/orders_misc.rs` (port `UnitInfo::Repair`/`ProcessRepair`
   and `UpgradeInt`/`GetUpgradeCost` with the complex-materials accounting).

---

## 2. Build menu portrait description and the extra "debug" text

### Oracle

`AbstractBuildMenu::Draw` (`buildmenu.cpp:509-543`) draws, for the selected building:

1. the `P_*` portrait (big image 300×240) at `(11,13)` (`:526-528`);
2. the characteristics table `UnitStats_DrawStats` — name/cost and the stat rows —
   in `stats_background` `(11,293,250,174)` (`:531-536`);
3. the description `base_unit.GetDescription()` over the portrait area at
   `(16,17,290,230)` with `GNW_TEXT_OUTLINE | 0xA2` (`:538-543`).

The description is **shown by default**: `button_description_rest_state` is a static
initialised `{true}` (`abstractmenu.hpp:30`), shared by `AbstractMenu` and therefore
by `AbstractBuildMenu`. The build menu draws **no status/hint line**; the inactive
1×/2×/4× `Turns`/`Cost` numbers use `0xA2` (`buildmenu.cpp:581,593,613,643`).

### Port root

- **Description hidden by default.** `BuildMenu::new` sets
  `show_description: false` (`max_app/src/buildmenu.rs:349`); the oracle default is
  `true`. The description is only drawn after the `BLDDES` toggle button is pressed
  (`buildmenu.rs:528-531` → `buildmenu/draw.rs:235-239` → `mobilize::draw_description`).
- **Extra status line.** `buildmenu/draw.rs:280-294` draws a port-only line
  `"Enter: build  Esc: cancel  1/2/3: speed"` at `(11,466)` — the oracle has no such
  line (it is the same class of on-screen diagnostics that `debug_text.rs` describes:
  "the original game screens carry no status/help line").
- **Shared description box mismatch.** The build menu reuses
  `mobilize::draw_description`, whose box is
  `mobilize::DESCRIPTION = (PORTRAIT.ulx + 16, PORTRAIT.uly + 17, 280, 230)`
  (`mobilize.rs:213`) — the `CargoMenu` geometry. The `BuildMenu` oracle uses
  `(16,17,290,230)` in the 640×480 window (`buildmenu.cpp:541`), i.e. the port draws
  the description 11/13 px further right/down and 10 px narrower.
- On the "magenta": the extra text/numbers are coloured through
  `setup::YELLOW`/`dim` (`buildmenu/draw.rs:48,258-264,292`).
  `setup::YELLOW = (162, 8, 199)` (`setup.rs:93`) is `Fonts_BrightYellowColor`
  (`fonts.cpp:28`), whose `FontColor{base, outline, shadow}` base is palette index
  `0xA2` (the normal text colour); `dim` is index `0x5A`. The `0xA2` values match
  the oracle, so the visually "magenta" artefact on the screenshot is the added
  status/hint line (and the misplaced description box), not the speed numbers — the
  exact hue should be confirmed visually against the real frame (see AGENTS.md §8).

### What to change

1. Default `show_description = true` in `BuildMenu::new` (match
   `abstractmenu.hpp:30`).
2. Remove the `"Enter: build …"` status line, or gate it behind
   `debug_text::enabled()` like the other port diagnostics.
3. Give the build menu its own description box `(16,17,290,230)` (frame
   coordinates) instead of reusing `mobilize::DESCRIPTION` `(27,30,280,230)`.

---

## 3. Double-click in the build menu (factory queue)

### Oracle

The original has no timer-based double-click: "double-click" is **a click on the
already-selected row**, and the second click activates the row.

- `UnitTypeSelector::ProcessKeys` (`unittypeselector.cpp:176-184`): when the clicked
  row `position` equals the currently selected `page_max_index`, it fires
  `Select(1)`; otherwise it selects the row and fires `Select(0)`.
- `AbstractBuildMenu::Select` (`buildmenu.cpp:489-507`): `mode == true` → `Build()`
  (a mobile builder commits the order), `mode == false` → redraw.
- `FactoryBuildMenu::Select` (`buildmenu.cpp:1208-1238`):
  - click on the **available list** with `mode == true` → `AddSelection()`
    (`:1240-1248`) — add the selected type to the build queue;
  - click on the **queue** with `mode == true` → `RemoveSelection()`
    (`:1250-1256`) — remove the selected queue element.
- The `Build` (key 1000) and `Delete` (key 1001) buttons call the same
  `AddSelection`/`RemoveSelection` (`buildmenu.cpp:1107-1113`, `:1130-1133`).

Because the menu opens with `page_max_index = 0` (row 0 already highlighted,
`unittypeselector.cpp:49-50`), a single click on row 0 already counts as "the same
row again" and activates it.

### Port root

`BuildMenu::click` (`max_app/src/buildmenu.rs:456-547`) has **no
"already-selected → activate" branch**:

- a click on an available-list row always calls `select(index)`
  (`buildmenu.rs:458-467`);
- a click on a queue row always calls `select_queue(index)` (`:469-478`);
- add/remove happen only through the explicit `FACTORY_ADD` / `QUEUE_DELETE`
  buttons (`:513-521`).

So a double-click on an item just re-selects it and does nothing; it neither adds a
list item to the queue nor removes a queue item.

### What to change

In `BuildMenu::click`:

- available list (factory): if `index == self.selected` → `add_to_queue()`
  (mirror `FactoryBuildMenu::Select` + `AddSelection`), otherwise `select(index)`;
- queue: if `index == self.queue_selected` → `remove_from_queue()` (mirror
  `RemoveSelection`), otherwise `select_queue(index)`;
- available list (mobile builder): if `index == self.selected` → return
  `BuildMenuAction::Commit` (mirror `AbstractBuildMenu::Select` → `Build()`).

`add_to_queue`/`remove_from_queue`/`select`/`select_queue` already exist in
`max_app/src/buildmenu/queue.rs:9-98`; only the click dispatch needs the
already-selected check.
