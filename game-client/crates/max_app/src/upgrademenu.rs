//! Purchasable upgrades screen — C++ `AbstractUpgradeMenu` / `UpgradeMenu`
//! (`abstractupgrademenu.cpp`, `upgrademenu.cpp`, `upgradecontrol.cpp`).
//!
//! # Oracle
//!
//! `UPGRADE` background 640×480 (own palette), the buttons are the same resources as in C++:
//! `BLDONE`, `BLDHLP`, `BLDCAN` (y=452), `BLDUP__`/`BLDDWN` (471/491, 387),
//! `BLDDES` (292,264), `SELGRD`/`SELAIR`/`SELSEA`/`SELBLD`/`SELCBT`
//! (467/500/533/565/598, 411), `UPGLFT`/`UPGRGT` (283/301, row 293+19·i),
//! and the `I_GOLD` icon.
//!
//! Layout:
//! * unit portrait — area (11,13) 280×240 (C++ `WindowManager_LoadBigImage`
//!   of the `P_*` big image);
//! * statistics — (11,293) 250×174; price — (321,293) 40×174; upgrade
//!   arrows — x=283/301; gold — (361,276) 40×140;
//! * team type list — (482,80) 143×290, 9 rows of 32 px
//!   (`UnitTypeSelector`: `max_item_count = height/32`), the selected row —
//!   `page_max_index` (in C++ `GetLast()` = `unit_types[page_max_index]`);
//! * the title `_(0b85)` («Unit Upgrades») — `Text_TextBox(327,7,158,18)`,
//!   the `Cost`/`Gold` labels — (320,283)/(358,284).
//!
//! # Differences (deliberate)
//!
//! * The portrait is the `P_*` big image (`WindowManager_LoadBigImage`), clipped
//!   by the 280×240 window. The FLIC fallback for a missing portrait is not
//!   ported; the area is emptied instead.
//! * The unit description comes from `data/cargo_unit_data.json` (the en-US
//!   `language.json` texts, the same source as `CargoMenu`) and is drawn over the
//!   portrait while `BLDDES` is on.
//! * The `KCARG0`/`NDONE0`/`NCANC0` sounds are not played (the audio layer is separate).
//! * The menu is opened by the `buy upg` item of the unit command menu (C++
//!   `UnitsManager_Popup_OnClick_BuyUpgrade`, `units_manager.cpp:956`) or
//!   by the `U` key as a shortcut for a selected unit of own team.
//! * Network: `CommitUpgradeChanges` sends packet **10** for each changed type and
//!   packet **09** for the team economy (`Remote_SendNetPacket_09`,
//!   `upgrademenu.cpp:94-101`). The screen itself is read-only; both packets are
//!   built by `App::commit_upgrade_menu` as `Command::UpgradeUnitType` /
//!   `Command::TeamState` in `hud.pending` — the same broadcast channel as the
//!   simulation orders.

use max_assets::image::{BigImage, SimpleImage};
use max_core::access::unit_type_flags;
// Explicit import of the classification extension type (`UnitTypeClassify` — sealed in
// max_core); no glob re-exports (phase 5.2).
use max_core::enums::{unit_flags, ResearchTopic, UnitType, UNIT_END};
use max_core::production::BUILDABLE;
use max_core::research::{
    upgrade_packet_values, UpgradeQuote, RESEARCH_TOPIC_FACTORS, UPGRADE_COST_LIMIT,
};
use max_core::team::TeamId;
use max_core::unit_values::{
    UnitValues, ATTRIB_AMMO, ATTRIB_ARMOR, ATTRIB_ATTACK, ATTRIB_HITS, ATTRIB_RANGE, ATTRIB_ROUNDS,
    ATTRIB_SCAN, ATTRIB_SPEED, ATTRIB_STORAGE, BASE_UNIT_VALUES,
};
use max_core::universe::StateRef;
use max_core::victory::{
    cargo_fuel_consumption_rate, cargo_life_consumption_rate, cargo_power_consumption_rate,
    cargo_raw_consumption_rate,
};
use max_core::UnitTypeClassify;
use max_render::buffer::{PixelRect, RgbaBuffer};
use max_render::text::{draw_text_gnw, draw_text_gnw_centered, GnwFontId};

use crate::assets::Assets;
use crate::buildmenu::unit_name;
use crate::menu::{blit_simple, draw_image_button, MenuButtonPair};
use crate::mobilize::{Mobilization, StatRow};
use crate::panels::UiPalette;
use crate::ui::Key;

// The `upgrademenu` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::upgrademenu::*` paths are unchanged.
mod assets;
mod draw;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::assets::UpgradeMenuAssets;
pub(crate) use self::draw::in_builder_lists;

/// Original frame width.
pub const SCREEN_WIDTH: i32 = 640;
/// Original frame height.
pub const SCREEN_HEIGHT: i32 = 480;

/// Portrait (C++ `unit_portrait_window` 11,13 + 280×240).
pub const PORTRAIT: PixelRect = PixelRect::new(11, 13, 280, 240);
/// Statistics area (`stats_background` 11,293,250,174).
pub const STATS: PixelRect = PixelRect::new(11, 293, 250, 174);
/// Price column (`cost_background` 321,293,40,174).
pub const COST: PixelRect = PixelRect::new(321, 293, 40, 174);
/// Upgrade arrows column (`button_background` 283,293,38,174).
pub const CONTROL_BUTTONS: PixelRect = PixelRect::new(283, 293, 38, 174);
/// Gold bar (`gold_background` 361,276,40,140).
pub const GOLD_BAR: PixelRect = PixelRect::new(361, 276, 40, 140);
/// Type list (`wininfo` 482,80 — 625,370).
pub const LIST_AREA: PixelRect = PixelRect::new(482, 80, 143, 290);
/// List row height (`UnitTypeSelector`: 32 px).
pub const LIST_ROW: i32 = 32;
/// Number of visible list rows (`height / 32`).
pub const LIST_ROWS: i32 = 9;
/// Scroll up (`BLDUP__U`, 18×17).
pub const SCROLL_UP: PixelRect = PixelRect::new(471, 387, 18, 17);
/// Scroll down (`BLDDWN_U`, 18×17).
pub const SCROLL_DOWN: PixelRect = PixelRect::new(491, 387, 18, 17);
/// Description (`BLDDES_U`, 17×17).
pub const DESCRIPTION: PixelRect = PixelRect::new(292, 264, 17, 17);
/// `Done` (`BLDONE_U`, 54×23).
pub const DONE: PixelRect = PixelRect::new(447, 452, 54, 23);
/// `Help` (`BLDHLP_U`, 26×23).
pub const HELP: PixelRect = PixelRect::new(420, 452, 26, 23);
/// `Cancel` (`BLDCAN_U`, 62×23).
pub const CANCEL: PixelRect = PixelRect::new(357, 452, 62, 23);
/// Title (`Text_TextBox` 327,7,158,18).
pub const TITLE: PixelRect = PixelRect::new(327, 7, 158, 18);
/// `Description` caption (`Text_TextBox` 209,264,80,17).
pub const DESCRIPTION_LABEL: PixelRect = PixelRect::new(209, 264, 80, 17);
/// `Cost` caption (`Text_TextBox` 320,283,48,16).
pub const COST_LABEL: PixelRect = PixelRect::new(320, 283, 48, 16);
/// `Credit` caption (`Text_TextBox` 358,284,48,17).
pub const CREDIT_LABEL: PixelRect = PixelRect::new(358, 284, 48, 17);
/// Description text over the portrait: `Text_TextBox(..., 16, 17, 280, 230)` from
/// the portrait window origin (11,13).
pub const DESCRIPTION_AREA: PixelRect =
    PixelRect::new(PORTRAIT.ulx + 16, PORTRAIT.uly + 17, 280, 230);

/// `_(0b85)` in the shipped `en-US` catalog.
pub const TITLE_TEXT: &str = "Upgrades Menu";
/// `_(7a2c)` — the description toggle caption.
pub const DESCRIPTION_TEXT: &str = "Description";
/// `_(f199)` — the upgrade price column caption.
pub const COST_TEXT: &str = "Cost";
/// `_(fb18)` — the team treasury caption.
pub const CREDIT_TEXT: &str = "Credit";

/// List filters (C++ static rest-state: land/air/sea/buildings on,
/// combat off).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradeFilter {
    /// Ground mobile.
    Ground,
    /// Air.
    Air,
    /// Sea.
    Sea,
    /// Stationary buildings.
    Building,
    /// Only units with an attack (C++ `button_combat_rest_state`).
    Combat,
}

impl UpgradeFilter {
    /// Button rectangle (32×31).
    pub const fn rect(self) -> PixelRect {
        match self {
            Self::Ground => PixelRect::new(467, 411, 32, 31),
            Self::Air => PixelRect::new(500, 411, 32, 31),
            Self::Sea => PixelRect::new(533, 411, 32, 31),
            Self::Building => PixelRect::new(565, 411, 32, 31),
            Self::Combat => PixelRect::new(598, 411, 32, 31),
        }
    }
}

/// Menu action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpgradeAction {
    /// Nothing.
    None,
    /// `Cancel`/Esc.
    Cancel,
    /// `Done`/Enter — changes committed.
    Commit,
    /// `Help`/`?` — open `UPGRADES_SETUP` (`HelpMenu_Menu`).
    Help,
}

/// State of the open upgrade menu.
#[derive(Debug, Clone)]
pub struct UpgradeMenu {
    /// Team.
    pub team: TeamId,
    /// Available types (filtered, C++ `IsBetterUnit` order).
    pub unit_types: Vec<UnitType>,
    /// Selected index (`page_max_index`).
    pub selected: usize,
    /// First visible row (`page_min_index`).
    pub page_min: usize,
    /// Current values at the moment of opening (`unitvalues_base`).
    pub base: [UnitValues; UNIT_END as usize],
    /// Editable values (`unitvalues_actual`).
    pub actual: [UnitValues; UNIT_END as usize],
    /// Team gold in the menu.
    pub gold: u32,
    /// Gold at the moment of opening.
    pub start_gold: u32,
    /// Filters (C++ static rest-state).
    pub filters: [bool; 5],
    /// Description button.
    pub description: bool,
    /// Upgrade rows of the selected type: `(ATTRIB_*, uly)`.
    pub controls: Vec<(u8, i32)>,
    /// Status line (errors).
    pub status: String,
}

impl UpgradeMenu {
    /// Opens the menu for a team — C++ `UpgradeMenu::UpgradeMenu(team, complex)`
    /// (complex is not used in C++ either).
    pub fn new(state: StateRef<'_>, team: TeamId) -> Option<Self> {
        let team_index = team.0 as usize;
        let units = state.team_units().get(team_index)?;
        let base = units.current_values;
        let actual = base;

        let mut menu = Self {
            team,
            unit_types: Vec::new(),
            selected: 0,
            page_min: 0,
            base,
            actual,
            gold: units.gold,
            start_gold: units.gold,
            filters: [true, true, true, true, false],
            description: true,
            controls: Vec::new(),
            status: String::new(),
        };
        menu.rebuild_list(state, None);
        Some(menu)
    }

    /// Rebuilds the list of available types (`PopulateTeamUnitsList`), keeping
    /// the selected type if it remains.
    pub fn rebuild_list(&mut self, state: StateRef<'_>, keep: Option<UnitType>) {
        let previous = keep.or_else(|| self.selected_type());

        let mut types: Vec<UnitType> = (0..UNIT_END)
            .filter_map(|index| UnitType::try_from(index).ok())
            .filter(|unit_type| self.is_unit_filtered(state, *unit_type))
            .collect();

        // C++ `PopulateTeamUnitsList`: bubble sort, swap when
        // `IsBetterUnit(unit_types[i], unit_types[j])`.
        if types.len() > 1 {
            for i in 0..types.len() - 1 {
                for j in i + 1..types.len() {
                    if is_better_unit(types[i], types[j]) {
                        types.swap(i, j);
                    }
                }
            }
        }

        self.unit_types = types;
        self.selected = previous
            .and_then(|unit_type| self.unit_types.iter().position(|item| *item == unit_type))
            .unwrap_or(0);
        self.ensure_visible();
        self.rebuild_controls(state);
    }

    /// Selected type.
    pub fn selected_type(&self) -> Option<UnitType> {
        self.unit_types.get(self.selected).copied()
    }

    /// `IsUnitFiltered` (`abstractupgrademenu.cpp:699`).
    fn is_unit_filtered(&self, state: StateRef<'_>, unit_type: UnitType) -> bool {
        let flags = unit_type_flags(unit_type);
        if flags & unit_flags::UPGRADABLE == 0 || !is_buildable(unit_type) {
            return false;
        }

        // `MOBILE_*` bits include amphibians (see `Environment`).
        let land = unit_type.is_ground() || unit_type.is_amphibious();
        let sea = unit_type.is_sea() || unit_type.is_amphibious();
        let class_matches = (land && self.filters[0])
            || (unit_type.is_air() && self.filters[1])
            || (sea && self.filters[2])
            || (!unit_type.is_mobile() && self.filters[3]);
        if !class_matches {
            return false;
        }

        if self.filters[4] {
            // C++: `UnitsManager_TeamInfo[0]` base values, not the menu team.
            let base = state
                .team_units()
                .first()
                .map(|units| units.base_unit_values(unit_type as u16).attack)
                .unwrap_or(0);
            base > 0
        } else {
            true
        }
    }

    /// `IsBetterUnit` (`abstractupgrademenu.cpp:727`).
    fn ensure_visible(&mut self) {
        if self.selected < self.page_min {
            self.page_min = self.selected;
        }
        let max_page = self.unit_types.len().saturating_sub(LIST_ROWS as usize);
        self.page_min = self.page_min.min(max_page);
        if self.selected >= self.page_min + LIST_ROWS as usize {
            self.page_min = self.selected + 1 - LIST_ROWS as usize;
        }
    }

    /// Selection scrolling (`UnitTypeSelector::ProcessKeys` UP/DOWN).
    pub fn step(&mut self, delta: i32, state: StateRef<'_>) {
        if self.unit_types.is_empty() {
            return;
        }
        let last = self.unit_types.len() - 1;
        self.selected = (self.selected as i32 + delta).clamp(0, last as i32) as usize;
        self.ensure_visible();
        self.rebuild_controls(state);
    }

    /// Selects a type list row (`UnitTypeSelector::Select` + `ScrollTo`) and
    /// rebuilds the upgrade rows. `false` when the index is outside the list.
    pub fn select(&mut self, index: usize, state: StateRef<'_>) -> bool {
        if index >= self.unit_types.len() {
            return false;
        }
        self.selected = index;
        self.ensure_visible();
        self.rebuild_controls(state);
        true
    }

    /// Page scrolling (PageUp/PageDown — `max_item_count` rows).
    pub fn page(&mut self, delta: i32, state: StateRef<'_>) {
        self.step(delta * LIST_ROWS, state);
    }

    /// Toggles the filter and rebuilds the list.
    pub fn toggle_filter(&mut self, filter: UpgradeFilter, state: StateRef<'_>) {
        let index = filter as usize;
        self.filters[index] = !self.filters[index];
        self.rebuild_list(state, None);
    }

    /// Builds the upgrade controls for the selected type — C++
    /// `DrawUnitInfo` → `AddUpgradeMilitary/AdjustRow*/AddUpgradeGeneric/Mobile`.
    pub fn rebuild_controls(&mut self, state: StateRef<'_>) {
        self.controls.clear();
        let Some(unit_type) = self.selected_type() else {
            return;
        };
        let index = unit_type as usize;
        let true_base = &state.team_units()[self.team.0 as usize].base_values[index];
        let actual = self.actual[index];
        let mut uly = COST.uly;
        let mut rows: Vec<(u8, i32)> = Vec::new();
        fn push(rows: &mut Vec<(u8, i32)>, uly: &mut i32, attribute: u8) {
            rows.push((attribute, *uly));
            *uly += 19;
        }

        // `AddUpgradeMilitary`.
        if true_base.get_attribute(ATTRIB_ATTACK) > 0 {
            push(&mut rows, &mut uly, ATTRIB_ATTACK);
            if true_base.get_attribute(ATTRIB_ROUNDS) > 0 {
                push(&mut rows, &mut uly, ATTRIB_ROUNDS);
            }
            if true_base.get_attribute(ATTRIB_RANGE) > 0 {
                push(&mut rows, &mut uly, ATTRIB_RANGE);
            }
            if true_base.get_attribute(ATTRIB_AMMO) > 0 {
                push(&mut rows, &mut uly, ATTRIB_AMMO);
            }
        }

        // `AdjustRowStorage`.
        if actual.get_attribute(ATTRIB_STORAGE) != 0
            && matches!(
                unit_type,
                UnitType::MaterialStorage
                    | UnitType::FuelStorage
                    | UnitType::GoldVault
                    | UnitType::Engineer
                    | UnitType::Constructor
                    | UnitType::CargoShip
                    | UnitType::SupplyTruck
                    | UnitType::FuelTruck
                    | UnitType::GoldTruck
            )
        {
            uly += 19;
        }

        // `AdjustRowConsumptions`.
        let raw = cargo_raw_consumption_rate(unit_type, 1);
        let fuel = cargo_fuel_consumption_rate(unit_type);
        let power = cargo_power_consumption_rate(unit_type);
        let life = cargo_life_consumption_rate(unit_type);
        if power < 0 {
            uly += 19;
        }
        if life < 0 {
            uly += 19;
        }
        if raw > 0 || fuel > 0 || power > 0 || life > 0 {
            uly += 19;
        }

        // `AddUpgradeGeneric`.
        if true_base.get_attribute(ATTRIB_ARMOR) > 0 {
            push(&mut rows, &mut uly, ATTRIB_ARMOR);
        }
        if true_base.get_attribute(ATTRIB_HITS) > 0 {
            push(&mut rows, &mut uly, ATTRIB_HITS);
        }
        if true_base.get_attribute(ATTRIB_SCAN) > 0 {
            push(&mut rows, &mut uly, ATTRIB_SCAN);
        }

        // `AddUpgradeMobile`.
        if true_base.get_attribute(ATTRIB_SPEED) > 0 {
            push(&mut rows, &mut uly, ATTRIB_SPEED);
        }

        self.controls = rows;
    }

    /// `UnitStats_DrawStats` rows of the selected type (`unitstats.cpp:98-123`).
    ///
    /// Row presence and the "original" pips use the team's base values
    /// (`GetBaseUnitValues`), the numbers and the current pips — the editable
    /// `unitvalues_actual`. The `Cost` row is paid in raw materials:
    /// `interface_icon_full`/`interface_icon_empty` are `I_RAW`/`I_RAWE`
    /// (`abstractupgrademenu.cpp:78-79`).
    pub fn stats_rows(&self, state: StateRef<'_>) -> Vec<StatRow> {
        let Some(unit_type) = self.selected_type() else {
            return Vec::new();
        };
        let base = state
            .team_units()
            .get(self.team.0 as usize)
            .map_or(self.base.as_slice(), |units| units.base_values.as_slice());

        Mobilization::stats_rows_for(base, &self.actual, unit_type, "I_RAW", "I_RAWE")
    }

    /// Control quote row for the selected type.
    pub fn quote(&self, state: StateRef<'_>, row: usize) -> Option<UpgradeQuote> {
        let (attribute, _) = *self.controls.get(row)?;
        let unit_type = self.selected_type()?;
        let index = unit_type as usize;
        let true_base = state.team_units()[self.team.0 as usize].base_values[index];
        let team_base = true_base.get_attribute(attribute) as u16;

        let level = if attribute as usize >= RESEARCH_TOPIC_FACTORS.len() {
            0
        } else {
            match ResearchTopic::try_from(attribute).ok() {
                Some(topic) => {
                    state.teams()[self.team.0 as usize].research_topics[topic as usize]
                        .research_level
                }
                None => 0,
            }
        };
        let factor = max_core::research::research_factor(i32::from(team_base), level) as u16;

        let mut quote = UpgradeQuote::new(
            attribute,
            team_base,
            self.base[index].get_attribute(attribute) as u16,
            factor,
        );
        quote.actual = self.actual[index].get_attribute(attribute) as u16;
        Some(quote)
    }

    /// Line (ATTRIB) -> control index.
    pub fn control_at(&self, x: i32, y: i32) -> Option<(usize, bool)> {
        for (row, (_, uly)) in self.controls.iter().enumerate() {
            let left = PixelRect::new(CONTROL_BUTTONS.ulx, *uly, 18, 17);
            let right = PixelRect::new(CONTROL_BUTTONS.ulx + 18, *uly, 18, 17);
            if left.contains(x, y) {
                return Some((row, false));
            }
            if right.contains(x, y) {
                return Some((row, true));
            }
        }
        None
    }

    /// Click on an upgrade arrow: `false` if the change is impossible.
    pub fn adjust(&mut self, state: StateRef<'_>, row: usize, increase: bool) -> bool {
        let Some(unit_type) = self.selected_type() else {
            return false;
        };
        let index = unit_type as usize;
        let Some(mut quote) = self.quote(state, row) else {
            return false;
        };

        let changed = if increase {
            quote.increase(&mut self.gold)
        } else {
            quote.decrease(&mut self.gold)
        };

        if changed {
            self.actual[index].set_attribute(quote.attribute, i32::from(quote.actual));
        }
        changed
    }

    /// GNW control under the frame point: `Done`/`Cancel`/`Help`, the scroll pair,
    /// the description toggle, the filters, the list rows and the per-row arrows.
    /// Used by the input layer to act on the **release** over the pressed control
    /// (`button.c:670-760`).
    pub fn button_at(&self, x: i32, y: i32) -> Option<usize> {
        if DONE.contains(x, y) {
            return Some(1);
        }
        if CANCEL.contains(x, y) {
            return Some(2);
        }
        if HELP.contains(x, y) {
            return Some(3);
        }
        if SCROLL_UP.contains(x, y) {
            return Some(4);
        }
        if SCROLL_DOWN.contains(x, y) {
            return Some(5);
        }
        if DESCRIPTION.contains(x, y) {
            return Some(6);
        }

        for (index, filter) in [
            UpgradeFilter::Ground,
            UpgradeFilter::Air,
            UpgradeFilter::Sea,
            UpgradeFilter::Building,
            UpgradeFilter::Combat,
        ]
        .into_iter()
        .enumerate()
        {
            if filter.rect().contains(x, y) {
                return Some(10 + index);
            }
        }

        for row in 0..LIST_ROWS {
            let row_rect = PixelRect::new(
                LIST_AREA.ulx,
                LIST_AREA.uly + row * LIST_ROW,
                LIST_AREA.width,
                LIST_ROW,
            );
            if row_rect.contains(x, y) {
                return Some(20 + row as usize);
            }
        }

        self.control_at(x, y)
            .map(|(row, increase)| 40 + row * 2 + usize::from(increase))
    }

    /// Handles a click; returns the action.
    pub fn click(&mut self, state: StateRef<'_>, x: i32, y: i32) -> UpgradeAction {
        if DONE.contains(x, y) {
            return UpgradeAction::Commit;
        }
        if CANCEL.contains(x, y) {
            return UpgradeAction::Cancel;
        }
        if HELP.contains(x, y) {
            return UpgradeAction::Help;
        }
        if SCROLL_UP.contains(x, y) {
            self.step(-1, state);
            return UpgradeAction::None;
        }
        if SCROLL_DOWN.contains(x, y) {
            self.step(1, state);
            return UpgradeAction::None;
        }
        if DESCRIPTION.contains(x, y) {
            self.description = !self.description;
            return UpgradeAction::None;
        }
        for filter in [
            UpgradeFilter::Ground,
            UpgradeFilter::Air,
            UpgradeFilter::Sea,
            UpgradeFilter::Building,
            UpgradeFilter::Combat,
        ] {
            if filter.rect().contains(x, y) {
                self.toggle_filter(filter, state);
                return UpgradeAction::None;
            }
        }

        for row in 0..LIST_ROWS {
            let row_rect = PixelRect::new(
                LIST_AREA.ulx,
                LIST_AREA.uly + row * LIST_ROW,
                LIST_AREA.width,
                LIST_ROW,
            );
            if row_rect.contains(x, y) {
                let index = self.page_min + row as usize;
                if index < self.unit_types.len() {
                    self.selected = index;
                    self.ensure_visible();
                    self.rebuild_controls(state);
                }
                return UpgradeAction::None;
            }
        }

        if let Some((row, increase)) = self.control_at(x, y) {
            if !self.adjust(state, row, increase) {
                self.status = if increase {
                    "Cannot upgrade: gold or cost limit".to_string()
                } else {
                    "Already at base value".to_string()
                };
            }
        }

        UpgradeAction::None
    }

    /// Keyboard.
    pub fn key(&mut self, state: StateRef<'_>, key: Key) -> UpgradeAction {
        match key {
            Key::Escape => UpgradeAction::Cancel,
            Key::Enter => UpgradeAction::Commit,
            Key::Up => {
                self.step(-1, state);
                UpgradeAction::None
            }
            Key::Down => {
                self.step(1, state);
                UpgradeAction::None
            }
            Key::PageUp => {
                self.page(-1, state);
                UpgradeAction::None
            }
            Key::PageDown => {
                self.page(1, state);
                UpgradeAction::None
            }
            // `UpgradeMenu::ProcessKey`: `GNW_KB_KEY_SHIFT_DIVIDE` (`?`) and the Help
            // button code (1001) open `UPGRADES_SETUP`.
            Key::Char('?') => UpgradeAction::Help,
            _ => UpgradeAction::None,
        }
    }

    /// `CommitUpgradeChanges`: the changed types as packet-**10** records.
    ///
    /// SDL/UI Stage B (B2): the menu is read-only with respect to the simulation.
    /// It used to write `TeamUnits::current_values` itself through `&mut
    /// GameUniverse`; now it only produces the records, and the application turns
    /// each of them into `Command::UpgradeUnitType` in `hud.pending` — the command
    /// channel. `apply_packet_10` applies exactly the same `UpdateVersion` +
    /// `MarkAsNotInUse` + 13-attribute write (the field order is
    /// `UPGRADE_PACKET_ATTRIBUTES` on both sides), so the resulting `TeamUnits`
    /// bytes are unchanged.
    ///
    /// The team economy side of `CommitUpgradeChanges` (`SetGold` and
    /// `stats_gold_spent_on_upgrades += start_gold - gold`) is packet **09**
    /// (`Remote_SendNetPacket_09`, `upgrademenu.cpp:97-101`): the application adds
    /// it to the same queue as `Command::TeamState` — see `App::commit_upgrade_menu`.
    pub fn commit(&mut self) -> Vec<(UnitType, [u16; 13])> {
        let mut changed = Vec::new();

        for index in 0..UNIT_END as usize {
            if self.actual[index] == self.base[index] {
                continue;
            }
            let mut values = self.actual[index];
            values.update_version();
            values.mark_as_not_in_use();
            if let Ok(unit_type) = UnitType::try_from(index as u16) {
                changed.push((unit_type, upgrade_packet_values(&values)));
            }
        }

        changed
    }
}

/// `AbstractUpgradeMenu::IsBuildable` (`abstractupgrademenu.cpp:681`).
///
/// Game rules `max_is_buildable` do not depend on the team; mines are a special
/// case: they are not built but are upgraded if their deployer is buildable.
pub fn is_buildable(unit_type: UnitType) -> bool {
    match unit_type {
        UnitType::LandMine => is_buildable(UnitType::MineLayer),
        UnitType::SeaMine => is_buildable(UnitType::SeaMineLayer),
        _ => in_builder_lists(unit_type),
    }
}

/// `AbstractUpgradeMenu::IsBetterUnit` (`abstractupgrademenu.cpp:727`).
pub fn is_better_unit(unit_type1: UnitType, unit_type2: UnitType) -> bool {
    // `MOBILE_*` bits include amphibians (see `Environment`).
    let land1 = unit_type1.is_ground() || unit_type1.is_amphibious();
    let land2 = unit_type2.is_ground() || unit_type2.is_amphibious();

    if land1 != land2 {
        return !land1;
    }

    let sea1 = unit_type1.is_sea() || unit_type1.is_amphibious();
    let sea2 = unit_type2.is_sea() || unit_type2.is_amphibious();

    if sea1 != sea2 {
        return !sea1;
    }

    let air1 = unit_type1.is_air();
    let air2 = unit_type2.is_air();

    if air1 != air2 {
        return !air1;
    }

    let values1 = BASE_UNIT_VALUES[unit_type1 as usize];
    let values2 = BASE_UNIT_VALUES[unit_type2 as usize];
    let (combat1, combat2) = (unit_type1.is_combat(), unit_type2.is_combat());

    if !combat1 || combat2 {
        if combat1 || !combat2 {
            if values1.turns == values2.turns {
                (unit_type1 as u16) > (unit_type2 as u16)
            } else {
                values1.turns > values2.turns
            }
        } else {
            true
        }
    } else {
        false
    }
}
