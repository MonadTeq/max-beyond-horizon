//! `BuildMenu` — the unit/building order screen (P2).
//!
//! # Oracle
//!
//! * `buildmenu.cpp` — two modes of one screen: `FactoryBuildMenu`
//!   (`FACBUILD` background, factory queue) and `MobileBuildMenu` (`CONBUILD` background,
//!   the builder places one building); the list and button coordinates — from the
//!   C++ constructors (`buildmenu.cpp:821-1045`);
//! * `unittypeselector.cpp` — the list: 32 px row, `max_item_count =
//!   (lry - uly) / 32` rows, scrolling `page_min_index`/`page_max_index`;
//! * `Builder_GetBuildableUnits` — the list composition (`max_core::production::BUILDABLE`);
//! * `BuildMenu_GetTurnsToBuild`/`BuildMenu_GetMaxPossibleBuildRate` — the "turns" and
//!   "price" numbers (port in `max_core::production`).
//!
//! # Layout (640×480, frame pixels)
//!
//! | Element | C++ | Rectangle |
//! |---|---|---|
//! | available list | `window_info` 483,60–598,429 | 483,60 115×369 (11 rows) |
//! | factory queue | `cargo_selector` 337,60–453,280 | 337,60 116×220 (6 rows) |
//! | list arrows | `BLDUP__U/BLDDWN_U` 471,441/491,441 | 18×17 |
//! | queue arrows | 327,293/347,293 | 18×17 |
//! | `Build` (to queue) | 548,441 | 78×23 |
//! | `Delete` | 412,293 | 53×23 |
//! | `Repeat` | 447,322 | 17×17 |
//! | 1×/2×/4× speeds | `BLDBLD_U`/`BLD2X_U`/`BLD4X_U` | mobile 292,345/369/394; factory 292,371/396/421 |
//! | `Done` | 397,452 | 54×23 |
//! | `Cancel` | 307,452 | 62×23 |
//! | description | `BLDDES_U` 292,264 | 17×17 |
//!
//! # Input (like C++)
//!
//! * `Done`/Enter (`GNW_KB_KEY_KP_ENTER` → `Build()`) — commit the order;
//! * `Cancel`/Esc — close without an order;
//! * `Build` (factory) — `AddSelection`, `Delete` — `RemoveSelection`;
//! * list rows — selection (`UnitSelectEvent`);
//! * mouse wheel — scroll the active list by one row per notch (the C++ arrows'
//!   row scroll; the Klei oracle has no wheel path yet);
//! * `1`/`2`/`3` — 1×/2×/4× speeds (`1101..1103`).
//!
//! The order goes **the same way** as in the network: `Command::Order` with `PayloadP4`
//! (`docs/architecture/client/protocol.md` §8: `repeat_build`, `build_time`,
//! `build_rate`, `build_count × unit_type`) — locally applied by
//! `apply_command`, in the network sent as packet 08.
//!
//! # Icons and portrait
//!
//! * list/queue rows — `I_*` icons (`ReportStats_DrawListItemIcon`):
//!   buildings 1:4 (`divisor = 2`), turret types — the second frame with an offset
//!   `angle_offsets[2] >> divisor`, recoloring of team slots; the name from x=+35,
//!   turns on the right (`0xA2`/`COLOR_RED`), selection — white corners
//!   `GameManager_DrawUnitSelector`. Drawn by the same `mobilize::draw_icon` as
//!   the `CargoMenu` lists (`I_*` from `CargoMenuAssets`).
//! * portrait — big image `P_*` 300×240 at (11,13) (`AbstractBuildMenu::Draw`,
//!   `buildmenu.cpp:509-529`), window palette, for the selected row (for a factory —
//!   the active selector: list or queue). The `P_*` cache —
//!   `CargoMenuAssets::portrait`.
//! * characteristics — UnitStats_DrawStats in stats_background
//!   (11,293,250,174) with `I_*` icons and a `Cost` row in **raw materials**
//!   (`I_RAW`/`I_RAWE`, `buildmenu.cpp:536`): the same
//!   `mobilize::{stats_rows_for, draw_stats}` as in `CargoMenu`, but the latter
//!   passes `I_GOLD`/`I_GOLDE` because the purchase `Cost` is paid in credits;
//!   base/current team values (clan modifiers and upgrades are already inside).
//! * `Turns`/`Cost` — `UnitInfo::GetTurnsToBuild` (`turns_and_consumption`):
//!   for 2×/4× this is not a "rate per turn" but the total amount taking into account the fall
//!   of speed when the storage is short; 1× — `turns` and `turns * rate1`. For a Training
//!   Hall 2×/4× are off, for a mobile builder hidden if `max_rate`
//!   is less.
//!
//! # Deliberate simplifications
//!
//! * the `Help` hint (`BLDHLP_U`) is not ported; the engineer's `Path` button
//!   (`BLDPTH_U`, 63×23 at (347,427)) **is ported** (B3): `Build()` with
//!   a forced 1×1 site selection (`buildmenu.cpp:343-346`, `:921`);
//! * the button sounds of `BuildMenu` itself are not played (in C++ the buttons have
//!   `SetSfx`; the common UI sound layer — `sfx.rs`, see §33).

use max_assets::image::{BigImage, SimpleImage};
use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::universe::StateRef;
// Explicit import of the classification extension type (`UnitTypeClassify` — sealed in
// max_core); no glob re-exports (phase 5.2).
use max_core::input::{
    Command, OrderPayload, Packet08Order, PayloadP1, PayloadP2, PayloadP3, PayloadP4,
};
use max_core::production::{
    buildable_units, can_build, cost_per_turn, is_factory, max_possible_build_rate, BuildError,
};
use max_core::team::TeamId;
use max_core::unit::UnitId;
use max_core::UnitTypeClassify;
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::text::{draw_text_gnw, draw_text_gnw_centered, GnwFontId};

use crate::local::SessionChannel;
use crate::menu::MenuButtonPair;
use crate::mobilize::{center_y, draw_icon, draw_text_right, team_lut};
use crate::panels::UiPalette;
use crate::Assets;

// The `buildmenu` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::buildmenu::*` paths are unchanged.
mod assets;
mod draw;
mod queue;
mod session;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::assets::BuildMenuAssets;

/// Screen logical width (the original window).
pub const SCREEN_WIDTH: i32 = 640;
/// Screen logical height (the original window).
pub const SCREEN_HEIGHT: i32 = 480;

/// Available list (`buildmenu.cpp:1008`): 483,60 — 598,429.
pub const LIST_AREA: PixelRect = PixelRect::new(483, 60, 115, 369);
/// List row height (`unittypeselector.cpp:64`, `* 32`).
pub const LIST_ROW: i32 = 32;
/// How many rows in the list: `(429 - 60) / 32`.
pub const LIST_ROWS: usize = 11;

/// Factory queue (`buildmenu.cpp:1020`): 337,60 — 453,280.
pub const QUEUE_AREA: PixelRect = PixelRect::new(337, 60, 116, 220);
/// How many rows in the queue: `(280 - 60) / 32`.
pub const QUEUE_ROWS: usize = 6;

/// List up arrow (`BLDUP__U`, 18×17).
pub const LIST_UP: PixelRect = PixelRect::new(471, 441, 18, 17);
/// List down arrow (`BLDDWN_U`).
pub const LIST_DOWN: PixelRect = PixelRect::new(491, 441, 18, 17);
/// Queue up arrow.
pub const QUEUE_UP: PixelRect = PixelRect::new(327, 293, 18, 17);
/// Queue down arrow.
pub const QUEUE_DOWN: PixelRect = PixelRect::new(347, 293, 18, 17);
/// Factory queue `Delete` (`BLDDEL_U`, 53×23).
pub const QUEUE_DELETE: PixelRect = PixelRect::new(412, 293, 53, 23);
/// Factory `Repeat` (`BLDREP_U`, 17×17).
pub const QUEUE_REPEAT: PixelRect = PixelRect::new(447, 322, 17, 17);
/// Factory `Build` (add to the queue) (`BLDBLD_U`, 78×23).
pub const FACTORY_ADD: PixelRect = PixelRect::new(548, 441, 78, 23);
/// `Done` (`BLDONE_U`, 54×23).
pub const DONE: PixelRect = PixelRect::new(397, 452, 54, 23);
/// `Cancel` (`BLDCAN_U`, 62×23).
pub const CANCEL: PixelRect = PixelRect::new(307, 452, 62, 23);
/// Description button (`BLDDES_U`, 17×17).
pub const DESCRIPTION: PixelRect = PixelRect::new(292, 264, 17, 17);
/// `Path` button (`BLDPTH_U/D`, 63×23) — only for `ENGINEER`
/// (`buildmenu.cpp:836-839`): "place the 1×1 site manually"
/// (`event_click_path_build` → `Build()` with `ORDER_STATE_SELECT_SITE`).
pub const PATH_BUILD: PixelRect = PixelRect::new(347, 427, 63, 23);
/// 1×/2×/4× speeds of the mobile menu.
pub const MOBILE_RATES: [PixelRect; 3] = [
    PixelRect::new(292, 345, 78, 23),
    PixelRect::new(292, 369, 78, 23),
    PixelRect::new(292, 394, 78, 23),
];
/// 1×/2×/4× speeds of the factory menu.
pub const FACTORY_RATES: [PixelRect; 3] = [
    PixelRect::new(292, 371, 78, 23),
    PixelRect::new(292, 396, 78, 23),
    PixelRect::new(292, 421, 78, 23),
];
/// Menu title (`Text_TextBox(…, 327, 7, 158, 18, COLOR_GREEN, true)`).
pub const HEADER: PixelRect = PixelRect::new(327, 7, 158, 18);
/// The "Unit" label (`209,264,80,17`).
pub const UNIT_LABEL: PixelRect = PixelRect::new(209, 264, 80, 17);
/// Description text box of the build menu — `Text_TextBox(window.buffer,
/// window.width, description, 16, 17, 290, 230, GNW_TEXT_OUTLINE | 0xA2)`
/// (`buildmenu.cpp:541`).
///
/// A frame rectangle: the build menu window is the whole 640×480 frame, unlike
/// the `CargoMenu`, whose box is offset by the portrait window ([`crate::mobilize::DESCRIPTION`]).
pub const BUILD_DESCRIPTION: PixelRect = PixelRect::new(16, 17, 290, 230);

/// `BuildMenu` portrait window (`AbstractBuildMenu::Draw`,
/// `buildmenu.cpp:522-529`): `local_window.buffer = &window.buffer[11 + 640*13]`
/// — big image `P_*` 300×240 at (11,13), window palette (`CONBUILD`/`FACBUILD`),
/// **without** the 280×240 clipping, as in `CargoMenu` (it has its own portrait window).
pub const PORTRAIT: PixelRect = PixelRect::new(11, 13, 300, 240);

/// Center of the list row icon: `ReportStats_DrawListItem(..., ulx, uly)` draws
/// `ReportStats_DrawListItemIcon(..., ulx + 16, uly + 16)`.
pub const LIST_ICON: i32 = 16;
/// Text x of the row: `Text_TextBox(..., ulx + 35, uly, full - 35, 32, ...)`.
pub const LIST_TEXT_X: i32 = 35;
/// Right boundary of the turns numbers: `ReportStats_DrawNumber(buffer + 135, turns, 20)`
/// in the list buffer started at `LIST_AREA.ulx` (483 + 135 = 618).
pub const LIST_TURNS_RIGHT: i32 = 618;

/// Available speeds (1×/2×/4× buttons).
pub const BUILD_RATES: [u16; 3] = [1, 2, 4];

// ---------------------------------------------------------------------------
// BuildMenu resources
// ---------------------------------------------------------------------------

/// Displayed unit type name — User-Friendly Name (UFN).
///
/// The only source of UI strings for units and buildings: the list/queue of
/// [`BuildMenu`], `CargoMenu`, `AbstractUpgradeMenu`, `TransferMenu`, the portrait and
/// HUD hints, the log. Values — [`crate::unit_names::unit_user_friendly_name`]
/// (the `data/unit_names.json` table; the canon —
/// docs/unit-name-review.md, column «User-Friendly Name»).
///
/// C++: `ResourceManager_GetUnit(...).GetSingularName()`.
pub fn unit_name(unit_type: UnitType) -> &'static str {
    crate::unit_names::unit_user_friendly_name(unit_type)
}

// ---------------------------------------------------------------------------
// Order packet
// ---------------------------------------------------------------------------

/// `Command::Order` with `PayloadP4` — the same packet 08 that goes to the network.
///
/// The common path of `BuildMenu::Build` and build site confirmation
/// (`GameManager_PathBuild`): in both cases C++ ends with
/// `UnitInfo::BuildOrder` → `ORDER_BUILD`/`ORDER_STATE_INIT` with the cell in
/// `move_to`. `build_list` — the queue (for a mobile builder exactly one type,
/// for a factory — the whole queue), `build_time` is computed by the head
/// (`UnitInfo::GetTurnsToBuild`): the remaining work when the head is unchanged.
pub fn build_order_command(
    state: StateRef<'_>,
    unit_id: UnitId,
    site: Point,
    build_list: &[UnitType],
    repeat_build: bool,
    build_rate: u16,
) -> Option<Command> {
    let unit = state.unit(unit_id)?;
    let head = build_list.first().copied()?;
    // `UnitInfo::GetTurnsToBuild` (`unitinfo.cpp:3398-3403`): re-issuing the order
    // for the same queue head (a speed change) keeps the invested progress — the
    // remaining `build_time`, not the full `ATTRIB_TURNS`. Only `build_rate` (the
    // per-turn decrement, `game_manager.cpp:8080-8090`) changes.
    let turns = state.order_build_time(unit, head);
    let build_rate = build_rate.max(1);

    Some(Command::Order(Packet08Order {
        unit: unit_id,
        payload: OrderPayload::P4(PayloadP4 {
            p3: PayloadP3 {
                p2: PayloadP2 {
                    p1: PayloadP1 {
                        order: UnitOrder::Build,
                        state: UnitOrderState::Init,
                        prior_order: unit.orders,
                        prior_state: unit.state,
                        disabled_reaction_fire: unit.disabled_reaction_fire,
                    },
                    parent_unit: unit.parent_unit,
                    experience: unit.experience,
                },
                move_to: site,
                fire_on: Point::ZERO,
                enemy_unit: unit.enemy_unit,
                transfer_cargo: unit.transfer_cargo,
                stealth_dice_roll: unit.stealth_dice_roll,
            },
            repeat_build,
            build_time: turns.min(i32::from(u8::MAX)) as u8,
            build_rate,
            build_list: build_list.to_vec(),
        }),
    }))
}

// ---------------------------------------------------------------------------
// Screen state
// ---------------------------------------------------------------------------

/// What to do after a click/key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildMenuAction {
    /// The screen stays open.
    None,
    /// `Build()` — the order is confirmed (Enter/`Done`).
    Commit,
    /// `Esc`/`Cancel` — close without an order.
    Close,
    /// `Path` (`BLDPTH_U`, 1106) — `Build()` with a forced site selection:
    /// `MobileBuildMenu::Build` (`buildmenu.cpp:921`) sets `SELECT_SITE` also for
    /// the engineer's 1×1 build (`event_click_path_build`).
    PathBuild,
}

/// State of the open `BuildMenu` for one unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildMenu {
    /// Unit team.
    pub team: TeamId,
    /// Builder unit.
    pub unit: UnitId,
    /// Builder type.
    pub builder_type: UnitType,
    /// Stationary factory (otherwise a mobile builder).
    pub factory: bool,
    /// Types available to build (`Builder_GetBuildableUnits`).
    pub unit_types: &'static [UnitType],
    /// Order queue (for a mobile builder — at most one element).
    pub queue: Vec<UnitType>,
    /// Selected row of the main list (`UnitTypeSelector::page_max_index`).
    pub selected: usize,
    /// First visible row of the main list (`page_min_index`).
    pub page_min: usize,
    /// Selected queue row (for `Delete`).
    pub queue_selected: usize,
    /// First visible queue row.
    pub queue_page: usize,
    /// The queue is active (a click on the queue) — for `Delete`.
    pub queue_active: bool,
    /// Build speed (`build_rate`).
    pub build_rate: u16,
    /// `Repeat` (factory only).
    pub repeat: bool,
    /// Show the description (`button_description_rest_state`).
    pub show_description: bool,
    /// Status line (`Build` errors).
    pub status: String,
}

impl BuildMenu {
    /// Opens the menu for a unit; `None` — the unit is not a builder.
    pub fn new(state: StateRef<'_>, unit_id: UnitId) -> Option<Self> {
        let unit = state.unit(unit_id)?;
        let unit_types = buildable_units(unit.unit_type);

        if unit_types.is_empty() {
            return None;
        }

        let factory = is_factory(unit.unit_type);
        let queue = if factory {
            unit.build_list.clone()
        } else {
            Vec::new()
        };

        let mut menu = Self {
            team: unit.team,
            unit: unit_id,
            builder_type: unit.unit_type,
            factory,
            unit_types,
            queue,
            selected: 0,
            page_min: 0,
            queue_selected: 0,
            queue_page: 0,
            queue_active: false,
            build_rate: unit.build_rate.max(1),
            repeat: unit.repeat_build,
            // `button_description_rest_state` is a static initialised `{true}`
            // (`abstractmenu.hpp:30`), shared by every menu: the description is
            // drawn over the portrait by default.
            show_description: true,
            status: String::new(),
        };

        // `AbstractBuildMenu::Draw` clamps `build_rate` by
        // `BuildMenu_GetMaxPossibleBuildRate`; for a Training Hall the speed is 1×.
        menu.build_rate = menu.build_rate.min(menu.max_rate(state).max(1));

        Some(menu)
    }

    /// Type in the selected list row.
    pub fn selected_type(&self) -> Option<UnitType> {
        self.unit_types.get(self.selected).copied()
    }

    /// Type in the selected queue row.
    pub fn queue_type(&self) -> Option<UnitType> {
        self.queue.get(self.queue_selected).copied()
    }

    /// Type of the active selector — `selector->GetLast()` in C++
    /// (`AbstractBuildMenu::Select`/`FactoryBuildMenu::Select`): for a factory it is
    /// either the selected list row or the selected queue row (if the
    /// queue is active). The portrait, characteristics and the `Turns`/`Cost`
    /// `Turns`/`Cost`.
    pub fn active_type(&self) -> Option<UnitType> {
        if self.queue_active {
            self.queue_type()
        } else {
            self.selected_type()
        }
    }

    /// How many list rows are visible.
    pub const fn rows(&self) -> usize {
        LIST_ROWS
    }

    /// First visible list row.
    pub const fn first_row(&self) -> usize {
        self.page_min
    }

    /// Turns for the selected type (the number in the list).
    pub fn turns_for(&self, state: StateRef<'_>, unit_type: UnitType) -> i32 {
        state.turns_to_build(self.team, unit_type).max(0)
    }

    /// Maximum speed for the queue head (or the selected type).
    pub fn max_rate(&self, state: StateRef<'_>) -> u16 {
        let Some(unit) = state.unit(self.unit) else {
            return 1;
        };

        // C++ `AbstractBuildMenu::Draw`: for a Training Hall the 2×/4× buttons
        // are unconditionally off (`unit->GetUnitType() == TRAINHAL`), so the
        // speed is limited to 1×, although `BuildMenu_GetMaxPossibleBuildRate`
        // would formally return 4.
        if unit.unit_type == UnitType::TrainingHall {
            return 1;
        }

        let head = self.active_type().unwrap_or(unit.unit_type);
        // `AbstractBuildMenu::Draw` (`buildmenu.cpp:545-554`) caps the speed by the
        // same virtual `GetTurnsToBuild` as the `Turns` column: for a factory that is
        // `unit->build_time` while the queue head is unchanged
        // (`FactoryBuildMenu::GetTurnsToBuild`, `buildmenu.cpp:1158-1169`), so the
        // ×2/×4 buttons reflect the remaining work, not the original total.
        let turns = state.order_build_time(unit, head);
        let storage = if self.factory {
            i32::from(i16::MAX)
        } else {
            i32::from(unit.storage)
        };

        max_possible_build_rate(unit.unit_type, turns, storage).max(1) as u16
    }

    /// Turns and the **total** cost for the speed `rate` — C++
    /// `UnitInfo::GetTurnsToBuild(unit_type, rate, &turns)`
    /// (`unitinfo.cpp:3393`) and `AbstractBuildMenu::Draw` (`buildmenu.cpp:545-660`).
    ///
    /// `unit_type` — the active row (`selector->GetLast()`): the list for a mobile
    /// builder, the active list/queue for a factory.
    ///
    /// For 1× C++ prints `GetTurnsToBuild(unit_type)` and
    /// `turns * Cargo_GetRawConsumptionRate(builder, 1)`; for 2×/4× — the result of
    /// [`turns_and_consumption`]: on each turn the speed is limited by
    /// `BuildMenu_GetMaxPossibleBuildRate` by the remainder and the storage, so the price is
    /// not a "rate per turn" but the sum of all turns (and the turns may not divide by the
    /// speed). `ATTRIB_TURNS` already includes the clan modifiers and
    /// research (`current_unit_values`).
    pub fn rate_numbers(&self, state: StateRef<'_>, rate: u16) -> (i32, i32) {
        let Some(unit) = state.unit(self.unit) else {
            return (0, 0);
        };
        // `Draw(selector->GetLast())`: the active row, not necessarily the head
        // of the factory queue.
        let Some(unit_type) = self.active_type() else {
            return (0, 0);
        };

        state.turns_and_consumption(unit, unit_type, i32::from(rate.max(1)))
    }

    /// Click on the screen — the same buttons as in C++.
    ///
    /// A click on the **already selected** row activates it
    /// (`UnitTypeSelector::ProcessKeys`, `unittypeselector.cpp:176-184`): the
    /// second `Select(1)` fires `Build()`. For a factory that is `AddSelection`
    /// on the available list and `RemoveSelection` on the queue
    /// (`FactoryBuildMenu::Select`, `buildmenu.cpp:1208-1238`), for a mobile
    /// builder `Build()` (`AbstractBuildMenu::Select`, `:489-507`).
    pub fn click(&mut self, state: StateRef<'_>, x: i32, y: i32) -> BuildMenuAction {
        // List rows — first: they overlap the background but not the buttons.
        if LIST_AREA.contains(x, y) {
            let row = ((y - LIST_AREA.uly) / LIST_ROW) as usize;
            let index = self.page_min + row;

            if index < self.unit_types.len() {
                if index != self.selected {
                    self.select(index);
                } else if self.factory {
                    // `active_selector = selector` + `AddSelection` (`:1211-1216`).
                    self.select(index);
                    self.add_to_queue();
                } else {
                    // `AbstractBuildMenu::Select(mode = 1)` → `Build()`.
                    return BuildMenuAction::Commit;
                }
            }

            return BuildMenuAction::None;
        }

        if self.factory && QUEUE_AREA.contains(x, y) {
            let row = ((y - QUEUE_AREA.uly) / LIST_ROW) as usize;
            let index = self.queue_page + row;

            if index < self.queue.len() {
                if index != self.queue_selected {
                    self.select_queue(index);
                } else {
                    // `cargo_selector` + `RemoveSelection` (`:1223-1229`).
                    self.select_queue(index);
                    self.remove_from_queue();
                }
            }

            return BuildMenuAction::None;
        }

        let rates = if self.factory {
            FACTORY_RATES
        } else {
            MOBILE_RATES
        };

        for (rate, rect) in BUILD_RATES.iter().zip(rates) {
            if rect.contains(x, y) {
                self.set_rate(state, *rate);
                return BuildMenuAction::None;
            }
        }

        if LIST_UP.contains(x, y) {
            self.page_list(false);
            return BuildMenuAction::None;
        }

        if LIST_DOWN.contains(x, y) {
            self.page_list(true);
            return BuildMenuAction::None;
        }

        if self.factory && QUEUE_UP.contains(x, y) {
            self.page_queue(false);
            return BuildMenuAction::None;
        }

        if self.factory && QUEUE_DOWN.contains(x, y) {
            self.page_queue(true);
            return BuildMenuAction::None;
        }

        if self.factory && FACTORY_ADD.contains(x, y) {
            self.add_to_queue();
            return BuildMenuAction::None;
        }

        if self.factory && QUEUE_DELETE.contains(x, y) {
            self.remove_from_queue();
            return BuildMenuAction::None;
        }

        if self.factory && QUEUE_REPEAT.contains(x, y) {
            self.toggle_repeat();
            return BuildMenuAction::None;
        }

        if DESCRIPTION.contains(x, y) {
            self.show_description = !self.show_description;
            return BuildMenuAction::None;
        }

        // `Path` — only for the engineer (`buildmenu.cpp:836-839`).
        if self.builder_type == UnitType::Engineer && PATH_BUILD.contains(x, y) {
            return BuildMenuAction::PathBuild;
        }

        if DONE.contains(x, y) {
            return BuildMenuAction::Commit;
        }

        if CANCEL.contains(x, y) {
            return BuildMenuAction::Close;
        }

        BuildMenuAction::None
    }

    /// C++ keys (`1/2/3`, Enter `Build()`, Esc `Cancel`).
    pub fn key(&mut self, state: StateRef<'_>, key: crate::ui::Key) -> BuildMenuAction {
        use crate::ui::Key;

        match key {
            Key::Enter => BuildMenuAction::Commit,
            Key::Escape => BuildMenuAction::Close,
            Key::Up => {
                if self.queue_active {
                    self.page_queue(false);
                } else {
                    self.page_list(false);
                }
                BuildMenuAction::None
            }
            Key::Down => {
                if self.queue_active {
                    self.page_queue(true);
                } else {
                    self.page_list(true);
                }
                BuildMenuAction::None
            }
            Key::Tab => {
                self.queue_active = self.factory && !self.queue_active;
                BuildMenuAction::None
            }
            Key::Char('1') => {
                self.set_rate(state, 1);
                BuildMenuAction::None
            }
            Key::Char('2') => {
                self.set_rate(state, 2);
                BuildMenuAction::None
            }
            Key::Char('4') => {
                self.set_rate(state, 4);
                BuildMenuAction::None
            }
            Key::Char('d' | 'D') if self.factory => {
                self.remove_from_queue();
                BuildMenuAction::None
            }
            Key::Char('b' | 'B') if self.factory => {
                self.add_to_queue();
                BuildMenuAction::None
            }
            Key::Char('r' | 'R') => {
                self.toggle_repeat();
                BuildMenuAction::None
            }
            Key::Backspace
            | Key::Left
            | Key::Right
            | Key::PageUp
            | Key::PageDown
            | Key::Alt(_)
            | Key::Other
            | Key::F1
            | Key::Char(_) => BuildMenuAction::None,
        }
    }

    /// Order command — `Command::Order` with `PayloadP4` (as in the network).
    ///
    /// Returns `None` for an empty queue/no site (the text is in
    /// [`Self::status`]).
    pub fn command(&mut self, state: StateRef<'_>) -> Option<Command> {
        self.command_at(state, None)
    }

    /// The same, but with an explicit site cell (site selection mode, `PathBuild`).
    ///
    /// `site == None` — the fallback path of the AI/tests: the site is searched by
    /// [`find_build_site`] (C++ `TaskCreateBuilding::FindBuildSite`); for a
    /// mobile builder of **non-buildings** — its own cell
    /// (`UnitsManager_IssueBuildOrder`).
    pub fn command_at(&mut self, state: StateRef<'_>, site: Option<Point>) -> Option<Command> {
        let unit = state.unit(self.unit)?;
        // A factory builds from the queue; a mobile builder — exactly the selected type
        // (`MobileBuildMenu::Build`: `selector->GetLast()`).
        let head = if self.factory {
            self.queue.first().copied()
        } else {
            self.queue.first().copied().or_else(|| self.selected_type())
        };
        let Some(head) = head else {
            self.status = BuildError::EmptyQueue.message().to_string();
            return None;
        };

        if !can_build(unit.unit_type, head) {
            self.status = BuildError::NotBuildable.message().to_string();
            return None;
        }

        let site = if self.factory {
            unit.grid
        } else {
            match site {
                Some(site) => site,
                None if max_core::production::footprint(head) == 1 => unit.grid,
                None => match state.find_build_site(self.team, head, unit.grid) {
                    Some(site) => site,
                    None => {
                        self.status = BuildError::NoSite.message().to_string();
                        return None;
                    }
                },
            }
        };

        // `UnitsManager_IssueBuildOrder` (`units_manager.cpp:4998-5025`): the
        // placement check runs before the order. For a mobile builder of a
        // non-building (the engineer's 1x1 types) C++ probes the builder's own
        // cell with `Access_IsAccessible(..., SameClassBlocks)` after removing the
        // builder from the hash; a building probes the 2x2 footprint. An
        // inaccessible cell (a land building over raw water, a water platform over
        // land) is refused with the `Invalid square` status (`buildmenu.cpp:960-968`)
        // and no order is issued.
        if !self.factory && !state.is_site_accessible_ignoring(self.team, head, site, &[self.unit])
        {
            self.status = BuildError::NoSite.message().to_string();
            return None;
        }

        let build_rate = self.build_rate.max(1).min(self.max_rate(state).max(1));
        let build_list = if self.factory {
            self.queue.clone()
        } else {
            vec![head]
        };

        build_order_command(
            state,
            self.unit,
            site,
            &build_list,
            self.factory && self.repeat,
            build_rate,
        )
    }

    /// `MobileBuildMenu::Build` (`buildmenu.cpp:903-906`): at 1× speed a mobile
    /// builder must hold the **whole** construction cost in its own storage —
    /// `storage >= Cargo_GetRawConsumptionRate(builder, 1) * BuildMenu_GetTurnsToBuild`.
    ///
    /// C++ shows the `_(c529)` warning and issues no order, so `GameManager_TempTape`
    /// is never spawned: neither the ghost nor the site appears. The complex pool is
    /// not part of this gate (the oracle's site deploy has none; a shortage stops the
    /// work later).
    ///
    /// `build_rate` — the effective speed after
    /// `BuildMenu_GetMaxPossibleBuildRate` (see [`Self::site_selection_target`]).
    pub fn site_materials_error(
        &self,
        state: StateRef<'_>,
        unit_type: UnitType,
        build_rate: u16,
    ) -> Option<BuildError> {
        if self.factory || build_rate != 1 {
            return None;
        }

        let unit = state.unit(self.unit)?;
        let turns = state.turns_to_build(unit.team, unit_type).max(0);
        let cost = cost_per_turn(unit.unit_type, 1) * turns;

        (i32::from(unit.storage) < cost).then_some(BuildError::NotEnoughMaterials)
    }

    /// Whether the site selection mode is needed (`MobileBuildMenu::Build`, C++
    /// `(base_unit.GetFlags() & BUILDING) || event_click_path_build`).
    ///
    /// `force_path` — the `Path` button was pressed (1106): then the site is chosen also for
    /// the engineer's 1×1 build (`buildmenu.cpp:921-925`, `SMLTAPE`).
    ///
    /// Returns the queue head (what we build) and the build speed.
    pub fn site_selection_target(
        &self,
        state: StateRef<'_>,
        force_path: bool,
    ) -> Option<(UnitType, u16)> {
        if self.factory {
            return None;
        }

        let head = self
            .queue
            .first()
            .copied()
            .or_else(|| self.selected_type())?;

        if !can_build(self.builder_type, head) {
            return None;
        }

        if !head.is_quad() && !force_path {
            return None;
        }

        let build_rate = self.build_rate.max(1).min(self.max_rate(state).max(1));

        Some((head, build_rate))
    }
}

// ---------------------------------------------------------------------------
// Integration with the application
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "buildmenu_tests.rs"]
mod tests;
