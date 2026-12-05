//! Reports screen — C++ `ReportMenu` (`max-cpp-port/src/reportmenu.cpp`).
//!
//! # Why it exists
//!
//! The `Reports` panel button (`REPT_OFF` 51,252 / 48×19) was not ported: a click
//! only wrote "screen is not ported yet" to the log. In the original
//! `GameManager_MenuClickReportButton` (`game_manager.cpp:3792-3798`) disables the
//! main menu and opens `ReportMenu_Menu()` (`reportmenu.cpp:191`) — a modal
//! `REP_FRME` window with the **score** and the **statistics** of the match:
//!
//! * `Units` — every own unit with its picture, name, map cell and status;
//! * `Casualties` — the losses of every team by unit type;
//! * `Score` — the team points, the 10-point ecosphere bonus and the 50-turn score
//!   graph of `ReportMenu::DrawScores` (`reportmenu.cpp:787-980`).
//!
//! # Oracle layout (`reportmenu.cpp:193-385`)
//!
//! The window is `REP_FRME` 640×480 at (0,0); the report area is the
//! `report_screen_image` at (20,17) 459×448. The radio buttons are
//! `DPTMNUUP/DPTMNUDN` at (509,71)/(509,100)/(509,129)/(509,158) — 97×24; the
//! `Included:/Limit To:` checkboxes are `UNCHKED/CHECKED` 18×17 at (496,218) …
//! (496,366); the page arrows are `DPTUP_*` (487,426) and `DPTDN_*` (516,426);
//! `Done` is (509,398) and `Help` is `DPTHP_*` (543,427).
//!
//! # `Units` row statistics (`ReportStats_Draw`)
//!
//! A row of the `Units` tab carries the four statistics rows of the unit
//! (`reportstats.cpp:508-612`, bounds `ulx + 117 … ulx + 260`, 50 px, split by
//! `ReportStats_DrawRowEx`, `:196-211`):
//!
//! * the base rows — `Hits`, `Ammo` (armed units) or `Cargo` (storages),
//!   `Speed`, `Shots` (`:512-552`);
//! * overlaid by the rows of the unit's **category**: the power
//!   demand/production and the complex power totals of a factory, mine or generator
//!   (`ReportStats_DrawCommonUnit`, `:360-418`), the workers/life support
//!   (`ReportStats_DrawStorageUnit`, `:420-477`), the greenhouse match points
//!   (`ReportStats_DrawPointsUnit`, `:479-506`) and the complex stock of a
//!   mine/storage (`:564-610`).
//!
//! The rows are built by [`crate::panels::report_rows_for`] and drawn by
//! [`crate::panels::draw_stat_rows`] — the same `StatRow` model and `SI_*`/`EI_*`
//! pips the corner statistics window uses ([`crate::panels::rows_for`]), so the
//! report and the panel never show different numbers. The report keeps the
//! oracle's factory `USAGE` row (the port's actual-raw-spend enhancement exists for
//! the panel only).
//!
//! # Differences from the oracle
//!
//! * the **Messages** tab is not ported: the C++ `MessageManager_TeamMessageLog`
//!   (the last 50 computer/chat messages with unit/icon links, `InitMessages`) has
//!   no port-side equivalent; the port keeps its own HUD log, which is not the same
//!   structure. The three report tabs cover the statistics and the score;
//! * rows are selected on the press (`reportmenu.cpp:425-443` — the oracle handles
//!   the list `MouseEvent` on `MOUSE_PRESS_LEFT` directly), while the tabs, filters
//!   and arrows are GNW buttons and act on the **release** over the pressed button.
//!
//! # State
//!
//! Everything here is UI: [`ReportsMenu`] is not part of the snapshot/CRC. The
//! score and the statistics are read from [`max_core::universe::StateRef`] on
//! opening and after a filter change (`ReportMenu::UpdateStatistics`,
//! `reportmenu.cpp:516-622`).

use max_assets::image::{BigImage, SimpleImage};
use max_core::enums::{unit_flags, UnitOrder, UnitOrderState, UnitType, VictoryType};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::{UnitId, UnitInfo};
use max_core::universe::StateRef;
use max_core::unit_values::{ATTRIB_ATTACK, ATTRIB_HITS};
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::text::{draw_text_gnw, draw_text_gnw_centered, GnwFontId};

use crate::menu::{blit_simple, draw_big_image_at, MenuButtonPair};
use crate::panels::UiPalette;
use crate::ui::Key;

/// `report_screen_image` — the report area of `REP_FRME` (`reportmenu.cpp:205`).
pub const CONTENT: PixelRect = PixelRect::new(20, 17, 459, 448);
/// `Units` tab — (509, 71), `DPTMNUUP/DN` 97×24.
pub const TAB_UNITS: PixelRect = PixelRect::new(509, 71, 97, 24);
/// `Casualties` tab — (509, 100).
pub const TAB_CASUALTIES: PixelRect = PixelRect::new(509, 100, 97, 24);
/// `Score` tab — (509, 129).
pub const TAB_SCORE: PixelRect = PixelRect::new(509, 129, 97, 24);
/// Header `Include:` (`_(bbb4)`).
pub const INCLUDE_LABEL: (i32, i32) = (497, 206);
/// Header `Limit To:` (`_(28d5)`).
pub const LIMIT_LABEL: (i32, i32) = (497, 298);
/// Checkbox size (`UNCHKED`/`CHECKED`, 18×17).
pub const CHECKBOX: (i32, i32) = (18, 17);
/// Checkbox rectangles in the oracle order (`air`, `land`, `sea`, `stationary`,
/// `production`, `combat`, `damaged`, `stealthy`).
pub const CHECKBOXES: [PixelRect; 8] = [
    PixelRect::new(496, 218, CHECKBOX.0, CHECKBOX.1),
    PixelRect::new(496, 236, CHECKBOX.0, CHECKBOX.1),
    PixelRect::new(496, 254, CHECKBOX.0, CHECKBOX.1),
    PixelRect::new(496, 272, CHECKBOX.0, CHECKBOX.1),
    PixelRect::new(496, 312, CHECKBOX.0, CHECKBOX.1),
    PixelRect::new(496, 330, CHECKBOX.0, CHECKBOX.1),
    PixelRect::new(496, 348, CHECKBOX.0, CHECKBOX.1),
    PixelRect::new(496, 366, CHECKBOX.0, CHECKBOX.1),
];
/// Checkbox labels (`_(2ecc)` … `_(e5ae)`).
pub const CHECKBOX_LABELS: [&str; 8] = [
    "Air Units",
    "Land Units",
    "Sea Units",
    "Stationary Units",
    "Production Units",
    "Combat Units",
    "Damaged Units",
    "Stealthy Units",
];
/// Page up — (487, 426), `DPTUP_*` 26×23.
pub const PAGE_UP: PixelRect = PixelRect::new(487, 426, 26, 23);
/// Page down — (516, 426), `DPTDN_*` 26×23.
pub const PAGE_DOWN: PixelRect = PixelRect::new(516, 426, 26, 23);
/// `Done` — (509, 398), `DPTMNUUP/DN` 97×24.
pub const DONE: PixelRect = PixelRect::new(509, 398, 97, 24);
/// `Help` — (543, 427), `DPTHP_*` 31×26.
pub const HELP: PixelRect = PixelRect::new(543, 427, 31, 26);
/// `Units` row height (`report_screen_image->GetHeight() / row_counts[0]` → 448/8).
pub const UNIT_ROWS: usize = 8;
/// `Casualties` row height (`(448 − 20) / row_counts[1]` → 42).
pub const CASUALTY_ROWS: usize = 10;
/// Vertical step of a `Units` row (= 448/8).
pub const UNIT_ROW_HEIGHT: i32 = (CONTENT.height) / UNIT_ROWS as i32;
/// Vertical step of a `Casualties` row (= (448−20)/10).
pub const CASUALTY_ROW_HEIGHT: i32 = (CONTENT.height - 20) / CASUALTY_ROWS as i32;
/// Statistics block of a `Units` row — the `ReportStats_Draw` bounds of
/// `ReportMenu::DrawUnits` (`reportmenu.cpp:703-708`): `ulx + 117` … `ulx + 260`
/// (143 px wide), 50 px high. The block is split into four rows by
/// [`crate::panels::stat_row_rect`] (`ReportStats_DrawRowEx`, `reportstats.cpp:196-211`).
pub const UNIT_STATS: PixelRect = PixelRect::new(CONTENT.ulx + 117, 0, 143, 50);
/// `ReportMenu_TeamColors` (`reportmenu.cpp:79`).
pub const TEAM_COLORS: [u8; 5] = [0x01, 0x02, 0x03, 0xA9, 0xFF];
/// Report text colour (`0xA2`).
pub const TEXT: u8 = 0xA2;
/// Separator rule of a statistics row (`ReportStats_DrawRow`, `0x3C`).
pub const STAT_RULE: u8 = 0x3C;
/// Score graph axes (`COLOR_YELLOW`).
pub const GRAPH_AXIS: u8 = 0x04;
/// Current-turn marker on the score graph (`0xD7`).
pub const GRAPH_MARKER: u8 = 0xD7;

/// Resources of the reports screen (`REP_FRME` + `DPT*`/checks).
#[derive(Debug, Clone)]
pub struct ReportsAssets {
    /// `REP_FRME` 640×480 — the window background.
    pub background: Option<BigImage>,
    /// `DPTMNUUP/DN` — tabs and `Done`.
    pub radio: Option<MenuButtonPair>,
    /// `DPTHP_UP/DN` — `Help`.
    pub help: Option<MenuButtonPair>,
    /// `DPTUP_UP/DN` — page up.
    pub page_up: Option<MenuButtonPair>,
    /// `DPTUP_X` — disabled page up.
    pub page_up_disabled: Option<SimpleImage>,
    /// `DPTDN_UP/DN` — page down.
    pub page_down: Option<MenuButtonPair>,
    /// `DPTDN_X` — disabled page down.
    pub page_down_disabled: Option<SimpleImage>,
    /// `UNCHKED` — the unchecked box.
    pub unchecked: Option<SimpleImage>,
    /// `CHECKED` — the checked box.
    pub checked: Option<SimpleImage>,
}

impl ReportsAssets {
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

        Self {
            background: big("REP_FRME"),
            radio: pair("DPTMNUUP", "DPTMNUDN"),
            help: pair("DPTHP_UP", "DPTHP_DN"),
            page_up: pair("DPTUP_UP", "DPTUP_DN"),
            page_up_disabled: simple("DPTUP_X"),
            page_down: pair("DPTDN_UP", "DPTDN_DN"),
            page_down_disabled: simple("DPTDN_X"),
            unchecked: simple("UNCHKED"),
            checked: simple("CHECKED"),
        }
    }

    /// The screen can be drawn: the background and the tab button are present.
    pub fn is_ready(&self) -> bool {
        self.background.is_some() && self.radio.is_some()
    }
}

/// Selected tab (`radio_button_index`, `reportmenu.cpp:39-44`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReportTab {
    /// `REPORT_TYPE_UNITS`.
    Units,
    /// `REPORT_TYPE_CASUALTIES`.
    Casualties,
    /// `REPORT_TYPE_SCORE`.
    Score,
}

impl ReportTab {
    /// Button rectangle of the tab.
    pub const fn rect(self) -> PixelRect {
        match self {
            Self::Units => TAB_UNITS,
            Self::Casualties => TAB_CASUALTIES,
            Self::Score => TAB_SCORE,
        }
    }

    /// Caption (`_(9fb6)`/`_(8787)`/`_(38e5)`).
    pub const fn caption(self) -> &'static str {
        match self {
            Self::Units => "Units",
            Self::Casualties => "Casualties",
            Self::Score => "Score",
        }
    }

    /// Row index in [`ReportsMenu::row_indices`].
    const fn index(self) -> usize {
        match self {
            Self::Units => 0,
            Self::Casualties => 1,
            Self::Score => 2,
        }
    }
}

/// The eight `ReportMenu_ButtonState_*` filters (`reportmenu.cpp:70-77`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportFilters {
    /// Air units included.
    pub air: bool,
    /// Land units included.
    pub land: bool,
    /// Sea units included.
    pub sea: bool,
    /// Stationary units included.
    pub stationary: bool,
    /// Production unit types only.
    pub production: bool,
    /// Combat unit types only.
    pub combat: bool,
    /// Damaged units only (the `Units` report).
    pub damaged: bool,
    /// Stealthy unit types only.
    pub stealthy: bool,
}

impl Default for ReportFilters {
    fn default() -> Self {
        // `reportmenu.cpp:70-77`: Air/Land/Sea/Stationary on, the four limit
        // filters off.
        Self {
            air: true,
            land: true,
            sea: true,
            stationary: true,
            production: false,
            combat: false,
            damaged: false,
            stealthy: false,
        }
    }
}

impl ReportFilters {
    /// The state of the checkbox at `index` (`0..8` in [`CHECKBOXES`] order).
    pub fn get(&self, index: usize) -> bool {
        match index {
            0 => self.air,
            1 => self.land,
            2 => self.sea,
            3 => self.stationary,
            4 => self.production,
            5 => self.combat,
            6 => self.damaged,
            _ => self.stealthy,
        }
    }

    fn set(&mut self, index: usize, value: bool) {
        match index {
            0 => self.air = value,
            1 => self.land = value,
            2 => self.sea = value,
            3 => self.stationary = value,
            4 => self.production = value,
            5 => self.combat = value,
            6 => self.damaged = value,
            _ => self.stealthy = value,
        }
    }
}

/// A GNW button of the screen (tabs, filters, arrows, `Done`, `Help`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportControl {
    /// A radio tab.
    Tab(ReportTab),
    /// A checkbox, index into [`CHECKBOXES`].
    Filter(usize),
    /// Page up.
    PageUp,
    /// Page down.
    PageDown,
    /// `Done`.
    Done,
    /// `Help`.
    Help,
}

impl ReportControl {
    /// The button rectangle.
    pub const fn rect(self) -> PixelRect {
        match self {
            Self::Tab(tab) => tab.rect(),
            Self::Filter(index) => CHECKBOXES[index],
            Self::PageUp => PAGE_UP,
            Self::PageDown => PAGE_DOWN,
            Self::Done => DONE,
            Self::Help => HELP,
        }
    }
}

/// What to do after input in the reports screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportAction {
    /// Change nothing (a tab/filter/page change happened inside the menu).
    None,
    /// `Done`/`Esc`/`Enter` — close the window.
    Close,
    /// `?`/`Help` — `HelpMenu_Menu("REPORTS_SETUP")`.
    Help,
    /// A `Units` row — select that unit (`ReportMenu::SelectUnit`); when it is
    /// already selected the oracle closes the window (`exit_loop = true`,
    /// `reportmenu.cpp:1150-1152`).
    SelectUnit(UnitId),
}

/// The reports window state (`ReportMenu`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportsMenu {
    /// Owning team (`GameManager_PlayerTeam` at opening).
    pub team: TeamId,
    /// Selected tab (`radio_button_index`).
    pub tab: ReportTab,
    /// Checkbox states (`ReportMenu_ButtonState_*`).
    pub filters: ReportFilters,
    /// Own units of the `Units` report, sorted by type then `unit_id`
    /// (`ReportMenu::AddUnits`, `reportmenu.cpp:1199-1219`).
    pub unit_rows: Vec<UnitId>,
    /// Unit types of the `Casualties` report (`unit_types`, `:600-619`).
    pub casualty_types: Vec<UnitType>,
    /// First visible row per tab (`row_indices[3]`).
    pub row_indices: [usize; 3],
}

impl ReportsMenu {
    /// Builds the report lists — `ReportMenu` ctor + `UpdateStatistics`.
    pub fn new(state: StateRef<'_>, team: TeamId) -> Self {
        let mut menu = Self {
            team,
            tab: ReportTab::Units,
            filters: ReportFilters::default(),
            unit_rows: Vec::new(),
            casualty_types: Vec::new(),
            row_indices: [0; 3],
        };

        menu.rebuild(state);
        menu
    }

    /// `ReportMenu::UpdateStatistics` (`reportmenu.cpp:516-622`): recomputes the
    /// `Units` rows and the `Casualties` types from the filters and the state.
    pub fn rebuild(&mut self, state: StateRef<'_>) {
        let active = self.active_types(state);

        self.unit_rows = state
            .unit_ids_in_order()
            .into_iter()
            .filter(|id| {
                state.unit(*id).is_some_and(|unit| {
                    unit.team == self.team
                        && active[unit.unit_type as usize]
                        && !(unit.orders == UnitOrder::Idle
                            && unit.state == UnitOrderState::BuildingReady)
                        && (!self.filters.damaged
                            || i32::from(unit.hits) < base_attribute(unit, ATTRIB_HITS))
                })
            })
            .collect();

        // `AddUnits` inserts by `(GetUnitType(), unit_id)` ascending.
        self.unit_rows.sort_by_key(|id| {
            state
                .unit(*id)
                .map(|unit| (unit.unit_type as u16, unit.unit_id))
        });

        self.casualty_types = UnitType::ALL
            .iter()
            .copied()
            .filter(|unit_type| {
                active[*unit_type as usize]
                    && state
                        .teams()
                        .iter()
                        .any(|info| info.casualties_for(*unit_type as u16) > 0)
            })
            .collect();

        self.clamp_rows();
    }

    /// `active_units[]` from `ReportMenu::UpdateStatistics` (`:522-582`).
    fn active_types(&self, state: StateRef<'_>) -> [bool; 256] {
        let mut active = [true; 256];

        for unit_type in [
            UnitType::Road,
            UnitType::Connector,
            UnitType::ConcreteBlock,
            UnitType::WaterPlatform,
            UnitType::Bridge,
        ] {
            active[unit_type as usize] = false;
        }

        if self.filters.production {
            active = [false; 256];

            for unit_type in [
                UnitType::Constructor,
                UnitType::Engineer,
                UnitType::LightVehiclePlant,
                UnitType::HeavyVehiclePlant,
                UnitType::AirUnitsPlant,
                UnitType::Shipyard,
                UnitType::TrainingHall,
            ] {
                active[unit_type as usize] = true;
            }
        }

        if self.filters.combat {
            let values = state
                .team_units()
                .get(self.team.0 as usize)
                .map(|team| &team.current_values)
                .or_else(|| state.team_units().first().map(|team| &team.current_values));

            if let Some(values) = values {
                for unit_type in UnitType::ALL.iter().copied() {
                    if values[unit_type as usize].get_attribute(ATTRIB_ATTACK) == 0 {
                        active[unit_type as usize] = false;
                    }
                }
            }
        }

        if self.filters.stealthy {
            active = [false; 256];
            active[UnitType::Submarine as usize] = true;
            active[UnitType::Infiltrator as usize] = true;
        }

        let mut mask = 0u32;

        if self.filters.air {
            mask |= unit_flags::MOBILE_AIR_UNIT;
        }
        if self.filters.land {
            mask |= unit_flags::MOBILE_LAND_UNIT;
        }
        if self.filters.sea {
            mask |= unit_flags::MOBILE_SEA_UNIT;
        }
        if self.filters.stationary {
            mask |= unit_flags::STATIONARY;
        }

        for unit_type in UnitType::ALL.iter().copied() {
            let flags = max_core::access::unit_type_flags(unit_type);

            if flags & unit_flags::SELECTABLE == 0
                || flags & unit_flags::GROUND_COVER != 0
                || flags & mask == 0
            {
                active[unit_type as usize] = false;
            }
        }

        active
    }

    /// `row_counts[]` of the current tab (`reportmenu.cpp:210-212`).
    pub const fn row_count(&self) -> usize {
        match self.tab {
            ReportTab::Units => UNIT_ROWS,
            ReportTab::Casualties => CASUALTY_ROWS,
            ReportTab::Score => 0,
        }
    }

    /// Length of the current tab's list.
    pub fn len(&self) -> usize {
        match self.tab {
            ReportTab::Units => self.unit_rows.len(),
            ReportTab::Casualties => self.casualty_types.len(),
            ReportTab::Score => 0,
        }
    }

    /// Whether the current tab has no rows.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// First visible row.
    pub fn row_index(&self) -> usize {
        self.row_indices[self.tab.index()]
    }

    fn set_row_index(&mut self, value: usize) {
        let index = self.tab.index();
        self.row_indices[index] = value;
    }

    /// Clips the row indices into the lists (`:590-598`, `:621`).
    pub fn clamp_rows(&mut self) {
        for index in 0..3 {
            let len = match index {
                0 => self.unit_rows.len(),
                1 => self.casualty_types.len(),
                _ => 0,
            };
            let limit = len.saturating_sub(self.row_count_for(index));

            self.row_indices[index] = self.row_indices[index].min(limit);
        }
    }

    const fn row_count_for(&self, index: usize) -> usize {
        match index {
            0 => UNIT_ROWS,
            1 => CASUALTY_ROWS,
            _ => 0,
        }
    }

    /// `ReportMenu_OnClick_Up` (`:1652-1691`): one page up.
    pub fn page_up(&mut self) {
        if self.tab == ReportTab::Score {
            return;
        }

        let count = self.row_count();
        self.set_row_index(self.row_index().saturating_sub(count));
    }

    /// `ReportMenu_OnClick_Down` (`:1693-1744`): one page down.
    pub fn page_down(&mut self) {
        if self.tab == ReportTab::Score {
            return;
        }

        let limit = self.len().saturating_sub(self.row_count());
        let row = (self.row_index() + self.row_count()).min(limit);
        self.set_row_index(row);
    }

    /// Whether page up is available (`button_up->Enable(row_indices > 0)`).
    pub fn can_page_up(&self) -> bool {
        self.tab != ReportTab::Score && self.row_index() > 0
    }

    /// Whether page down is available (`row_indices + row_counts < count`).
    pub fn can_page_down(&self) -> bool {
        self.tab != ReportTab::Score && self.row_index() + self.row_count() < self.len()
    }

    /// The button under the point, if any.
    pub fn control_at(x: i32, y: i32) -> Option<ReportControl> {
        for tab in [ReportTab::Units, ReportTab::Casualties, ReportTab::Score] {
            if tab.rect().contains(x, y) {
                return Some(ReportControl::Tab(tab));
            }
        }

        for (index, rect) in CHECKBOXES.iter().enumerate() {
            if rect.contains(x, y) {
                return Some(ReportControl::Filter(index));
            }
        }

        if PAGE_UP.contains(x, y) {
            return Some(ReportControl::PageUp);
        }
        if PAGE_DOWN.contains(x, y) {
            return Some(ReportControl::PageDown);
        }
        if DONE.contains(x, y) {
            return Some(ReportControl::Done);
        }
        if HELP.contains(x, y) {
            return Some(ReportControl::Help);
        }

        None
    }

    /// The `Units` row under the point (screen slot 0..8).
    pub fn row_at(&self, _state: StateRef<'_>, x: i32, y: i32) -> Option<usize> {
        if self.tab != ReportTab::Units || !CONTENT.contains(x, y) {
            return None;
        }

        let top = CONTENT.uly + (UNIT_ROW_HEIGHT - 50) / 2;
        if y < top {
            return None;
        }

        let index = ((y - top) / UNIT_ROW_HEIGHT) as usize;
        if index >= UNIT_ROWS {
            return None;
        }

        let index = self.row_index() + index;
        (index < self.unit_rows.len()).then_some(index)
    }

    /// A click on the tab/filter/page/`Done`/`Help` buttons or on a `Units` row.
    ///
    /// `selected` — the currently selected unit (`GameManager_SelectedUnit`): a
    /// repeated click on its row closes the window (`reportmenu.cpp:1150-1152`).
    pub fn click(
        &mut self,
        state: StateRef<'_>,
        selected: Option<UnitId>,
        x: i32,
        y: i32,
    ) -> ReportAction {
        if let Some(control) = Self::control_at(x, y) {
            return self.control(state, selected, control);
        }

        if let Some(row) = self.row_at(state, x, y) {
            let id = self.unit_rows[row];
            self.set_row_index(self.row_index().min(row));

            if selected == Some(id) {
                return ReportAction::Close;
            }

            return ReportAction::SelectUnit(id);
        }

        ReportAction::None
    }

    /// Applies a GNW button.
    pub fn control(
        &mut self,
        state: StateRef<'_>,
        selected: Option<UnitId>,
        control: ReportControl,
    ) -> ReportAction {
        match control {
            ReportControl::Done => ReportAction::Close,
            ReportControl::Help => ReportAction::Help,
            ReportControl::Tab(tab) => {
                if self.tab == tab {
                    return ReportAction::None;
                }

                self.tab = tab;
                self.clamp_rows();

                // C++ selects the current unit's row when the Units tab opens
                // (`ReportMenu::UpdateStatistics` sets `row_indices[0]`).
                if tab == ReportTab::Units {
                    if let Some(selected) = selected {
                        if let Some(row) = self.unit_rows.iter().position(|id| *id == selected) {
                            if row >= self.row_count() {
                                self.set_row_index(row - self.row_count() + 1);
                            } else {
                                self.set_row_index(0);
                            }
                        }
                    }
                }

                ReportAction::None
            }
            ReportControl::Filter(index) => {
                let value = !self.filters.get(index);
                self.set_filter(index, value);
                self.rebuild(state);
                ReportAction::None
            }
            ReportControl::PageUp => {
                self.page_up();
                ReportAction::None
            }
            ReportControl::PageDown => {
                self.page_down();
                ReportAction::None
            }
        }
    }

    /// `ReportMenu_OnClick_P*`/`R*` (`reportmenu.cpp:1416-1650`): the limit
    /// filters clear each other as in the oracle handlers.
    fn set_filter(&mut self, index: usize, value: bool) {
        self.filters.set(index, value);

        if value {
            match index {
                4 => {
                    self.filters.combat = false;
                    self.filters.stealthy = false;
                }
                5 => {
                    self.filters.production = false;
                }
                7 => {
                    self.filters.production = false;
                }
                _ => {}
            }
        }
    }

    /// Keyboard: `Esc`/`Enter` close, `?` opens help, arrows page.
    pub fn key(&mut self, key: Key) -> ReportAction {
        match key {
            Key::Escape | Key::Enter => ReportAction::Close,
            Key::Char('?' | 'h' | 'H') => ReportAction::Help,
            Key::Up | Key::PageUp => {
                self.page_up();
                ReportAction::None
            }
            Key::Down | Key::PageDown => {
                self.page_down();
                ReportAction::None
            }
            Key::Tab | Key::Left | Key::Right | Key::Backspace | Key::Char(_) | Key::Alt(_)
            | Key::Other | Key::F1 => ReportAction::None,
        }
    }

    /// Input in the modal reports window.
    ///
    /// GNW buttons (tabs, filters, arrows, `Done`, `Help`) act on the **release**
    /// over the pressed button (`button.c:670-760`); the `Units` rows act on the
    /// press (`reportmenu.cpp:425-443`).
    pub fn input(
        &mut self,
        event: crate::ui::InputEvent,
        state: StateRef<'_>,
        selected: Option<UnitId>,
    ) -> ReportAction {
        use crate::ui::InputEvent;

        match event {
            InputEvent::Key(key) => self.key(key),
            InputEvent::MouseClick(x, y) => {
                // A GNW button press only arms the `*D` picture.
                if Self::control_at(x, y).is_some() {
                    return ReportAction::None;
                }

                self.click(state, selected, x, y)
            }
            InputEvent::MouseRelease(x, y) => match Self::control_at(x, y) {
                Some(control) if crate::press::released_in(control.rect()) => {
                    self.control(state, selected, control)
                }
                _ => ReportAction::None,
            },
            InputEvent::MouseMove(..)
            | InputEvent::RightClick(..)
            | InputEvent::MouseWheel(..) => ReportAction::None,
        }
    }

    /// Draws the screen into a 640×480 frame.
    pub fn draw(
        &self,
        frame: &mut RgbaBuffer,
        assets: &crate::assets::Assets,
        state: StateRef<'_>,
        selected: Option<UnitId>,
    ) -> u32 {
        let Some(reports) = assets.reports.as_ref() else {
            return 0;
        };
        let Some(background) = reports.background.as_ref() else {
            return 0;
        };
        let palette = UiPalette::from_assets(assets)
            .or_else(|| assets.menu.as_ref().map(|menu| menu.palette));
        let Some(palette) = palette else {
            return 0;
        };

        let whole = PixelRect::new(0, 0, frame.width() as i32, frame.height() as i32);
        let mut painted = draw_big_image_at(frame, background, &palette, (0, 0), whole);

        painted += self.draw_tabs(frame, reports, &palette);
        painted += draw_filters(frame, reports, &palette, &self.filters);
        painted += self.draw_arrows(frame, reports, &palette);
        painted += draw_report_button(frame, &palette, reports.radio.as_ref(), DONE, "Done", false);
        painted += draw_help(frame, &palette, reports);

        match self.tab {
            ReportTab::Units => {
                painted += self.draw_units(frame, assets, state, &palette, selected);
            }
            ReportTab::Casualties => {
                painted += self.draw_casualties(frame, assets, state, &palette);
            }
            ReportTab::Score => {
                painted += self.draw_scores(frame, state, &palette);
            }
        }

        painted
    }

    fn draw_tabs(
        &self,
        frame: &mut RgbaBuffer,
        reports: &ReportsAssets,
        palette: &UiPalette,
    ) -> u32 {
        let mut painted = 0;

        for tab in [ReportTab::Units, ReportTab::Casualties, ReportTab::Score] {
            painted += draw_report_button(
                frame,
                palette,
                reports.radio.as_ref(),
                tab.rect(),
                tab.caption(),
                self.tab == tab,
            );
        }

        painted
    }

    fn draw_arrows(
        &self,
        frame: &mut RgbaBuffer,
        reports: &ReportsAssets,
        palette: &UiPalette,
    ) -> u32 {
        let mut painted = 0;

        if let Some(pair) = reports.page_up.as_ref() {
            let pressed = crate::press::pressed(PAGE_UP);
            let image = if self.can_page_up() {
                pair.image(pressed)
            } else if let Some(disabled) = reports.page_up_disabled.as_ref() {
                disabled
            } else {
                pair.image(false)
            };

            painted += blit_simple(frame, palette, image, PAGE_UP.ulx, PAGE_UP.uly, true);
        }

        if let Some(pair) = reports.page_down.as_ref() {
            let pressed = crate::press::pressed(PAGE_DOWN);
            let image = if self.can_page_down() {
                pair.image(pressed)
            } else if let Some(disabled) = reports.page_down_disabled.as_ref() {
                disabled
            } else {
                pair.image(false)
            };

            painted += blit_simple(frame, palette, image, PAGE_DOWN.ulx, PAGE_DOWN.uly, true);
        }

        painted
    }

    /// `ReportMenu::DrawUnits` (`reportmenu.cpp:674-730`).
    fn draw_units(
        &self,
        frame: &mut RgbaBuffer,
        assets: &crate::assets::Assets,
        state: StateRef<'_>,
        palette: &UiPalette,
        selected: Option<UnitId>,
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let mut painted = 0;
        let top = CONTENT.uly + (UNIT_ROW_HEIGHT - 50) / 2;
        let end = (self.row_index() + UNIT_ROWS).min(self.unit_rows.len());

        // `SI_*`/`EI_*` pips of the statistics rows (`GameManager_DrawInfoDisplayRowIcons`);
        // without the 1:1 chrome panels the rows are drawn without pips.
        let empty_icons = crate::panels::StatIcons::default();
        let icons = assets
            .panels
            .as_ref()
            .map_or(&empty_icons, |panels| &panels.stat_icons);

        for (slot, id) in self.unit_rows[self.row_index()..end].iter().enumerate() {
            let Some(unit) = state.unit(*id) else {
                continue;
            };
            let uly = top + slot as i32 * UNIT_ROW_HEIGHT;

            // `ReportStats_DrawListItemIcon` at (x+16, y+25); buildings are scaled
            // 1:4 (`divisor = 2`), mobile units 1:2.
            if let Some(cargo) = assets.cargo.as_ref() {
                if let Some(icon) = cargo.icon(unit.unit_type) {
                    let zoom = if max_core::access::unit_type_flags(unit.unit_type)
                        & unit_flags::STATIONARY
                        != 0
                    {
                        16
                    } else {
                        32
                    };

                    painted += crate::mobilize::draw_icon(
                        frame,
                        palette,
                        unit.unit_type,
                        icon,
                        (CONTENT.ulx + 16, uly + 25),
                        zoom,
                        &crate::mobilize::team_lut(self.team),
                    );
                }
            }

            // The display name (`GetDisplayName`), clipped to the 80 px column.
            let name = crate::panels::unit_display_name(unit);
            let name = crate::menu::truncate_to_width(&name, 80, font);
            painted += draw_text_gnw(
                frame,
                CONTENT.ulx + 35,
                uly + (50 - font.height()) / 2,
                font,
                &name,
                palette.rgba(TEXT),
            )
            .max(0) as u32;

            // Cell `(grid_x + 1, grid_y + 1)` (`reportmenu.cpp:712-714`).
            let cell = format!("{},{}", unit.grid.x + 1, unit.grid.y + 1);
            painted += draw_text_gnw(
                frame,
                CONTENT.ulx + 265,
                uly + (50 - font.height()) / 2,
                font,
                &cell,
                palette.rgba(TEXT),
            )
            .max(0) as u32;

            // `ReportStats_Draw` (`reportstats.cpp:508-612`, called from
            // `ReportMenu::DrawUnits`, `reportmenu.cpp:703-708`): the four statistics
            // rows of the unit — `Hits`, `Ammo`/`Cargo`, `Speed`, `Shots` — overlaid
            // by the rows of its category: the power demand/production of a factory,
            // a mine or a generator (`ReportStats_DrawCommonUnit`, `:360-418`), the
            // workers/life support (`ReportStats_DrawStorageUnit`, `:420-477`), the
            // greenhouse match points (`ReportStats_DrawPointsUnit`, `:479-506`) and
            // the complex stock of a mine/storage (`:564-610`).
            //
            // The rows are the corner statistics window's data
            // ([`crate::panels::report_rows_for`], the oracle's `ReportStats_Draw`
            // rows), so the report and the panel never show different numbers.
            let rows = crate::panels::report_rows_for(state, unit, self.team);
            let bounds = PixelRect::new(UNIT_STATS.ulx, uly, UNIT_STATS.width, UNIT_STATS.height);

            // The bottom rules of the base rows 0–2 (`ReportStats_DrawRow` with
            // `drawline = true`, `reportstats.cpp:230-232`); the category rows are
            // drawn over rows 1–3 with `drawline = false` and keep them.
            painted += draw_stats_rules(frame, bounds, palette);
            painted += crate::panels::draw_stat_rows(frame, bounds, &rows, palette, icons);

            // Status message (`UpdateSelectedUnitStatus`, `:1103-1146`).
            let status = status_line(state, unit);
            let status = crate::menu::truncate_to_width(&status, CONTENT.width - 310, font);
            painted += draw_text_gnw(
                frame,
                CONTENT.ulx + 310,
                uly + (50 - font.height()) / 2,
                font,
                &status,
                palette.rgba(0x04),
            )
            .max(0) as u32;

            // `GameManager_DrawUnitSelector`: the selected unit's row is marked.
            if selected == Some(*id) {
                painted += draw_row_selector(frame, uly, palette);
            }
        }

        painted
    }

    /// `ReportMenu::DrawCasualties` (`reportmenu.cpp:732-785`).
    fn draw_casualties(
        &self,
        frame: &mut RgbaBuffer,
        assets: &crate::assets::Assets,
        state: StateRef<'_>,
        palette: &UiPalette,
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let mut painted = 0;
        let mut x = CONTENT.ulx + 145;
        let width = (CONTENT.width - 145) / 4;

        // Team headers (`:754-760`).
        for team in [TeamId::RED, TeamId::GREEN, TeamId::BLUE, TeamId::GRAY] {
            let Some(info) = state.team(team) else {
                continue;
            };

            if info.team_type != TeamKind::None {
                painted += draw_text_gnw_centered(
                    frame,
                    PixelRect::new(x, CONTENT.uly, width, font.height() + 1),
                    font,
                    team_name(team),
                    palette.rgba(TEAM_COLORS[team.0 as usize]),
                )
                .max(0) as u32;
                x += width;
            }
        }

        let top = CONTENT.uly + 20 + (CASUALTY_ROW_HEIGHT - 40) / 2;
        let end = (self.row_index() + CASUALTY_ROWS).min(self.casualty_types.len());

        for (slot, unit_type) in self.casualty_types[self.row_index()..end]
            .iter()
            .enumerate()
        {
            let uly = top + slot as i32 * CASUALTY_ROW_HEIGHT;
            let mut x = CONTENT.ulx + 145;

            // `ReportStats_DrawListItem(..., 140, 0xA2)` at (ulx, uly).
            if let Some(cargo) = assets.cargo.as_ref() {
                if let Some(icon) = cargo.icon(*unit_type) {
                    let zoom = if max_core::access::unit_type_flags(*unit_type)
                        & unit_flags::STATIONARY
                        != 0
                    {
                        16
                    } else {
                        32
                    };

                    painted += crate::mobilize::draw_icon(
                        frame,
                        palette,
                        *unit_type,
                        icon,
                        (CONTENT.ulx + 16, uly + 16),
                        zoom,
                        &crate::mobilize::team_lut(self.team),
                    );
                }
            }

            let name = crate::mobilize::unit_label(*unit_type);
            let name = crate::menu::truncate_to_width(name, 105, font);
            painted += draw_text_gnw(
                frame,
                CONTENT.ulx + 35,
                uly + (32 - font.height()) / 2,
                font,
                &name,
                palette.rgba(TEXT),
            )
            .max(0) as u32;

            // One number per active team (`:771-776`).
            for team in [TeamId::RED, TeamId::GREEN, TeamId::BLUE, TeamId::GRAY] {
                let Some(info) = state.team(team) else {
                    continue;
                };

                if info.team_type == TeamKind::None {
                    continue;
                }

                let value = info.casualties_for(*unit_type as u16);
                let right = x + width / 2 + 15;
                let text = report_number(i64::from(value));
                let text_width = font.text_width(&text);

                painted += draw_text_gnw(
                    frame,
                    right - text_width,
                    uly + (32 - font.height()) / 2,
                    font,
                    &text,
                    palette.rgba(TEAM_COLORS[team.0 as usize]),
                )
                .max(0) as u32;
                x += width;
            }
        }

        painted
    }

    /// `ReportMenu::DrawScores` (`reportmenu.cpp:787-980`): the team lines at the
    /// top and the 50-turn graph below.
    fn draw_scores(
        &self,
        frame: &mut RgbaBuffer,
        state: StateRef<'_>,
        palette: &UiPalette,
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let mut painted = 0;
        let turn = state.turn_counter();
        let limit = state.victory_limit();
        let score_victory = state.victory_type() == VictoryType::Score;

        let x1 = CONTENT.ulx + 38;
        let y1 = CONTENT.uly + 60;
        let x2 = CONTENT.ulx + CONTENT.width;
        let y2 = CONTENT.uly + CONTENT.height - 22;

        let ecospheres: [i32; 5] = std::array::from_fn(|team| ecosphere_count(state, TeamId(team as u8)));
        let mut max_score: i64 = 0;
        let mut active_teams = Vec::new();

        for team in [TeamId::RED, TeamId::GREEN, TeamId::BLUE, TeamId::GRAY] {
            let Some(info) = state.team(team) else {
                continue;
            };

            if info.team_type == TeamKind::None {
                continue;
            }

            active_teams.push(team);

            let score = i64::from(ecospheres[team.0 as usize]) * 10 + i64::from(info.team_points);
            max_score = max_score.max(score);

            for value in info.score_graph {
                max_score = max_score.max(i64::from(value));
            }
        }

        let max_score = (max_score.max(20) + 9) / 10 * 10;
        let width = x2 - x1;
        let height = y2 - y1;
        let yellow = palette.rgba(GRAPH_AXIS);
        let marker = palette.rgba(GRAPH_MARKER);

        // Team summary lines (`:822-853`), one 12 px row each.
        let mut y = CONTENT.uly;
        for team in &active_teams {
            let info = state.team(*team).expect("the team was just read");
            let eco = ecospheres[team.0 as usize];
            let unit_name = if eco == 1 { "Eco-sphere" } else { "Eco-spheres" };
            let line = format!(
                "{}: {} points, {} {}",
                team_name(*team),
                info.team_points,
                eco,
                unit_name
            );

            painted += draw_text_gnw(
                frame,
                CONTENT.ulx,
                y,
                font,
                &line,
                palette.rgba(TEAM_COLORS[team.0 as usize]),
            )
            .max(0) as u32;
            y += 12;
        }

        // Axes (`:861-862`).
        painted += report_line(frame, (x1 - 2, y1), (x1 - 2, y2 + 2), yellow);
        painted += report_line(frame, (x1 - 2, y2 + 2), (x2 - 1, y2 + 2), yellow);

        // Y labels (`:867-871`): ten steps of `max_score / 10`.
        for step in 0..=10 {
            let value = max_score * step / 10;
            let value_y = y2 - ((value * i64::from(height)) / max_score) as i32 - 10;
            let text = report_number(value);
            let text_width = font.text_width(&text);

            painted += draw_text_gnw(
                frame,
                x1 - 4 - text_width,
                value_y,
                font,
                &text,
                yellow,
            )
            .max(0) as u32;
        }

        // X labels (`:873-893`): every 10 turns of the 60-column window.
        let y_min = (turn - 49).max(1);
        let y_max = turn + 10;
        let first = ((y_min - turn) / 10) * 10 + turn;
        let mut index = first;
        while index <= y_max {
            let text = report_number(i64::from(index));
            let text_width = font.text_width(&text);
            let x = ((index - y_min) * width) / 60 + x1;

            painted += draw_text_gnw(frame, x - text_width, y2 + 4, font, &text, yellow)
                .max(0) as u32;
            index += 10;
        }

        // Current-turn vertical marker (`:895-899`).
        if y_min != turn {
            let x = ((turn - y_min) * width) / 60 + x1;
            painted += report_line(frame, (x, y1), (x, y2), marker);
        }

        // Victory limit line (`:901-921`).
        let limit_value = if score_victory {
            i64::from(limit)
        } else {
            let mut value = 10i64;

            for team in &active_teams {
                let info = state.team(*team).expect("active team");
                let planned = i64::from(ecospheres[team.0 as usize])
                    * i64::from(limit - turn)
                    + i64::from(info.team_points);
                value = value.max(planned);
            }

            value
        };

        if limit_value <= max_score {
            let y = y2 - ((limit_value * i64::from(height)) / max_score) as i32;
            painted += report_line(frame, (x1, y), (x2 - 1, y), marker);
        }

        // Team curves (`:923-976`).
        for team in &active_teams {
            let info = state.team(*team).expect("active team");
            let color = palette.rgba(TEAM_COLORS[team.0 as usize]);
            let offset = team.0 as i32;
            let graph = |value: i64| y2 - ((value * i64::from(height)) / max_score) as i32;

            let mut previous = match score_value(info, y_min, turn) {
                Some(value) => (x1 + offset, graph(i64::from(value)) + offset),
                None => (x1 + offset, graph(i64::from(info.team_points)) + offset),
            };

            for step in y_min + 1..turn {
                let current_x = ((step - y_min) * width) / 60 + x1 + offset;
                let current = (
                    current_x,
                    graph(i64::from(score_value(info, step, turn).unwrap_or(0))) + offset,
                );

                painted += report_line(
                    frame,
                    (previous.0, previous.1),
                    (current.0, current.1),
                    color,
                );
                previous = current;
            }

            if y_min < turn {
                let current_x = ((turn - y_min) * width) / 60 + x1 + offset;
                let current = (current_x, graph(i64::from(info.team_points)) + offset);

                painted += report_line(
                    frame,
                    (previous.0, previous.1),
                    (current.0, current.1),
                    color,
                );
                previous = current;
            }

            let future_x = ((y_max - y_min) * width) / 60 + x1 + offset;
            let future = (
                future_x,
                graph(i64::from(ecospheres[team.0 as usize]) * 10 + i64::from(info.team_points))
                    + offset,
            );

            painted += report_line(
                frame,
                (previous.0, previous.1),
                (future.0, future.1),
                color,
            );
        }

        painted
    }
}

/// `GetWorkingEcoSphereCount` (`reportmenu.cpp:1086-1101`): powered `GREENHSE`
/// buildings of a non-eliminated team.
pub fn ecosphere_count(state: StateRef<'_>, team: TeamId) -> i32 {
    let eliminated = state
        .team(team)
        .is_some_and(|info| info.team_type == TeamKind::Eliminated);

    if eliminated {
        return 0;
    }

    state
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            state.unit(*id).is_some_and(|unit| {
                unit.team == team
                    && unit.unit_type == UnitType::EcoSphere
                    && unit.orders == UnitOrder::PowerOn
            })
        })
        .count() as i32
}

/// `score_graph` value of a turn (`score_graph[i + 49 - turn]`, newest at 49).
fn score_value(info: &max_core::team::TeamInfo, turn: i32, current: i32) -> Option<i16> {
    if turn == current {
        return None;
    }

    let index = turn + 49 - current;

    if index < 0 {
        return None;
    }

    info.score_graph.get(index as usize).copied()
}

/// `ReportMenu_TeamNames[team]` (`_(a18e)`/`_(f3cd)`/`_(2b0e)`/`_(7e3b)`).
pub fn team_name(team: TeamId) -> &'static str {
    match team.0 {
        0 => "Red Team",
        1 => "Green Team",
        2 => "Blue Team",
        3 => "Gray Team",
        _ => "Alien",
    }
}

/// `ReportStats_DrawNumber`: `> 1e6` → `%.1fM`, `> 1000` → `%.1fk`, else integer.
pub fn report_number(value: i64) -> String {
    if value > 1_000_000 {
        format!("{:.1}M", value as f64 / 1_000_000.0)
    } else if value > 1_000 {
        format!("{:.1}k", value as f64 / 1_000.0)
    } else {
        value.to_string()
    }
}

/// Base attribute of a unit (`GetBaseValues()->GetAttribute(...)`).
fn base_attribute(unit: &UnitInfo, attribute: u8) -> i32 {
    unit.base_values.get_attribute(attribute)
}

/// The status column of the `Units` report — a compact
/// `GameManager_GetUnitStatusMessage` (`reportmenu.cpp:1103-1146`).
pub fn status_line(state: StateRef<'_>, unit: &UnitInfo) -> String {
    if let Some(message) = crate::panels::builder_status_message(state, unit) {
        if let Some(first) = message.lines().next() {
            return first.to_string();
        }
    }

    match unit.orders {
        UnitOrder::Idle | UnitOrder::Await => "Idle".to_string(),
        UnitOrder::Sentry => "Sentry".to_string(),
        UnitOrder::Move | UnitOrder::MoveToAttack | UnitOrder::MoveToUnit => "Moving".to_string(),
        UnitOrder::Build | UnitOrder::HaltBuilding | UnitOrder::HaltBuilding2 => {
            "Building".to_string()
        }
        UnitOrder::PowerOn => "Power On".to_string(),
        UnitOrder::PowerOff => "Power Off".to_string(),
        UnitOrder::Fire => "Firing".to_string(),
        UnitOrder::Land => "Landing".to_string(),
        UnitOrder::TakeOff => "Taking off".to_string(),
        UnitOrder::Load => "Loading".to_string(),
        UnitOrder::Unload => "Unloading".to_string(),
        UnitOrder::Repair => "Repairing".to_string(),
        UnitOrder::Reload => "Reloading".to_string(),
        UnitOrder::Transfer => "Transferring".to_string(),
        UnitOrder::Upgrade => "Upgrading".to_string(),
        UnitOrder::Disable => "Disabled".to_string(),
        UnitOrder::Explode => "Exploding".to_string(),
        UnitOrder::NewAllocate => "Allocating".to_string(),
        UnitOrder::Clear => "Clearing".to_string(),
        UnitOrder::Activate => "Activating".to_string(),
        other => format!("{other:?}"),
    }
}

/// `Button::SetCaption` colours of the reports buttons (`button.cpp:412-449`):
/// released `Fonts_GoldColor (165,175,199)`, pressed `Fonts_DarkOrageColor (5,56,199)`.
fn caption_colors(pressed: bool) -> (u8, u8, u8) {
    if pressed {
        (5, 56, 199)
    } else {
        (165, 175, 199)
    }
}

/// A `DPTMNUUP/DN` button with a `GNW_TEXT_FONT_5` caption, like `Button::SetCaption`
/// in the reports window (`Text_SetFont(GNW_TEXT_FONT_5)` is active there).
fn draw_report_button(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    pair: Option<&MenuButtonPair>,
    rect: PixelRect,
    caption: &str,
    latched: bool,
) -> u32 {
    let Some(pair) = pair else {
        return 0;
    };
    let pressed = latched || crate::press::pressed(rect);
    let mut painted = blit_simple(
        frame,
        palette,
        pair.image(pressed),
        rect.ulx,
        rect.uly,
        true,
    );

    if !caption.is_empty() {
        let (base, outline, shadow) = caption_colors(pressed);
        let font = GnwFontId::Font5.font();
        let text_width = font.text_width(caption) + 1;
        let x = rect.ulx + (rect.width - text_width) / 2;
        let y = rect.uly + (rect.height - font.height()) / 2;

        painted += max_render::text::draw_text_gnw_shadowed(
            frame,
            x,
            y,
            font,
            caption,
            palette.rgba(base),
            palette.rgba(outline),
            palette.rgba(shadow),
        )
        .max(0) as u32;
    }

    painted
}

/// One Bresenham segment with a pixel counter (`ReportStats`/score graph lines).
fn report_line(
    frame: &mut RgbaBuffer,
    from: (i32, i32),
    to: (i32, i32),
    color: Rgba,
) -> u32 {
    crate::hud::draw_line(frame, from, to, color);
    1
}

/// The bottom rules of the base statistics rows — `ReportStats_DrawRow`
/// (`reportstats.cpp:230-232`): `draw_line(…, 0, height, width - 1, height, 0x3C)`
/// under rows 0–2 of `ReportStats_Draw` (`:512-552`), drawn even when the row
/// itself stays empty (`base_value == 0`).
fn draw_stats_rules(frame: &mut RgbaBuffer, bounds: PixelRect, palette: &UiPalette) -> u32 {
    let mut painted = 0;

    for row_id in 0..3 {
        let y = crate::panels::stat_row_rect(bounds, row_id).lry();

        painted += report_line(
            frame,
            (bounds.ulx, y),
            (bounds.lrx() - 1, y),
            palette.rgba(STAT_RULE),
        );
    }

    painted
}

/// The eight filter checkboxes and their labels (`reportmenu.cpp:257-339`).
fn draw_filters(
    frame: &mut RgbaBuffer,
    reports: &ReportsAssets,
    palette: &UiPalette,
    filters: &ReportFilters,
) -> u32 {
    let font = GnwFontId::Font5.font();
    let mut painted = 0;

    // `Include:` / `Limit To:` headers (`Text_TextLine`, colour 0xA2).
    painted += draw_text_gnw(
        frame,
        INCLUDE_LABEL.0,
        INCLUDE_LABEL.1,
        font,
        "Include:",
        palette.rgba(TEXT),
    )
    .max(0) as u32;
    painted += draw_text_gnw(
        frame,
        LIMIT_LABEL.0,
        LIMIT_LABEL.1,
        font,
        "Limit To:",
        palette.rgba(TEXT),
    )
    .max(0) as u32;

    for (index, rect) in CHECKBOXES.iter().enumerate() {
        let checked = filters.get(index);
        let image = if checked {
            reports.checked.as_ref()
        } else {
            reports.unchecked.as_ref()
        };

        if let Some(image) = image {
            painted += blit_simple(frame, palette, image, rect.ulx, rect.uly, true);
        } else {
            painted += 1;
        }

        if let Some(label) = CHECKBOX_LABELS.get(index) {
            painted += draw_text_gnw(
                frame,
                rect.ulx + 21,
                rect.uly + (rect.height - font.height()) / 2,
                font,
                label,
                palette.rgba(TEXT),
            )
            .max(0) as u32;
        }
    }

    painted
}

fn draw_help(frame: &mut RgbaBuffer, palette: &UiPalette, reports: &ReportsAssets) -> u32 {
    let Some(pair) = reports.help.as_ref() else {
        return 0;
    };
    let pressed = crate::press::pressed(HELP);

    blit_simple(
        frame,
        palette,
        pair.image(pressed),
        HELP.ulx,
        HELP.uly,
        true,
    )
}

/// `GameManager_DrawUnitSelector`-like mark of the selected `Units` row.
fn draw_row_selector(frame: &mut RgbaBuffer, uly: i32, palette: &UiPalette) -> u32 {
    let color = palette.rgba(0x02);
    let rect = PixelRect::new(CONTENT.ulx, uly + 4, CONTENT.width - 1, 42);
    let mut painted = report_line(
        frame,
        (rect.ulx, rect.uly),
        (rect.lrx() - 1, rect.uly),
        color,
    );
    painted += report_line(
        frame,
        (rect.ulx, rect.uly),
        (rect.ulx, rect.lry() - 1),
        color,
    );
    painted += report_line(
        frame,
        (rect.ulx, rect.lry() - 1),
        (rect.lrx() - 1, rect.lry() - 1),
        color,
    );
    painted += report_line(
        frame,
        (rect.lrx() - 1, rect.uly),
        (rect.lrx() - 1, rect.lry() - 1),
        color,
    );

    painted
}

#[cfg(test)]
#[path = "reports_tests.rs"]
mod tests;
