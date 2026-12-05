//! Pre-landing mobilization screen — a full port of `CargoMenu`.
//!
//! # Oracle
//!
//! * `cargomenu.cpp` — `CargoMenu` (`CARGOPIC` background): the "Available" and
//!   "Purchased" lists, cargo loading with a slider, buy/sell, the gold bar,
//!   the `CRGTOG` toggle (buy ↔ upgrade), the filters
//!   `SELGRD`/`SELAIR`/`SELSEA`/`SELBLD`/`SELCBT`, the buttons `CRGBUY`, `CRGDEL`,
//!   `BLDONE`, `BLDCAN`, `BLDHLP`, `BLDDES`, the list arrows;
//! * `abstractupgrademenu.cpp` — the upgrades column (`UpgradeControl`),
//!   `IsUnitFiltered`/`IsBetterUnit`, `DrawUnitStats` (the `VERTGOLD` gold bar),
//!   `VERTGOLD`), `CommitUpgradeChanges`;
//! * `purchaseTypeSelector.cpp` — prices in the type list
//!   (`Cargo_GetRawConsumptionRate(CONSTRCT|TRAINHAL|LANDPLT, 1) * turns`);
//! * `cargoselector.cpp` — "Purchased" rows (`I_*` icon, "Name N (Full)");
//! * `unittypeselector.cpp`/`scrollbar.cpp` — 32 px rows, `max_item_count`,
//!   `LoadVerticalBar` (the `VERTRAW`/`VERTFUEL`/`VERTGOLD` bars);
//! * `reportstats.cpp` — `ReportStats_DrawListItemIcon` (32×32 icon, scale
//!   1/2 for mobile and 1/4 for stationary), `DrawNumber`/`DrawText` (the number
//!   is right-aligned in the column).
//!
//! # Layout (`cargomenu.cpp` coordinates)
//!
//! | Area | Coordinates | Source |
//! |---|---|---|
//! | Portrait | (11,13) 280×240 | `unit_portrait_window` |
//! | Description | (11+16,13+17) 280×230 | `Text_TextBox` over the portrait |
//! | Lot icon / `Purchased` list | (337,45) 118×185, rows 32 px (5) | `wininfo2` |
//! | `Available` list | (482,80) 123×290, rows 32 px (9) | `wininfo1` |
//! | List price column | x 610..625, right edge 625 | `PurchaseTypeSelector` |
//! | Statistics | (11,293) 250×174 | `stats_background` |
//! | Upgrades column | (283,293) 38×174, row 19 px | `button_background` |
//! | Upgrade price column | (321,293) 40×174, number + `I_GOLD` | `cost_background` |
//! | Gold bar | (361,276) 40×140, `VERTGOLD` fill from the bottom | `gold_background` |
//! | Cargo slider | (421,301) 20×115, value 5·N | `LimitedScrollbar` |
//! | Cargo counter | (421,276) 20×10 | `xfer_amount_background` |
//! | Title | (473,7) 158×18 | `_(eb71)` «Purchase Menu» |
//! | `Buy` / `Delete` / `Cancel` / `Done` / `Help` / `Description` / `CRGTOG` | (590,386) 41×22; (412,240) 53×23; (357,452) 62×23; (447,452) 54×23; (420,452) 26×23; (292,264) 17×17; (542,446) 81×32 |
//!
//! # Behavior
//!
//! * `CargoMenu::unit_types1` — 15 purchasable types (the buy list); the upgrade
//!   mode shows the **full** filtered list
//!   (`IsUnitFiltered`: `UPGRADABLE`, built by the team, domain on,
//!   optionally "combat only"), sorted by `IsBetterUnit`.
//! * Buy price — `3 * ATTRIB_TURNS` of the **current** values
//!   (`unitvalues_actual`, after upgrades), the sale refund — the same price
//!   plus `cargo / 5`.
//! * Cargo: 1 credit per 5 units, capacity `ATTRIB_STORAGE / 5` (for `GOLDTRCK`
//!   capacity 0 — like `Select` in C++); the free mission cargo (`SC_L0001`)
//!   cannot be reduced below the starting one (`xfer_take_max`).
//! * Upgrades (`UpgradeControl`): `ATTRIB_ATTACK`, `ROUNDS`, `RANGE`, `AMMO`
//!   (only if there is a base attack), `ARMOR`, `HITS`, `SCAN`, `SPEED`; the price —
//!   [`max_core::research::UpgradeQuote`] (the integer
//!   `UpgradeControl_CalculateCost`, checked against the C++ vectors), the step — 1/2/5/10,
//!   the display limit — `UPGRADECONTROL_UPGRADE_COST_LIMIT` (800). `ATTRIB_TURNS`
//!   is not added by a control in the C++ port (`UPGRADE_CONTROL_9` is not
//!   used) — `CargoMenu::UpdateTeamGold` is dead code there.
//! * `Done` commits the credits/loadout/changed `UnitValues`
//!   (`CommitUpgradeChanges`): they go into `LocalSetup` and are applied to
//!   `TeamUnits.current_values` before landing.
//!
//! # Deliberate differences
//!
//! * The list icons — `I_*` resources (sprite format): body (frame 0) and
//!   a separate turret/gun frame (frame 1) for `TURRET_SPRITE`/
//!   `SPINNING_TURRET`, like `ReportStats_DrawListItemIcon`. The turret shift —
//!   `angle_offsets[2]` from `D_*` (`Unit::GetFrameInfo()`), divided by
//!   `divisor` (1 for mobile, 2 for stationary).
//! * Portrait — big image `P_*` 300×240 1:1, like `WindowManager_LoadBigImage`
//!   (`palette_from_image=false`, `ulx/uly` from the resource = 0): the indices are read
//!   with the `CARGOPIC` window palette. The C++ port writes 300 px into the dialog buffer **without
//!   clipping**, so its 20 right pixels spill onto the background; here the portrait
//!   is clipped by the `unit_portrait_window` window (280×240) — like the original window.
//! * Description — `Unit::GetDescription()`: the `language.json` (en-US) texts by
//!   the hex key from `SC_UNITS`, 93 records in `data/cargo_unit_data.json`
//!   ([`crate::cargo_unit_data`]). Drawn over the portrait
//!   (`Text_TextBox(16,17,280,230, GNW_TEXT_OUTLINE|0xA2)`, font 5, wrapping
//!   `Text_SplitText`). 24 service types (debris, explosions, projectiles,
//!   `HARVSTER`, `WALDO`) have no description in the original, but they are also unreachable in
//!   `CargoMenu` (no `UPGRADABLE`/not buildable).
//! * `UnitStats_DrawStats` — 1:1: the `I_*` icon grid (`I_HRDATK`, `I_SHOTS`,
//!   `I_RANGE`, `I_AMMO`, `I_RAW`/`I_RAWE`/`I_FUEL`/`I_GOLD`/`I_GOLDE`,
//!   `I_POWER`, `I_LIFE`, `I_ARMOR`, `I_HITS`, `I_SCAN`, `I_SPEED`), the pips step
//!   `UnitStats_DrawIcons`, the red row lines, the numbers/labels
//!   `ReportStats_DrawNumber`/`Text_Blit` (x=24/28, clip 49 px).
//! * The `Cost`/`Credit`/`Cargo` numbers under the lists: in the C++ port only the
//!   labels are drawn (the numbers were lost during porting), here the values are output over
//!   the labels (as in the original game).
//! * `Help` (`BLDHLP`) opens the `CARGO_SETUP` window (`HelpMenu_Menu`,
//!   `HELPFRAM`, P8) over `CARGOPIC`; `?` does the same.
//! * Sounds (`KCARG0`/`NDONE0`/…) are not played (the audio layer is separate).
//! * The AI still gets the standard `SC_L0001` loadout
//!   (`RollTeamMissionSupplies` is not ported) — this has not changed.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use max_assets::image::{BigImage, SimpleImage};
use max_assets::res::ResArchive;
use max_assets::sprite::{decode_sprite, SpriteFrame};
use max_core::access::unit_type_flags;
// Explicit import of the classification extension type (`UnitTypeClassify` — sealed in
// max_core); no glob re-exports (phase 5.2).
use max_core::deploy::{TeamSupply, DEFAULT_MISSION_LOADOUT};
use max_core::enums::{unit_flags, TeamClan, UnitType, UNIT_END};
use max_core::production::builder_type;
use max_core::research::UpgradeQuote;
use max_core::team::TeamId;
#[cfg(test)]
use max_core::unit_values::base_unit_values;
use max_core::unit_values::{
    team_base_values, UnitValues, ATTRIB_AMMO, ATTRIB_ARMOR, ATTRIB_ATTACK, ATTRIB_HITS,
    ATTRIB_RANGE, ATTRIB_ROUNDS, ATTRIB_SCAN, ATTRIB_SPEED, ATTRIB_STORAGE, ATTRIB_TURNS,
};
use max_core::victory::{
    cargo_fuel_consumption_rate, cargo_gold_consumption_rate, cargo_life_consumption_rate,
    cargo_power_consumption_rate, cargo_raw_consumption_rate,
};
use max_core::UnitTypeClassify;
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::text::{draw_text_gnw, draw_text_gnw_centered, GnwFont, GnwFontId};
use max_render::{ColorLut, TeamColors};

use crate::assets::Assets;
use crate::cargo_unit_data;
use crate::menu::{
    blit_simple, draw_big_image, draw_big_image_at, draw_image_button, wrap_gnw_text,
    MenuButtonPair,
};
use crate::panels::UiPalette;
use crate::ui::Key;
use crate::upgrademenu::{is_better_unit, is_buildable, UpgradeFilter};

// The `mobilize` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::mobilize::*` paths are unchanged.
mod assets;
mod draw;
mod input;
mod model;
mod statcols;
mod upgrade;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::assets::CargoMenuAssets;
pub use self::assets::UnitIcon;
pub(crate) use self::statcols::build_rate_for;
pub(crate) use self::statcols::center_y;
pub(crate) use self::statcols::draw_button;
pub(crate) use self::statcols::draw_description;
pub(crate) use self::statcols::draw_filter;
pub(crate) use self::statcols::draw_filter_button;
pub(crate) use self::statcols::draw_hline;
pub(crate) use self::statcols::draw_icon;
pub(crate) use self::statcols::draw_scroll;
pub(crate) use self::statcols::draw_selection;
pub(crate) use self::statcols::draw_stats;
pub(crate) use self::statcols::draw_text_right;
pub(crate) use self::statcols::draw_upgrade_arrow;
pub(crate) use self::statcols::draw_vertical_bar;
pub(crate) use self::statcols::draw_wrapped;
pub(crate) use self::statcols::fit_label;
pub(crate) use self::statcols::team_lut;

// ---------------------------------------------------------------------------
// CargoMenu layout (cargomenu.cpp)
// ---------------------------------------------------------------------------

/// Original frame width.
pub const SCREEN_WIDTH: i32 = 640;
/// Original frame height.
pub const SCREEN_HEIGHT: i32 = 480;

/// Portrait (`unit_portrait_window`, 11,13 + 280×240).
pub const PORTRAIT: PixelRect = PixelRect::new(11, 13, 280, 240);
/// "Available" list (`wininfo1` 482,80 — 605,370).
pub const AVAILABLE_AREA: PixelRect = PixelRect::new(482, 80, 123, 290);
/// List row height (`unittypeselector.cpp:64`, `* 32`).
pub const LIST_ROW: i32 = 32;
/// Rows in "Available": `(370 - 80) / 32`.
pub const AVAILABLE_ROWS: usize = 9;
/// Price column of the "Available" list (`PurchaseTypeSelector`, x = 482 + 128, 15 px,
/// the number right-aligned to 625).
pub const PRICE_COLUMN: PixelRect = PixelRect::new(610, 80, 15, 288);
/// "Purchased" list (`wininfo2` 337,45 — 455,230).
pub const PURCHASED_AREA: PixelRect = PixelRect::new(337, 45, 118, 185);
/// Rows in "Purchased": `(230 - 45) / 32`.
pub const PURCHASED_ROWS: usize = 5;
/// "Purchased" title (`Text_TextBox(337,22,118,10)`).
pub const PURCHASED_HEADER: PixelRect = PixelRect::new(337, 22, 118, 10);
/// Separator under "Purchased" (`draw_line(337,34 — 455,34)`).
pub const PURCHASED_LINE_Y: i32 = 34;
/// "Available" title (`Text_TextBox(482,57,143,10)`).
pub const AVAILABLE_HEADER: PixelRect = PixelRect::new(482, 57, 143, 10);
/// Separator under "Available" (`draw_line(482,69 — 625,69)`).
pub const AVAILABLE_LINE_Y: i32 = 69;
/// "Cost" title above the price column (`Text_TextBox(625 - w, 57, w, 10)`).
pub const COST_HEADER: PixelRect = PixelRect::new(610, 57, 15, 10);
/// Window title (`Text_TextBox(473,7,158,18, COLOR_GREEN)`).
pub const TITLE: PixelRect = PixelRect::new(473, 7, 158, 18);

/// Statistics block (`stats_background` 11,293,250,174).
pub const STATS: PixelRect = PixelRect::new(11, 293, 250, 174);
/// Statistics row: `UnitStats_DrawText` — 19 px, the number/label centered.
pub const STAT_ROW: i32 = 19;
/// Where the pips start (`UnitStats_DrawStats`: `&buffer[76]`).
pub const STAT_ICON_X: i32 = 76;
/// How many pixels are allotted to the label (`Text_Blit(..., 49, ...)`).
pub const STAT_LABEL_WIDTH: i32 = 49;
/// Description area: `Text_TextBox(unit_portrait_window.buffer, ..., 16, 17,
/// 280, 230, GNW_TEXT_OUTLINE | 0xA2, false, false)` — from (11,13).
pub const DESCRIPTION: PixelRect = PixelRect::new(PORTRAIT.ulx + 16, PORTRAIT.uly + 17, 280, 230);
/// `ReportStats_DrawNumber`/`Text_Blit` in a statistics row: `COLOR_YELLOW`.
pub const STAT_COLOR_NUMBER: u8 = 0x04;
/// `UnitStats_DrawText(..., 0xA2)` — the label and description number color.
pub const STAT_COLOR_LABEL: u8 = 0xA2;
/// `COLOR_RED` — row separator lines and the upgrade delta.
pub const STAT_COLOR_LINE: u8 = 0x01;
/// `COLOR_BLACK` — description outline (`GNW_TEXT_OUTLINE` → `Color_RGB2Color(0)`).
pub const STAT_COLOR_OUTLINE: u8 = 0x00;

/// Statistics row labels — `language.json` en-US, like `_(...)` in
/// `unitstats.cpp` (`Attack` `_(98a8)`, `Shots` `_(5e40)`, `Range` `_(2540)`,
/// `Ammo` `_(d510)`, `Cargo` `_(054b)`, `Prod.` `_(527f)`/`_(3641)`,
/// `Uses` `_(9e61)`, `Armor` `_(49d1)`, `Hits` `_(6e4e)`, `Scan` `_(d10e)`,
/// `Speed` `_(6136)`, `Cost` `_(7dfb)`).
pub const STAT_ATTACK: &str = "Attack";
/// `_(5e40)`.
pub const STAT_SHOTS: &str = "Shots";
/// `_(2540)`.
pub const STAT_RANGE: &str = "Range";
/// `_(d510)`.
pub const STAT_AMMO: &str = "Ammo";
/// `_(054b)`.
pub const STAT_CARGO: &str = "Cargo";
/// `_(527f)` (production) and `_(3641)` (life support).
pub const STAT_PROD: &str = "Prod.";
/// `_(9e61)` — resource consumption.
pub const STAT_USES: &str = "Uses";
/// `_(49d1)`.
pub const STAT_ARMOR: &str = "Armor";
/// `_(6e4e)`.
pub const STAT_HITS: &str = "Hits";
/// `_(d10e)`.
pub const STAT_SCAN: &str = "Scan";
/// `_(6136)`.
pub const STAT_SPEED: &str = "Speed";
/// `_(7dfb)`.
pub const STAT_COST: &str = "Cost";
/// Upgrade price column (`cost_background` 321,293,40,174).
pub const COST: PixelRect = PixelRect::new(321, 293, 40, 174);
/// Upgrade arrows column (`button_background` 283,293,38,174).
pub const CONTROL_BUTTONS: PixelRect = PixelRect::new(283, 293, 38, 174);
/// Upgrade row step (`upgrade_control_next_uly += 19`).
pub const CONTROL_ROW: i32 = 19;
/// Gold bar (`gold_background` 361,276,40,140).
pub const GOLD_BAR: PixelRect = PixelRect::new(361, 276, 40, 140);
/// Cargo slider (`Scrollbar` 421,301 — 441,416; layout-owned for the fuel glow).
pub const CARGO_BAR: PixelRect = max_render::layout::CARGO_BAR;
/// Cargo counter above the slider (`xfer_amount_bounds` 421,276 — 441,286).
pub const CARGO_AMOUNT: PixelRect = PixelRect::new(421, 276, 20, 10);

/// "Description" label (`Text_TextBox(209,264,80,17)`).
pub const DESCRIPTION_LABEL: PixelRect = PixelRect::new(209, 264, 80, 17);
/// "Cost" label (`Text_TextBox(320,283,48,16)`).
pub const COST_LABEL: PixelRect = PixelRect::new(320, 283, 48, 16);
/// "Credit" label (`Text_TextBox(358,283,48,16)`).
pub const CREDIT_LABEL: PixelRect = PixelRect::new(358, 283, 48, 16);
/// "Cargo" label (`Text_TextBox(409,283,48,16)`).
pub const CARGO_LABEL: PixelRect = PixelRect::new(409, 283, 48, 16);

/// `Buy` button (`CRGBUY_U`, 41×22).
pub const BUY_BUTTON: PixelRect = PixelRect::new(590, 386, 41, 22);
/// `Delete` button (`CRGDEL_U`, 53×23).
pub const DELETE_BUTTON: PixelRect = PixelRect::new(412, 240, 53, 23);
/// `Cancel` button (`BLDCAN_U`, 62×23).
pub const CANCEL_BUTTON: PixelRect = PixelRect::new(357, 452, 62, 23);
/// `Done` button (`BLDONE_U`, 54×23).
pub const DONE_BUTTON: PixelRect = PixelRect::new(447, 452, 54, 23);
/// `Help` button (`BLDHLP_U`, 26×23).
pub const HELP_BUTTON: PixelRect = PixelRect::new(420, 452, 26, 23);
/// Description button (`BLDDES_U`, 17×17).
pub const DESCRIPTION_BUTTON: PixelRect = PixelRect::new(292, 264, 17, 17);
/// "Buy Units"/"Upgrades" toggle (`CRGTOG_U`, 81×32).
pub const TOGGLE_BUTTON: PixelRect = PixelRect::new(542, 446, 81, 32);
/// "Available" list scroll up (`BLDUP__U`, 18×17).
pub const LIST_UP: PixelRect = PixelRect::new(471, 387, 18, 17);
/// "Available" list scroll down (`BLDDWN_U`).
pub const LIST_DOWN: PixelRect = PixelRect::new(491, 387, 18, 17);
/// "Purchased" list scroll up (`BLDUP__U`).
pub const PURCHASE_UP: PixelRect = PixelRect::new(327, 240, 18, 17);
/// "Purchased" list scroll down (`BLDDWN_U`).
pub const PURCHASE_DOWN: PixelRect = PixelRect::new(348, 240, 18, 17);
/// Row icon size (`ReportStats_DrawListItemIcon`, 32×32).
pub const ICON_BOX: i32 = 32;

/// `CargoMenu::unit_types1` (`cargomenu.cpp:176`) — the buy list, the order of
/// the list rows.
pub const PURCHASE_UNITS: [UnitType; 15] = [
    UnitType::Constructor,
    UnitType::Engineer,
    UnitType::Surveyor,
    UnitType::Scout,
    UnitType::Scanner,
    UnitType::Tank,
    UnitType::AssaultGun,
    UnitType::RocketLauncher,
    UnitType::MissileCrawler,
    UnitType::MineLayer,
    UnitType::RepairUnit,
    UnitType::SupplyTruck,
    UnitType::FuelTruck,
    UnitType::MobileAntiAir,
    UnitType::GoldTruck,
];

/// `Cargo_GetRawConsumptionRate(LANDPLT, 1)` (`cargo.cpp:168`).
pub const LANDPLT_RAW_CONSUMPTION: u32 = 3;
/// Upper bound of the displayed cost (`UPGRADECONTROL_UPGRADE_COST_LIMIT`).
pub const UPGRADE_COST_LIMIT: i32 = 800;

// ---------------------------------------------------------------------------
// Screen state
// ---------------------------------------------------------------------------

/// Type list mode (the `CRGTOG` toggle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CargoMode {
    /// Buy list — `CargoMenu::unit_types1`.
    Buy,
    /// Full upgrade list (`AbstractUpgradeMenu::PopulateTeamUnitsList`).
    Upgrade,
}

/// Which list receives the arrows/PageUp/PageDown (`active_selector`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveList {
    /// "Available" (types).
    Types,
    /// "Purchased" (bought plus the free loadout).
    Loadout,
}

/// Screen action after a click/key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CargoAction {
    /// The screen stays open.
    None,
    /// `Cancel`/`Esc` — cancel the start.
    Cancel,
    /// `Done`/`Enter` — commit and continue.
    Done,
    /// `Help`/`?` — open the `CARGO_SETUP` window (`HelpMenu_Menu`).
    Help,
}

/// Icon (pips) group of a statistics row — a port of `UnitStats_DrawIcons`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatIcon {
    /// `I_*` resource (simple image) used to draw the "filled" pips.
    pub resource: &'static str,
    /// "Empty" pips resource (`I_*E`); for all rows except `Cost` — the same.
    pub empty_resource: &'static str,
    /// `current` in `UnitStats_DrawIcons` — how many pips are drawn with `resource`.
    pub current: i32,
    /// `original` — the total; `original - current` is drawn with
    /// `empty_resource` after the red line (the upgrade delta).
    pub original: i32,
}

impl StatIcon {
    /// A pair of identical icons (`UnitStats_DrawIcons(id, id, ...)`).
    pub const fn same(resource: &'static str, current: i32, original: i32) -> Self {
        Self {
            resource,
            empty_resource: resource,
            current,
            original,
        }
    }

    /// How many pips the group will draw (`max(0, current) + max(0, delta)`).
    pub fn count(&self) -> usize {
        self.current.max(0) as usize + (self.original - self.current).max(0) as usize
    }
}

/// A statistics table row — a port of `UnitStats_DrawText` + `UnitStats_DrawIcons`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatRow {
    /// Row `y` (the same 19 px step as the upgrades column).
    pub y: i32,
    /// Label from `language.json` (`_(98a8)` → `Attack`, …).
    pub label: &'static str,
    /// The number (`ReportStats_DrawNumber`); `None` — the row needs no number
    /// (`_(9e61)`: `resource_count == 0`).
    pub value: Option<i32>,
    /// Icon groups after the number; shifted by `STAT_ICON_X` and further.
    pub icons: Vec<StatIcon>,
    /// Red line under the row (`draw_line(2,18 — 248,18)`); not for `Cost`.
    pub separator: bool,
}

impl StatRow {
    /// How many pips are in the row (for QA/tests).
    pub fn icon_count(&self) -> usize {
        self.icons.iter().map(StatIcon::count).sum()
    }
}

/// Mobilization screen state of one team.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mobilization {
    /// Whose mobilization.
    pub team: TeamId,
    /// Team clan (values and prices).
    pub clan: TeamClan,
    /// Credits at entry (`CargoMenu::start_gold`).
    pub credits_start: u32,
    /// Remaining credits (`CargoMenu::team_gold`).
    pub credits: u32,
    /// Free mission loadout (`SC_L0001`), cannot be deleted/reduced.
    pub free: Vec<TeamSupply>,
    /// Purchased units (in purchase order).
    pub bought: Vec<TeamSupply>,
    /// Type list mode.
    pub mode: CargoMode,
    /// Types in the "Available" list (`Buy` mode — 15).
    pub types: Vec<UnitType>,
    /// Selected row of the type list (`page_max_index`).
    pub type_selected: usize,
    /// First visible row of the type list (`page_min_index`).
    pub type_page: usize,
    /// Selected "Purchased" row (0..free+bought).
    pub loadout_selected: usize,
    /// First visible "Purchased" row.
    pub loadout_page: usize,
    /// Which list is active for the arrows.
    pub active: ActiveList,
    /// The type whose portrait/statistics/upgrades are shown (`unit_type`).
    pub info: Option<UnitType>,
    /// Base values at the moment of opening (`unitvalues_base`).
    pub base: [UnitValues; UNIT_END as usize],
    /// Editable values (`unitvalues_actual`).
    pub actual: [UnitValues; UNIT_END as usize],
    /// Upgrade rows of the selected type: `(ATTRIB_*, uly)`.
    pub controls: Vec<(u8, i32)>,
    /// Domain filters (`button_*_rest_state`): ground, air, sea, building, combat.
    pub filters: [bool; 5],
    /// Show the description (`button_description_rest_state`); there is no text in the data.
    pub description: bool,
    /// Status line.
    pub status: String,
}

impl Mobilization {
    // -----------------------------------------------------------------------
    // Lists
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Selection and loading
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Upgrades
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Commit (CommitUpgradeChanges + CommitUpgradeChanges override)
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Input
    // -----------------------------------------------------------------------
}

/// Cargo bar material (`Select`: `SetMaterialBar(vbar)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CargoBarKind {
    /// `VERTRAW`.
    Raw,
    /// `VERTFUEL`.
    Fuel,
    /// `VERTGOLD`.
    Gold,
}

// ---------------------------------------------------------------------------
// Formulas (checked against the C++ vectors, tools/cargo_vectors)
// ---------------------------------------------------------------------------

/// Unit price — `CargoMenu::BuyUnit`: `Cargo_GetRawConsumptionRate(LANDPLT, 1)`
/// (3) × `ATTRIB_TURNS` of the **current** values.
pub fn unit_price(values: &[UnitValues; UNIT_END as usize], unit: UnitType) -> u32 {
    let turns = values[unit as usize].get_attribute(ATTRIB_TURNS).max(0) as u32;

    LANDPLT_RAW_CONSUMPTION * turns
}

/// Type list row price (`PurchaseTypeSelector::Draw`, the `if` parentheses).
pub fn list_price(values: &[UnitValues; UNIT_END as usize], unit: UnitType) -> u32 {
    let turns = values[unit as usize].get_attribute(ATTRIB_TURNS).max(0) as u32;
    let rate = if !unit.is_mobile() {
        cargo_raw_consumption_rate(UnitType::Constructor, 1) as u32
    } else if unit == UnitType::Infiltrator || unit == UnitType::Infantry {
        cargo_raw_consumption_rate(UnitType::TrainingHall, 1) as u32
    } else {
        LANDPLT_RAW_CONSUMPTION
    };

    rate * turns
}

/// Cargo capacity in blocks of 5 (`CargoMenu::Select`): `storage / 5`, for
/// `GOLDTRCK` — 0.
pub fn cargo_capacity(values: &[UnitValues; UNIT_END as usize], unit: UnitType) -> i32 {
    if unit == UnitType::GoldTruck {
        return 0;
    }
    values[unit as usize].get_attribute(ATTRIB_STORAGE) / 5
}

/// Buy price for the original (non-upgraded) values — a wrapper for tests and
/// `CargoMenu` without state.
pub fn unit_cost(unit: UnitType, clan: TeamClan) -> u32 {
    unit_price(&team_base_values(clan), unit)
}

/// Displayed type name — User-Friendly Name (`ResourceManager_GetUnit(...).GetSingularName()`).
pub fn unit_label(unit: UnitType) -> &'static str {
    crate::buildmenu::unit_name(unit)
}

/// `ATTRIB_*` attribute name (for the status).
pub fn attribute_name(attribute: u8) -> &'static str {
    match attribute {
        ATTRIB_ATTACK => "attack",
        ATTRIB_ROUNDS => "rounds",
        ATTRIB_RANGE => "range",
        ATTRIB_AMMO => "ammo",
        ATTRIB_ARMOR => "armor",
        ATTRIB_HITS => "hits",
        ATTRIB_SCAN => "scan",
        ATTRIB_SPEED => "speed",
        ATTRIB_TURNS => "turns",
        ATTRIB_STORAGE => "storage",
        _ => "attribute",
    }
}

/// Full upgrade list: `AbstractUpgradeMenu::PopulateTeamUnitsList` —
/// `IsUnitFiltered` over all 93 types and `IsBetterUnit` sorting.
pub fn upgrade_types(filters: &[bool; 5]) -> Vec<UnitType> {
    let mut types: Vec<UnitType> = (0..UNIT_END)
        .filter_map(|index| UnitType::try_from(index).ok())
        .filter(|unit| is_unit_filtered(*unit, filters))
        .collect();

    if types.len() > 1 {
        for i in 0..types.len() - 1 {
            for j in i + 1..types.len() {
                if is_better_unit(types[i], types[j]) {
                    types.swap(i, j);
                }
            }
        }
    }

    types
}

/// `AbstractUpgradeMenu::IsUnitFiltered` (`abstractupgrademenu.cpp:699`).
pub fn is_unit_filtered(unit: UnitType, filters: &[bool; 5]) -> bool {
    let flags = unit_type_flags(unit);

    if flags & unit_flags::UPGRADABLE == 0 || !is_buildable(unit) {
        return false;
    }

    // `MOBILE_*` bits include amphibians (see `Environment`).
    let class_matches = ((unit.is_ground() || unit.is_amphibious()) && filters[0])
        || (unit.is_air() && filters[1])
        || ((unit.is_sea() || unit.is_amphibious()) && filters[2])
        || (!unit.is_mobile() && filters[3]);
    if !class_matches {
        return false;
    }

    if filters[4] {
        // C++: `UnitsManager_TeamInfo[0].team_units->GetBaseUnitValues(...)`.
        unit.is_combat()
    } else {
        true
    }
}

/// Clan bonus row (for the hint on the mobilization screen).
pub fn clan_summary(clan: TeamClan) -> String {
    if clan == TeamClan::Random {
        return "Clan: random".to_string();
    }

    let mut bonuses = Vec::new();

    for unit in [
        UnitType::Scout,
        UnitType::Tank,
        UnitType::Scanner,
        UnitType::Constructor,
        UnitType::Engineer,
    ] {
        let attack = max_core::unit_values::clan_tradeoff(clan, unit, ATTRIB_ATTACK);
        let speed = max_core::unit_values::clan_tradeoff(clan, unit, ATTRIB_SPEED);
        let turns = max_core::unit_values::clan_tradeoff(clan, unit, ATTRIB_TURNS);

        if attack != 0 {
            bonuses.push(format!("{} {:+} atk", unit_label(unit), attack));
        }
        if speed != 0 {
            bonuses.push(format!("{} {:+} spd", unit_label(unit), speed));
        }
        if turns != 0 {
            bonuses.push(format!("{} {:+} turns", unit_label(unit), turns));
        }
    }

    if bonuses.is_empty() {
        format!("Clan: {}", crate::setup::clan_name(clan))
    } else {
        format!(
            "Clan {}: {}",
            crate::setup::clan_name(clan),
            bonuses.join(", ")
        )
    }
}

// ---------------------------------------------------------------------------
// Screen resources
// ---------------------------------------------------------------------------

/// `UnitStats_DrawStats` row icons: attack/shots/range/ammo,
/// cargo, consumption, armor/hits/scan/speed and the `Cost` pips. Both empty
/// variants are here because the `Cost` pair depends on the screen:
/// `I_GOLD`/`I_GOLDE` in `CargoMenu`, `I_RAW`/`I_RAWE` in the `BuildMenu` and the
/// unit statistics window (`UnitStats_DrawStats(..., icon_full, icon_empty)`).
pub const STAT_ICONS: [&str; 15] = [
    "I_HRDATK", "I_SHOTS", "I_RANGE", "I_AMMO", "I_RAW", "I_RAWE", "I_FUEL", "I_GOLD", "I_GOLDE",
    "I_POWER", "I_LIFE", "I_ARMOR", "I_HITS", "I_SCAN", "I_SPEED",
];

/// `Unit::GetIcon()` — `I_*` resources from `SC_UNITS` (units.json), in [`UnitType`]
/// order; types without an icon (`INVALID_ID`) are skipped.
pub const UNIT_ICONS: [(UnitType, &str); 71] = [
    (UnitType::GoldRefinery, "I_TRANSP"),
    (UnitType::PowerStation, "I_POWSTN"),
    (UnitType::PowerGenerator, "I_POWGEN"),
    (UnitType::Barracks, "I_BARRCK"),
    (UnitType::MonopoleMine, "I_SHIELD"),
    (UnitType::Radar, "I_RADAR"),
    (UnitType::MaterialStorage, "I_SMSTOR"),
    (UnitType::FuelStorage, "I_SMFUEL"),
    (UnitType::GoldVault, "I_SMVLT"),
    (UnitType::Depot, "I_DEPOT"),
    (UnitType::Hangar, "I_HANGAR"),
    (UnitType::Dock, "I_DOCK"),
    (UnitType::Connector, "I_CONNEC"),
    (UnitType::Road, "I_ROAD"),
    (UnitType::LandingPad, "I_LANDPD"),
    (UnitType::Shipyard, "I_SHIPYD"),
    (UnitType::LightVehiclePlant, "I_LGHTPL"),
    (UnitType::HeavyVehiclePlant, "I_HVYPLT"),
    (UnitType::SupportPlant, "I_LIFESP"),
    (UnitType::AirUnitsPlant, "I_AIRPLT"),
    (UnitType::Habitat, "I_HABITA"),
    (UnitType::ResearchCentre, "I_RESEAR"),
    (UnitType::EcoSphere, "I_GREENH"),
    (UnitType::RecreationCenter, "I_RECCTR"),
    (UnitType::TrainingHall, "I_TRNHLL"),
    (UnitType::WaterPlatform, "I_WATER"),
    (UnitType::GunTurret, "I_GUNTUR"),
    (UnitType::AntiAir, "I_FXAA"),
    (UnitType::Artillery, "I_ARTYTR"),
    (UnitType::MissileLauncher, "I_FXROCK"),
    (UnitType::ConcreteBlock, "I_BLOCK"),
    (UnitType::Bridge, "I_BRIDGE"),
    (UnitType::MiningStation, "I_MINING"),
    (UnitType::LandMine, "I_LANDMN"),
    (UnitType::SeaMine, "I_SEAMIN"),
    (UnitType::MasterBuilder, "I_MASTER"),
    (UnitType::Constructor, "I_CONTRC"),
    (UnitType::Scout, "I_SCOUT"),
    (UnitType::Tank, "I_TANK"),
    (UnitType::AssaultGun, "I_ARTY"),
    (UnitType::RocketLauncher, "I_ROCKET"),
    (UnitType::MissileCrawler, "I_MISSIL"),
    (UnitType::MobileAntiAir, "I_AA"),
    (UnitType::MineLayer, "I_MNELAY"),
    (UnitType::Surveyor, "I_SURVEY"),
    (UnitType::Scanner, "I_SCANNR"),
    (UnitType::SupplyTruck, "I_SPLYTR"),
    (UnitType::GoldTruck, "I_GOLDTR"),
    (UnitType::Engineer, "I_ENGINR"),
    (UnitType::Bulldozer, "I_BULLDZ"),
    (UnitType::RepairUnit, "I_REPAIR"),
    (UnitType::FuelTruck, "I_FUELTR"),
    (UnitType::ArmouredPersonnelCarrier, "I_COLNST"),
    (UnitType::Infiltrator, "I_COMMAN"),
    (UnitType::Infantry, "I_INFANT"),
    (UnitType::Escort, "I_ESCORT"),
    (UnitType::Corvette, "I_CORVET"),
    (UnitType::Gunboat, "I_GUNBT"),
    (UnitType::Submarine, "I_SUB"),
    (UnitType::SeaTransport, "I_SEATRN"),
    (UnitType::MissileCruiser, "I_MSLCR"),
    (UnitType::SeaMineLayer, "I_SEAMNL"),
    (UnitType::CargoShip, "I_CARGOS"),
    (UnitType::Fighter, "I_FIGHTR"),
    (UnitType::Bomber, "I_BOMBER"),
    (UnitType::AirTransport, "I_AIRTRN"),
    (UnitType::Awac, "I_AWAC"),
    (UnitType::Juggernaut, "I_JUGGER"),
    (UnitType::AlienTank, "I_ALNTAN"),
    (UnitType::AlienAssaultGun, "I_ALNASG"),
    (UnitType::AlienPlane, "I_ALNPLA"),
];

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

impl Mobilization {}

// ---------------------------------------------------------------------------
// Drawing helpers
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "mobilize_tests.rs"]
mod tests;
