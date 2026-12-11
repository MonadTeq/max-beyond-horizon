//! Victory/defeat — `winloss.cpp`, `winlosshandler.cpp`, `scripter.cpp` (P7).
//!
//! # Oracle
//!
//! | What | Where |
//! |---|---|
//! | `WinLoss_GetWorthOfAssets`, `WinLoss_GetTotalWorthOfAssets`, `WinLoss_EvaluateStatus` | `origins/max-cpp-port/src/winloss.cpp` |
//! | common condition test (`TestWinLossConditions` → Lua) | `winlosshandler.cpp` |
//! | `max_*` primitive predicates | `scripter.cpp:159-1149` |
//! | `Cargo_*` (consumption/mining/production) | `cargo.cpp:30-271` |
//! | `GetNormalRateBuildCost` | `unitinfo.cpp:3719` |
//! | `MAX_REGISTRY.*` values | `maxregistryhandler.cpp:33-163` |
//! | mission victory/defeat conditions (Lua) | `assets/PATCHES.RES` → `SC_L0002`, `SC_T0001..15`, `SC_S0001..24`, `SC_C0001..09` |
//! | generic end-game (`menu_check_end_game_conditions`) | `menu.cpp:548` |
//! | rule description | `origins/max-cpp-port-docs/save.md` → *Victory and Loss Conditions* |
//!
//! # Model
//!
//! 1. [`predicates`] — pure ports of the Lua API (`max_*`): unit counters,
//!    losses, resources, points, research, turns, mining/consumption, unit
//!    state and three "infrastructure" predicates (military power, production,
//!    construction).
//! 2. [`mission_win_loss`] — team status by mission rules. Mission scripts
//!    from the port's resources are rewritten 1:1 (each branch's comment contains the original
//!    Lua), so this is **rule data**, not a Lua interpreter (DESIGN §7,
//!    risk 8). `mission_index == 0` and categories without a script give
//!    [`default_win_loss_conditions`] (`SC_L0002`).
//! 3. [`evaluate_status`] — a verbatim port of `WinLoss_EvaluateStatus`: statuses,
//!    team counters, `teams_in_play` sorting (points, then "base worth"
//!    [`get_total_worth_of_assets`]) and ranks.
//! 4. [`check_end_game_conditions`] — a port of `menu_check_end_game_conditions`
//!    (generic SCORE/DURATION rules, "last survivor", "all humans"
//!    eliminated"), called from [`crate::game::GameState::finish_turn`].
//!
//! # Intentional divergences
//!
//! * C++ `WinLoss_EvaluateStatus(turn_counter)` **does not use** the argument
//!   (all predicates read `GameManager_TurnCounter`); Rust does the same — the parameter
//!   is kept for signature compatibility.
//! * `Cargo_GetNetProduction` for factories in `ORDER_BUILD` uses
//!   `GetMaxAllowedBuildRate()`; in max_core this is `build_rate` without the
//!   `BuildMenu_GetMaxPossibleBuildRate` clamp (`BuildMenu` data is needed, P3) — this
//!   does not affect mission predicates (see `tests`).
//! * `menu_check_end_game_conditions` in C++ draws the results screen; here only
//!   the fact that the game ended is returned and (for the non-network branch) the team is marked
//!   `TeamKind::Eliminated` — as `menu.cpp:605`.

use crate::classification::UnitTypeClassify;
use crate::enums::{
    unit_flags, Opponent, ResearchTopic, UnitOrder, UnitOrderState, UnitType, VictoryType,
    WinLossState,
};
use crate::game::{GameState, PLAYER_TEAM_COUNT, TEAM_SLOTS};
use crate::team::{TeamId, TeamKind};
use crate::unit::{UnitInfo, UnitListKind};
use crate::unit_values::{
    ATTRIB_AMMO, ATTRIB_HITS, ATTRIB_ROUNDS, ATTRIB_SPEED, ATTRIB_STORAGE, ATTRIB_TURNS,
};
mod consumption;
mod end_game;
mod infrastructure;
mod levels;
mod mission;
mod production;
mod status;
mod worth;

pub(crate) use self::consumption::cargo_apply_unit_consumption;
pub use self::consumption::cargo_fuel_consumption_rate;
pub use self::consumption::cargo_gold_consumption_rate;
pub use self::consumption::cargo_life_consumption_rate;
pub use self::consumption::cargo_power_consumption_rate;
pub use self::consumption::cargo_raw_consumption_rate;
pub(crate) use self::end_game::check_end_game_conditions;
pub(crate) use self::end_game::evaluate_status;
pub use self::infrastructure::cargo_type_of;
pub(crate) use self::infrastructure::count_ready_units;
pub(crate) use self::infrastructure::count_total_mining;
pub(crate) use self::infrastructure::get_total_consumption;
pub(crate) use self::infrastructure::get_total_mining;
pub(crate) use self::infrastructure::get_total_power_consumption;
pub(crate) use self::infrastructure::get_total_units_being_constructed;
pub(crate) use self::infrastructure::has_attack_power;
pub(crate) use self::infrastructure::has_construction_infrastructure;
pub(crate) use self::infrastructure::has_materials;
pub(crate) use self::infrastructure::has_production_infrastructure;
pub use self::infrastructure::relevant_list;
pub(crate) use self::levels::count_casualties;
pub(crate) use self::levels::count_damaged_units;
pub(crate) use self::levels::count_units_with_reduced_attrib;
pub(crate) use self::levels::get_research_level;
pub(crate) use self::levels::has_unit_above_mark_level;
pub(crate) use self::levels::has_unit_experience;
pub(crate) use self::mission::mission_win_loss;
pub(crate) use self::production::cargo_get_net_production;
pub(crate) use self::production::cargo_get_net_production_for_total;
pub use self::production::get_normal_rate_build_cost;
pub use self::production::get_upgrade_cost;
pub(crate) use self::status::default_win_loss_conditions;
pub(crate) use self::status::survival_status;
pub(crate) use self::status::team_turn_value;
pub(crate) use self::status::team_turn_victory_limit;
pub(crate) use self::worth::get_total_worth_of_assets;

// ---------------------------------------------------------------------------
// Unit cargo type — Unit::CargoType (unit.hpp), SC_UNITS data
// ---------------------------------------------------------------------------

/// `Unit::CargoType` (`unit.hpp`), values as in C++.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CargoType {
    /// `CARGO_TYPE_NONE`.
    None = 0,
    /// `CARGO_TYPE_RAW`.
    Raw = 1,
    /// `CARGO_TYPE_FUEL`.
    Fuel = 2,
    /// `CARGO_TYPE_GOLD`.
    Gold = 3,
    /// `CARGO_TYPE_LAND` (transport).
    Land = 4,
    /// `CARGO_TYPE_SEA` (transport).
    Sea = 5,
    /// `CARGO_TYPE_AIR` (transport).
    Air = 6,
}

/// `MAX_UNIT_CLASS` in the `max_has_attack_power` Lua predicates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitClass {
    /// `MOBILE_LAND_UNIT | MOBILE_SEA_UNIT`.
    MobileLandSea,
    /// `MOBILE_AIR_UNIT`.
    MobileAir,
    /// `STATIONARY`.
    Stationary,
}

// ---------------------------------------------------------------------------
// Cargo_* — cargo.cpp
// ---------------------------------------------------------------------------

/// `Cargo` in the `Cargo_GetNetProduction` scope (C++ `Cargo` — cargo.hpp, fields
/// are `int16_t`; here i32 until narrowing, as in the C++ formulas).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetProduction {
    /// Gold.
    pub gold: i32,
    /// Materials.
    pub raw: i32,
    /// Fuel.
    pub fuel: i32,
    /// Power.
    pub power: i32,
    /// Life support.
    pub life: i32,
    /// Free complex capacity.
    pub free_capacity: i32,
}

// ---------------------------------------------------------------------------
// Mission categories
// ---------------------------------------------------------------------------

// `MissionCategory` is a pure lower-layer enum (`max_types`, F5.2);
// re-exported here so that the path `max_core::victory::MissionCategory` does not change.
pub use max_types::victory::MissionCategory;

// ---------------------------------------------------------------------------
// WinLoss_Status and generic rules
// ---------------------------------------------------------------------------

/// `WinLoss_Status` (`winloss.hpp:29`) — the victory/defeat evaluation result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WinLossStatus {
    /// `mission_type` — mission category ([`MissionCategory`] as `i32`).
    pub mission_type: i32,
    /// `team_type[PLAYER_TEAM_MAX]` — team types as `i32`.
    pub team_type: [i32; TEAM_SLOTS],
    /// `team_status[PLAYER_TEAM_MAX]`.
    pub team_status: [WinLossState; TEAM_SLOTS],
    /// `team_rank[PLAYER_TEAM_MAX]` — 1..N among playing teams.
    pub team_rank: [i32; TEAM_SLOTS],
    /// `teams_total` — the number of teams with `team_type != NONE`.
    pub teams_total: i32,
    /// `teams_in_play`.
    pub teams_in_play: i32,
    /// `teams_humans_in_play`.
    pub teams_humans_in_play: i32,
    /// `teams_non_computers`.
    pub teams_non_computers: i32,
}

/// Number of teams without `ALIEN` — a helper constant for tests.
pub const PLAYING_TEAMS: usize = PLAYER_TEAM_COUNT;

#[cfg(test)]
#[path = "victory_tests.rs"]
mod tests;
