//! Repair shop screen — C++ `RepairShopMenu` (`origins/max-cpp-port/src/repairshopmenu.cpp`).
//!
//! # Why it exists
//!
//! The `activate` item of the command menu opens the repair shop of a container
//! (`UnitsManager_Popup_InitRepairShops` → `UnitsManager_Popup_OnClick_Activate`,
//! `units_manager.cpp:997-1009` → `RepairShopMenu_Menu`). The screen lists the
//! **stored units** in numbered slots and every slot has its own `Activate`
//! button (`RepairShopSlot_OnClick_Activate`, `repairshopmenu.cpp:737-745`), so
//! the player chooses *which* unit leaves the hold. The port used to release the
//! first stored unit automatically (the manual-run defect: "Activate unloads the
//! first one without asking").
//!
//! # Containers
//!
//! `CLNTRANS`/`SEATRANS`/`AIRTRANS` (transports) and `BARRACKS`/`DEPOT`/`HANGAR`/
//! `DOCK` (repair-shop buildings) — `InitKind::RepairShops` in
//! [`crate::unitmenu`]. The slot list is built exactly like
//! `RepairShopMenu::RepairShopMenu` (`:527-538`): every unit whose parent is the
//! container and whose order is `ORDER_IDLE`/`ORDER_STATE_STORE`, in
//! `Access_IsHeldByUnit` order — the mobile lists walked from `Begin()`
//! (`GameState::unit_ids_in_order` walks the same lists in the same order).
//!
//! # Layout (`repairshopmenu.cpp:363-563`)
//!
//! The window is `HANGRFRM` for a `HANGAR`, otherwise `DEPOTFRM` — both are
//! 640×480 big images at `(0,0)` (the header's `ulx/uly` are zero), i.e. the
//! dialogue covers the whole frame like `ALLOCFRM`.
//!
//! | Slots | `ulx` | `uly` | picture | stats |
//! |---|---|---|---|---|
//! | 6 (generic) | `(i % 3) * 155 + 17` | `(i / 3) * 235 + 9` | 128×128 | `(ulx+3, uly+140)-(ulx+125, uly+170)` |
//! | 4 (`HANGAR`) | `(i & 1) * 226 + 18` | `(i / 2) * 235 + 9` | 200×128 | `(ulx+38, uly+140)-(ulx+160, uly+170)` |
//!
//! The `Activate` button of a slot sits at `(stats.ulx − 12, stats.uly + 42)`
//! (`DPTBAY_U/D`, caption `_(2443)` "Activate", caption box 70×21).
//! A **stationary repair shop** adds `Reload` at `(stats.ulx − 12, stats.uly + 67)`
//! (`_(bdc0)`), `Repair` at `(stats.ulx + 63, stats.uly + 42)` (`_(1196)`) and
//! `Upgrade` at `(stats.ulx + 63, stats.uly + 67)` (`_(7ec0)`) — all four on the
//! `DPTBAY` picture; a mobile transport has only `Activate`
//! (`repairshopmenu.cpp:173-202`, `:394`, `:423`).
//! `Done` is at `(511,372)` (`DPTMNUUP/DN`, `_(27af)`), the `… All` column at
//! `(511,277)`/`(511,302)`/`(511,327)` (`Reload All` `_(e609)`, `Repair All`
//! `_(670f)`, `Upgrade All` `_(003c)`), the material stock at `(520,53)`/
//! `(529,76)`/`(546,106,20,115)`; the page arrows at `(504,426)`/`(530,426)`
//! (`DPTUP_*`/`DPTDN_*`), help at `(584,426)` (`DPTHP_*`). `unit_slot_index`
//! pages by `unit_slots_per_screen`; an arrow is disabled when it cannot move
//! (`UpdateButtons`, `:1008-1025`).
//!
//! # Orders
//!
//! `Reload`/`Repair`/`Upgrade` set the shop's `parent` to the target unit and
//! issue `ORDER_RELOAD`/`ORDER_REPAIR`/`ORDER_UPGRADE` in `ORDER_STATE_INIT`
//! (`repairshopmenu.cpp:693-733`); the processors live in
//! `max_core::unit_order` (`UnitInfo::Reload`/`ProcessRepair`/`Upgrade`). The
//! `… All` variants repeat the action for every stored unit whose predicate still
//! holds. The viability predicates mirror `IsReloadViable`/`IsRepairViable`/
//! `IsUpgradeViable` (`:608-655`): raw materials of the shop complex for reload
//! and repair, and `GetUpgradeCost()` for an upgradeable, not regenerating unit.
//!
//! # Differences from the oracle
//!
//! * the slot **picture** is the oracle's armory portrait `A_*`
//!   (`Unit::GetArmoryPortrait`, 128×128; aircraft 200×128), drawn over the
//!   `E_DOCK` frame for a `DOCK` (`repairshopmenu.cpp:243-251`, `:412-415`); the
//!   statistics are the `ReportStats_DrawRow` rows with the `SI_*`/`EI_*` icons
//!   ([`crate::panels::draw_report_stat_row`], `reportstats.cpp:213-284`) — the
//!   mechanics (which unit is listed and released) are the same;
//! * the slot buttons are drawn only for a slot that holds a unit (the oracle
//!   registers the disabled pictures of every slot button even for an empty slot);
//!   `Activate All` (`repairshopmenu.cpp:440-450`, `:792-852`) is not ported —
//!   the per-slot `Activate` and the `Reload`/`Repair`/`Upgrade` (`… All`)
//!   buttons are;
//! * the keyboard (`1..6` — activate a slot, `Up`/`Down` — page, `H`/`?` — help,
//!   `Esc`/`Enter` — Done) is a Rust client extension: in C++ the dialogue is
//!   mouse-only (`Esc`/`KP_ENTER` close it), and headless QA has no mouse.
//!
//! The live turn-timer countdown is redrawn over this full-screen modal exactly as
//! `GameManager_DrawTimer` does for any top window (`game_manager.cpp:2141-2191`,
//! [`crate::panels::draw_modal_turn_timer`]); the window owns no counter of its own.
//!
//! # State
//!
//! Everything here is UI: [`RepairShopMenu`] is not part of the snapshot/CRC.
//! Choosing a slot only *selects* the stored unit / issues the oracle's order
//! (`RepairShopMenu::Activate`, `Reload`/`Repair`/`Upgrade`), so the simulation
//! changes exactly as in C++.
use max_assets::image::{BigImage, SimpleImage};
use max_core::enums::{unit_flags, UnitOrder, UnitType};
use max_core::unit::UnitId;
use max_core::unit_values::{ATTRIB_AMMO, ATTRIB_HITS, ATTRIB_STORAGE};
use max_core::universe::StateRef;
use max_core::UnitListKind;
use max_render::buffer::PixelRect;

use crate::menu::MenuButtonPair;
use crate::ui::Key;

/// Number of slot pictures a `RepairShopMenu` object has
/// (`REPAIRSHOP_SLOT_COUNT`, `repairshopmenu.cpp:43`).
pub const SLOT_COUNT: usize = 6;
/// Slots per screen for a generic shop (`unit_slots_per_screen = 6`,
/// `repairshopmenu.cpp:406`).
pub const SLOTS_PER_SCREEN: usize = 6;
/// Slots per screen for a `HANGAR` (`REPAIRSHOP_SLOT_COUNT - 2`,
/// `repairshopmenu.cpp:382`).
pub const HANGAR_SLOTS_PER_SCREEN: usize = 4;
/// Slot picture for a generic shop — 128×128 (`:418-420`).
pub const SLOT_IMAGE: (i32, i32) = (128, 128);
/// Slot picture for a `HANGAR` — 200×128 (`:390-391`).
pub const HANGAR_SLOT_IMAGE: (i32, i32) = (200, 128);
/// Slot statistics box width (`:421-422`: `ulx+3 .. ulx+125`).
pub const SLOT_STATS_WIDTH: i32 = 122;
/// Slot statistics box height (`:421-422`: `uly+140 .. uly+170`).
pub const SLOT_STATS_HEIGHT: i32 = 30;
/// `Activate` caption box (`rect_init(&unit_slot_button_area, 0, 0, 70, 21)`).
pub const ACTIVATE_CAPTION: (i32, i32) = (70, 21);
/// `Activate` caption — `_(2443)` (`language.json`, en-US).
pub const CAPTION_ACTIVATE: &str = "Activate";
/// `Reload` caption — `_(bdc0)`.
pub const CAPTION_RELOAD: &str = "Reload";
/// `Repair` caption — `_(1196)`.
pub const CAPTION_REPAIR: &str = "Repair";
/// `Upgrade` caption — `_(7ec0)`.
pub const CAPTION_UPGRADE: &str = "Upgrade";
/// `Reload All` caption — `_(e609)`.
pub const CAPTION_RELOAD_ALL: &str = "Reload All";
/// `Repair All` caption — `_(670f)`.
pub const CAPTION_REPAIR_ALL: &str = "Repair All";
/// `Upgrade All` caption — `_(003c)`.
pub const CAPTION_UPGRADE_ALL: &str = "Upgrade All";
/// `Material in Complex` label — `_(c46e)` (`repairshopmenu.cpp:508`).
pub const CAPTION_MATERIAL_IN_COMPLEX: &str = "Material in Complex";
/// `Done` caption — `_(27af)` (`language.json`, en-US).
pub const CAPTION_DONE: &str = "Done";
/// `Done` button — `(511, 372)`, `DPTMNUUP/DN`.
pub const DONE_RECT: PixelRect = PixelRect::new(511, 372, 90, 23);
/// `Reload All` — `(511, 277)`, `DPTMNUUP/DN` (`repairshopmenu.cpp:479`).
pub const RELOAD_ALL_RECT: PixelRect = PixelRect::new(511, 277, 90, 23);
/// `Repair All` — `(511, 302)` (`repairshopmenu.cpp:486`).
pub const REPAIR_ALL_RECT: PixelRect = PixelRect::new(511, 302, 90, 23);
/// `Upgrade All` — `(511, 327)` (`repairshopmenu.cpp:493`).
pub const UPGRADE_ALL_RECT: PixelRect = PixelRect::new(511, 327, 90, 23);
/// `Material in Complex` label — `(520, 53, 72, 20)`, `_(c46e)`
/// (`repairshopmenu.cpp:508`).
pub const RAW_LABEL_RECT: PixelRect = PixelRect::new(520, 53, 72, 20);
/// Material bar — `(546, 106, 20, 115)` (`repairshopmenu.cpp:500`).
pub const RAW_BAR_RECT: PixelRect = PixelRect::new(546, 106, 20, 115);
/// Material value box — `(529, 76, 54, 12)` (`repairshopmenu.cpp:503`).
pub const RAW_VALUE_RECT: PixelRect = PixelRect::new(529, 76, 54, 12);
/// Page up — `(504, 426)`, `DPTUP_UP/DPTUP_DN`.
pub const PAGE_UP_RECT: PixelRect = PixelRect::new(504, 426, 26, 23);
/// Page down — `(530, 426)`, `DPTDN_UP/DPTDN_DN`.
pub const PAGE_DOWN_RECT: PixelRect = PixelRect::new(530, 426, 26, 23);
/// Help — `(584, 426)`, `DPTHP_UP/DPTHP_DN`.
pub const HELP_RECT: PixelRect = PixelRect::new(584, 426, 26, 23);
/// Window size of `DEPOTFRM`/`HANGRFRM` (`ImageBigHeader.width/height`).
pub const WINDOW_SIZE: (i32, i32) = (640, 480);

/// Resources of the repair shop screen (`DEPOTFRM`/`HANGRFRM` + `DPT*`).
#[derive(Debug, Clone)]
pub struct RepairShopAssets {
    /// `DEPOTFRM` 640×480 — the generic shop background.
    pub depot_background: Option<BigImage>,
    /// `HANGRFRM` 640×480 — the `HANGAR` background.
    pub hangar_background: Option<BigImage>,
    /// `DPTBAYUP/DN` — the per-slot `Activate` button.
    pub activate: Option<MenuButtonPair>,
    /// `DPTUP_UP/DN` — page up.
    pub page_up: Option<MenuButtonPair>,
    /// `DPTUP_X` — the disabled (gray) picture of page up.
    pub page_up_disabled: Option<SimpleImage>,
    /// `DPTDN_UP/DN` — page down.
    pub page_down: Option<MenuButtonPair>,
    /// `DPTDN_X` — the disabled (gray) picture of page down.
    pub page_down_disabled: Option<SimpleImage>,
    /// `DPTHP_UP/DN` — help.
    pub help: Option<MenuButtonPair>,
    /// `DPTMNUUP/DN` — `Done`.
    pub done: Option<MenuButtonPair>,
    /// `E_DOCK` 128×128 — the frame behind every slot of a `DOCK`
    /// (`RepairShopMenu::RepairShopMenu`, `repairshopmenu.cpp:412-415`).
    pub dock_frame: Option<BigImage>,
    /// `VERTRAW` — the vertical material bar (`LoadVerticalBar`, `:1089`).
    pub raw_bar: Option<SimpleImage>,
    /// `A_*` armory portraits by unit type (`Unit::GetArmoryPortrait`) — the
    /// slot pictures of `RepairShopSlot::Draw` (`repairshopmenu.cpp:243-245`).
    ///
    /// Loaded once per asset load (36 resources, 128×128 for land/sea units and
    /// 200×128 for aircraft — exactly the slot picture sizes). `Arc` keeps a
    /// clone of [`RepairShopAssets`] cheap.
    armory_portraits: std::collections::HashMap<UnitType, std::sync::Arc<BigImage>>,
}

impl RepairShopAssets {
    /// Loads the resources; a missing part is not an error (the screen is skipped).
    pub fn load(archive: &max_assets::res::ResArchive) -> Self {
        let simple = |name: &str| -> Option<SimpleImage> {
            archive
                .read(name)
                .ok()
                .and_then(|bytes| SimpleImage::decode(bytes).ok())
        };
        let big = |name: &str| -> Option<BigImage> {
            archive
                .read(name)
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok())
        };
        let pair = |up: &str, down: &str| -> Option<MenuButtonPair> {
            Some(MenuButtonPair::new(simple(up)?, simple(down)?))
        };

        // `Unit::GetArmoryPortrait()` → `A_*` from `MAX.RES` (the same archive as the
        // window backgrounds). Missing resources are skipped, not a load failure.
        let armory_portraits = UnitType::ALL
            .iter()
            .filter_map(|unit_type| {
                let name = crate::cargo_unit_data::unit_armory_portrait(*unit_type)?;
                let image = big(name)?;

                Some((*unit_type, std::sync::Arc::new(image)))
            })
            .collect();

        Self {
            depot_background: big("DEPOTFRM"),
            hangar_background: big("HANGRFRM"),
            activate: pair("DPTBAYUP", "DPTBAYDN"),
            page_up: pair("DPTUP_UP", "DPTUP_DN"),
            page_up_disabled: simple("DPTUP_X"),
            page_down: pair("DPTDN_UP", "DPTDN_DN"),
            page_down_disabled: simple("DPTDN_X"),
            help: pair("DPTHP_UP", "DPTHP_DN"),
            done: pair("DPTMNUUP", "DPTMNUDN"),
            dock_frame: big("E_DOCK"),
            raw_bar: simple("VERTRAW"),
            armory_portraits,
        }
    }

    /// `Unit::GetArmoryPortrait()` picture of a stored unit (`None` — `INVALID_ID`).
    pub fn armory_portrait(&self, unit_type: UnitType) -> Option<&BigImage> {
        self.armory_portraits
            .get(&unit_type)
            .map(|image| image.as_ref())
    }

    /// The window can be drawn: the background and the slot button are present.
    pub fn is_ready(&self) -> bool {
        self.depot_background.is_some() && self.activate.is_some() && self.done.is_some()
    }

    /// Background by shop type (`HANGR` → `HANGRFRM`, otherwise `DEPOTFRM`).
    pub fn background(&self, hangar: bool) -> Option<&BigImage> {
        if hangar {
            self.hangar_background
                .as_ref()
                .or(self.depot_background.as_ref())
        } else {
            self.depot_background.as_ref()
        }
    }
}

/// What to do after input in the repair shop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairShopAction {
    /// Change nothing (paging happened inside the menu).
    None,
    /// `RepairShopSlot_OnClick_Activate` — release this stored unit.
    Activate(UnitId),
    /// `RepairShopSlot_OnClick_Reload` (`repairshopmenu.cpp:747`) — reload the
    /// stored unit from the shop's complex.
    Reload(UnitId),
    /// `RepairShopSlot_OnClick_Repair` (`:763`).
    Repair(UnitId),
    /// `RepairShopSlot_OnClick_Upgrade` (`:779`).
    Upgrade(UnitId),
    /// `RepairShopMenu_OnClick_ReloadAll` (`:854`).
    ReloadAll,
    /// `RepairShopMenu_OnClick_RepairAll` (`:875`).
    RepairAll,
    /// `RepairShopMenu_OnClick_UpgradeAll` (`:896`).
    UpgradeAll,
    /// `RepairShopMenu_OnClick_Done`/`Esc` — close the window.
    Done,
    /// `RepairShopMenu_OnClick_Help` — `HelpMenu_Menu("TRANSFER_SETUP")`.
    Help,
}

/// Is the type a repair shop (`UnitsManager_Popup_InitRepairShops`)?
pub fn is_repair_shop(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::AirTransport
            | UnitType::ArmouredPersonnelCarrier
            | UnitType::SeaTransport
            | UnitType::Barracks
            | UnitType::Depot
            | UnitType::Hangar
            | UnitType::Dock
    )
}

/// Is the type one of the two ported slot-screen variants? (for the menu item)
pub fn has_slot_screen(unit_type: UnitType) -> bool {
    is_repair_shop(unit_type)
}

/// `RepairShopMenu` — the slot list of one container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepairShopMenu {
    /// The container (`repairshop`).
    pub shop: UnitId,
    /// Stored units in `Access_IsHeldByUnit` order (`units`, `:527-538`).
    pub units: Vec<UnitId>,
    /// First visible slot (`unit_slot_index`).
    pub slot_index: usize,
    /// Visible slots (`unit_slots_per_screen`).
    pub slots_per_screen: usize,
    /// `repairshop->GetUnitType() == HANGAR` (`HANGRFRM` + 4 slots).
    pub is_hangar: bool,
    /// `repairshop->GetUnitType() == DOCK` — the slots carry the `E_DOCK` frame
    /// (`repairshopmenu.cpp:412-415`).
    pub is_dock: bool,
    /// `is_shop` of `RepairShopSlot` (`:394`, `:423`): the stationary repair-shop
    /// buildings own the `Reload`/`Repair`/`Upgrade` buttons and the `… All`
    /// column; a mobile transport has only `Activate`.
    pub is_shop: bool,
    /// `raw_material_in_complex` (`:512`) — the complex stock at open, the height
    /// reference of the material bar.
    pub raw_in_complex: i32,
}

impl RepairShopMenu {
    /// Builds the slot list for a container; `None` — not a repair-shop type.
    pub fn new(state: StateRef<'_>, shop: UnitId) -> Option<Self> {
        let unit = state.unit(shop)?;
        if !is_repair_shop(unit.unit_type) {
            return None;
        }

        let is_hangar = unit.unit_type == UnitType::Hangar;
        // `repairshopmenu.cpp:527-538`: a `HANGAR` lists the mobile air units,
        // every other container the mobile land/sea ones.
        let kind = if is_hangar {
            UnitListKind::MobileAir
        } else {
            UnitListKind::MobileLandSea
        };
        let units: Vec<UnitId> = state
            .unit_list(kind)
            .iter()
            .copied()
            .filter(|id| {
                state.unit(*id).is_some_and(|stored| {
                    stored.orders == UnitOrder::Idle && stored.parent_unit == Some(shop)
                })
            })
            .collect();
        let raw_in_complex = unit
            .complex
            .map(|complex| state.get_cargo_info(unit.team, complex).0.raw)
            .unwrap_or(0);

        Some(Self {
            shop,
            units,
            slot_index: 0,
            slots_per_screen: if is_hangar {
                HANGAR_SLOTS_PER_SCREEN
            } else {
                SLOTS_PER_SCREEN
            },
            is_hangar,
            is_dock: unit.unit_type == UnitType::Dock,
            is_shop: unit.flags & unit_flags::STATIONARY != 0,
            raw_in_complex,
        })
    }

    /// `RepairShopSlot::Draw` picture rectangle of a **screen** slot (`0..slots_per_screen`).
    pub fn slot_image_rect(&self, slot: usize) -> PixelRect {
        let (ulx, uly) = if self.is_hangar {
            ((slot as i32 & 1) * 226 + 18, (slot as i32 / 2) * 235 + 9)
        } else {
            ((slot as i32 % 3) * 155 + 17, (slot as i32 / 3) * 235 + 9)
        };
        let (width, height) = if self.is_hangar {
            HANGAR_SLOT_IMAGE
        } else {
            SLOT_IMAGE
        };

        PixelRect::new(ulx, uly, width, height)
    }

    /// Statistics box of a screen slot (`unit_stats_bounds`).
    pub fn slot_stats_rect(&self, slot: usize) -> PixelRect {
        let image = self.slot_image_rect(slot);
        let offset = if self.is_hangar { 38 } else { 3 };

        PixelRect::new(
            image.ulx + offset,
            image.uly + 140,
            SLOT_STATS_WIDTH,
            SLOT_STATS_HEIGHT,
        )
    }

    /// `Activate` button of a screen slot (`unit_stats_bounds->ulx - 12`,
    /// `unit_stats_bounds->uly + 42`).
    pub fn activate_rect(&self, slot: usize) -> PixelRect {
        let stats = self.slot_stats_rect(slot);

        PixelRect::new(
            stats.ulx - 12,
            stats.uly + 42,
            ACTIVATE_CAPTION.0,
            ACTIVATE_CAPTION.1,
        )
    }

    /// `Reload` button of a screen slot (`unit_stats_bounds->ulx - 12`,
    /// `unit_stats_bounds->uly + 67`).
    pub fn reload_rect(&self, slot: usize) -> PixelRect {
        let activate = self.activate_rect(slot);

        PixelRect::new(
            activate.ulx,
            activate.uly + 25,
            ACTIVATE_CAPTION.0,
            ACTIVATE_CAPTION.1,
        )
    }

    /// `Repair` button of a screen slot (`unit_stats_bounds->ulx + 63`,
    /// `unit_stats_bounds->uly + 42`).
    pub fn repair_rect(&self, slot: usize) -> PixelRect {
        let activate = self.activate_rect(slot);

        PixelRect::new(
            activate.ulx + 75,
            activate.uly,
            ACTIVATE_CAPTION.0,
            ACTIVATE_CAPTION.1,
        )
    }

    /// `Upgrade` button of a screen slot (`unit_stats_bounds->ulx + 63`,
    /// `unit_stats_bounds->uly + 67`).
    pub fn upgrade_rect(&self, slot: usize) -> PixelRect {
        let activate = self.activate_rect(slot);

        PixelRect::new(
            activate.ulx + 75,
            activate.uly + 25,
            ACTIVATE_CAPTION.0,
            ACTIVATE_CAPTION.1,
        )
    }

    /// `repairshop->GetComplex()->GetCargoInfo(materials, capacity)` — the raw
    /// material stock of the shop's complex (`0` without a complex).
    fn complex_raw(&self, state: StateRef<'_>) -> i32 {
        state
            .unit(self.shop)
            .and_then(|shop| shop.complex)
            .map(|complex| state.get_cargo_info(self.shop_team(state), complex).0.raw)
            .unwrap_or(0)
    }

    /// Team of the shop (the repair-shop list and the complex belong to one team).
    fn shop_team(&self, state: StateRef<'_>) -> max_core::team::TeamId {
        state
            .unit(self.shop)
            .map(|shop| shop.team)
            .unwrap_or(max_core::team::TeamId::RED)
    }

    /// `RepairShopMenu::IsReloadViable` (`:608-624`): the unit is short of ammo
    /// and the complex has raw materials.
    pub fn is_reload_viable(&self, state: StateRef<'_>, target: UnitId) -> bool {
        let Some(unit) = state.unit(target) else {
            return false;
        };

        i32::from(unit.ammo) < unit.base_values.get_attribute(ATTRIB_AMMO)
            && self.complex_raw(state) > 0
    }

    /// `RepairShopMenu::IsRepairViable` (`:626-642`): the unit is damaged and the
    /// complex has raw materials.
    pub fn is_repair_viable(&self, state: StateRef<'_>, target: UnitId) -> bool {
        let Some(unit) = state.unit(target) else {
            return false;
        };

        i32::from(unit.hits) < unit.base_values.get_attribute(ATTRIB_HITS)
            && self.complex_raw(state) > 0
    }

    /// `RepairShopMenu::IsUpgradeViable` (`:644-655`): not a regenerating unit,
    /// with an attribute below the team row, and the complex can pay
    /// `GetUpgradeCost()`.
    pub fn is_upgrade_viable(&self, state: StateRef<'_>, target: UnitId) -> bool {
        let Some(unit) = state.unit(target) else {
            return false;
        };

        if unit.flags & unit_flags::REGENERATING_UNIT != 0 {
            return false;
        }

        let Some(team_units) = state.team_units().get(unit.team.0 as usize) else {
            return false;
        };
        let Some(current) = team_units.current_values.get(unit.unit_type as usize) else {
            return false;
        };

        unit.has_upgradeable_attributes(current)
            && self.complex_raw(state) >= max_core::get_upgrade_cost(unit)
    }

    /// Whether any stored unit of the list can be reloaded (`UpdateButtons`,
    /// `:1038-1050`).
    pub fn any_reload_viable(&self, state: StateRef<'_>) -> bool {
        self.units
            .iter()
            .any(|unit| self.is_reload_viable(state, *unit))
    }

    /// Whether any stored unit can be repaired.
    pub fn any_repair_viable(&self, state: StateRef<'_>) -> bool {
        self.units
            .iter()
            .any(|unit| self.is_repair_viable(state, *unit))
    }

    /// Whether any stored unit can be upgraded.
    pub fn any_upgrade_viable(&self, state: StateRef<'_>) -> bool {
        self.units
            .iter()
            .any(|unit| self.is_upgrade_viable(state, *unit))
    }

    /// Stored unit shown in a screen slot (relative to `slot_index`).
    pub fn visible_unit(&self, slot: usize) -> Option<UnitId> {
        self.units.get(self.slot_index + slot).copied()
    }

    /// `unit_slot_index + unit_slots_per_screen < units.GetCount()`.
    pub fn can_page_down(&self) -> bool {
        self.slot_index + self.slots_per_screen < self.units.len()
    }

    /// `unit_slot_index > 0`.
    pub fn can_page_up(&self) -> bool {
        self.slot_index > 0
    }

    /// `RepairShopMenu_OnClick_UpArrow`: `slow_index -= slots_per_screen`, clipped at 0.
    pub fn page_up(&mut self) {
        self.slot_index = self.slot_index.saturating_sub(self.slots_per_screen);
    }

    /// `RepairShopMenu_OnClick_DownArrow`: `+= slots_per_screen` if the next page exists.
    pub fn page_down(&mut self) {
        if self.can_page_down() {
            self.slot_index += self.slots_per_screen;
        }
    }

    /// Mouse click in the 640×480 frame.
    ///
    /// The `Reload`/`Repair`/`Upgrade` buttons are enabled only when their
    /// viability predicate holds (`RepairShopSlot::UpdateButtons`, `:331-361`), so
    /// a click on a disabled button does nothing — like the original.
    pub fn click(&mut self, state: StateRef<'_>, x: i32, y: i32) -> RepairShopAction {
        if DONE_RECT.contains(x, y) {
            return RepairShopAction::Done;
        }

        if HELP_RECT.contains(x, y) {
            return RepairShopAction::Help;
        }

        if PAGE_UP_RECT.contains(x, y) {
            self.page_up();
            return RepairShopAction::None;
        }

        if PAGE_DOWN_RECT.contains(x, y) {
            self.page_down();
            return RepairShopAction::None;
        }

        if self.is_shop {
            if RELOAD_ALL_RECT.contains(x, y) {
                return if self.any_reload_viable(state) {
                    RepairShopAction::ReloadAll
                } else {
                    RepairShopAction::None
                };
            }

            if REPAIR_ALL_RECT.contains(x, y) {
                return if self.any_repair_viable(state) {
                    RepairShopAction::RepairAll
                } else {
                    RepairShopAction::None
                };
            }

            if UPGRADE_ALL_RECT.contains(x, y) {
                return if self.any_upgrade_viable(state) {
                    RepairShopAction::UpgradeAll
                } else {
                    RepairShopAction::None
                };
            }
        }

        for slot in 0..self.slots_per_screen {
            let Some(unit) = self.visible_unit(slot) else {
                continue;
            };

            if self.activate_rect(slot).contains(x, y) {
                return if state.unit(unit).is_some_and(activate_viable) {
                    RepairShopAction::Activate(unit)
                } else {
                    RepairShopAction::None
                };
            }

            if !self.is_shop {
                continue;
            }

            if self.reload_rect(slot).contains(x, y) {
                return if self.is_reload_viable(state, unit) {
                    RepairShopAction::Reload(unit)
                } else {
                    RepairShopAction::None
                };
            }

            if self.repair_rect(slot).contains(x, y) {
                return if self.is_repair_viable(state, unit) {
                    RepairShopAction::Repair(unit)
                } else {
                    RepairShopAction::None
                };
            }

            if self.upgrade_rect(slot).contains(x, y) {
                return if self.is_upgrade_viable(state, unit) {
                    RepairShopAction::Upgrade(unit)
                } else {
                    RepairShopAction::None
                };
            }
        }

        RepairShopAction::None
    }

    /// Keyboard (Rust client; see the module header).
    pub fn key(&mut self, state: StateRef<'_>, key: Key) -> RepairShopAction {
        match key {
            Key::Escape | Key::Enter => RepairShopAction::Done,
            Key::Char('h' | 'H' | '?') => RepairShopAction::Help,
            Key::Up | Key::PageUp => {
                self.page_up();
                RepairShopAction::None
            }
            Key::Down | Key::PageDown => {
                self.page_down();
                RepairShopAction::None
            }
            Key::Char(digit @ '1'..='9') => {
                let slot = (digit as usize) - ('1' as usize);

                if slot < self.slots_per_screen {
                    if let Some(unit) = self.visible_unit(slot) {
                        if state.unit(unit).is_some_and(activate_viable) {
                            return RepairShopAction::Activate(unit);
                        }
                    }
                }

                RepairShopAction::None
            }
            Key::Backspace
            | Key::Char(_)
            | Key::Alt(_)
            | Key::Other
            | Key::F1
            | Key::Left
            | Key::Right
            | Key::Tab => RepairShopAction::None,
        }
    }

    /// Input event.
    pub fn input(&mut self, state: StateRef<'_>, event: crate::ui::InputEvent) -> RepairShopAction {
        match event {
            crate::ui::InputEvent::MouseClick(x, y) => self.click(state, x, y),
            crate::ui::InputEvent::Key(key) => self.key(state, key),
            _ => RepairShopAction::None,
        }
    }
}

/// `RepairShopMenu::IsActivateViable` (`repairshopmenu.cpp:657-659`):
/// `!(target_unit->flags & MOBILE_AIR_UNIT) || target_unit->speed > 0`.
pub fn activate_viable(unit: &max_core::unit::UnitInfo) -> bool {
    !unit.is_air() || unit.speed > 0
}

mod draw;

#[cfg(test)]
#[path = "repairshopmenu_tests.rs"]
mod tests;
