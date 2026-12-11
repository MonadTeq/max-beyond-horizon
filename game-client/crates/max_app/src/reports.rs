//! Reports screen — C++ `ReportMenu` (`origins/max-cpp-port/src/reportmenu.cpp`).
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
use max_core::unit_values::{ATTRIB_ATTACK, ATTRIB_HITS};
use max_core::universe::StateRef;
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::text::{draw_text_gnw, draw_text_gnw_centered, GnwFontId};

use crate::menu::{blit_simple, draw_big_image_at, MenuButtonPair};
use crate::panels::UiPalette;
use crate::ui::Key;

// The `reports` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::reports::*` paths are unchanged.
mod assets;
mod data;
mod draw;
mod input;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::assets::ReportsAssets;
pub(crate) use self::data::base_attribute;
pub use self::data::ecosphere_count;
pub use self::data::report_number;
pub(crate) use self::data::score_value;
pub use self::data::status_line;
pub use self::data::team_name;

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
    /// The selected unit captured when the screen opened — `selected_unit` at
    /// `ReportMenu::Run` entry (`reportmenu.cpp:408`). On close the oracle compares
    /// it with `GameManager_SelectedUnit` and re-centres the map only when the
    /// selection changed during the report (`:499-506`).
    pub selected_at_open: Option<UnitId>,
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
            selected_at_open: None,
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
}

#[cfg(test)]
#[path = "reports_tests.rs"]
mod tests;
