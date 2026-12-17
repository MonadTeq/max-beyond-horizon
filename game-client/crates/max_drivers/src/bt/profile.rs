//! The strategies of the original as **data** (`scripted-ai-training.md` §2.1).
//!
//! The training tree is parameterised by a [`StrategyProfile`] — one value per
//! `AiStrategy` of the oracle (`origins/max-cpp-port/src/aiplayer.cpp`). A profile carries the
//! §2.1 data of the strategy:
//!
//! * the **clan** the original picks (`select_team_clan`, `strategy.rs:1183-1241`);
//! * the **unit multipliers** of `UpdateWeightTables` / `RebuildWeightTables`
//!   (`weight_tables.rs:673-748`): the ×N factors of §2.1;
//! * the **strategic upgrade orders** of `ChooseStrategicBuildOrders`
//!   (`build_orders.rs:505-687`) — type and primary attribute;
//! * the **plant** the strategy expands into (`build.rs:543-716`);
//! * the **mine target** (the tree's expansion depth);
//! * the **aggression** numbers (threat radius, withdrawal step, engagement range,
//!   army target) and the **defensive structures** of the strategy.
//!
//! The numbers are **tree data, not canon**: §2.1 of the training document fixes them,
//! and cycle-2 training is allowed to tune them. [`StrategyProfile::cycle2_initial`]
//! keeps the first §2.1-faithful cut, so the iteration report can print measured
//! before/after numbers instead of remembered ones; [`StrategyProfile::for_strategy`]
//! is the tuned value the tree runs.
//!
//! # How the profile reaches the tree
//!
//! A strategy is **configuration**, not code: the strategic layer picks the starting
//! posture from the match difficulty ([`crate::strategy::starting_strategy`]) and writes
//! the [`crate::strategy::Directive`]; `BtDriver` rebuilds the tree with
//! [`crate::bt::builder::training_tree_for`], and the tree reads the numbers from its own
//! nodes. [`StrategyProfile::from_settings`] stays as a legacy/harness parser (the
//! profile grids and the before/after tables); the shipped host no longer selects the
//! strategy through `DriverConfig::settings`.

use max_core::enums::{AiStrategy, TeamClan, UnitType};

use crate::bt::blackboard::ValueWeights;

/// One unit multiplier of the §2.1 weight tables (`RebuildWeightTables(type, factor)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitWeight {
    /// The unit type the factor applies to.
    pub unit_type: UnitType,
    /// `factor` — one `RebuildWeightTables` call of the oracle.
    pub multiplier: u32,
}

/// One strategic upgrade order (`BuildOrder{unit_type, primary_attribute}`).
///
/// The attribute is the raw `ATTRIB_*` index of `max_core` (`ATTRIB_RANGE` = 2, …):
/// the driver cannot read the team's current values from a `PlayerView`
/// (`observer.rs:373-397` projects gold and research, not `TeamUnits::current_values`),
/// so the list is the strategy's declared intent, not an executable purchase. The tree
/// uses it to prefer the types the strategy plans to upgrade
/// ([`StrategyProfile::production_weight`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradeOrder {
    /// Unit type to upgrade.
    pub unit_type: UnitType,
    /// Primary attribute (`ATTRIB_*`).
    pub attribute: u8,
}

/// How the strategy fights: the Chebyshev numbers of §3.3/§3.5.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aggression {
    /// Radius of the "close enemy" condition — the withdrawal trigger (§3.3).
    pub threat_radius: i16,
    /// Chebyshev ring a withdrawal steps onto (§3.3).
    pub retreat_steps: i16,
    /// Chebyshev bound of the approach for an engagement (§3.5).
    pub engagement_range: i16,
    /// Armed units the factory fills before it may build economy units.
    pub army_target: u32,
    /// Cycle 3: the group **marches** to a visible enemy that stands beyond its
    /// engagement range instead of waiting for the enemy to walk into it. The oracle's
    /// `TaskAttack` has the same `GATHER_FORCES → ADVANCE` phase
    /// (`combat.rs:1490-1654`); the tree had no approach branch, so a battle never
    /// started unless the opponent closed the distance itself.
    pub advance: bool,
    /// Cycle 3: the damage the group must project before it accepts an engagement, in
    /// **quarters of the target's hits**. `5` is the oracle's `hits × 5/4` demand
    /// (`TaskKillUnit::UpdateDemand`, `combat.rs:305-356`). The field is the tunable of the
    /// cycle-3 experiment: the scout horde briefly ran `8` (twice the target's hits) and
    /// the measurement showed the bigger demand **silences** the group — it stops taking
    /// the fights it can win — so every profile keeps the oracle value.
    pub demand_quarters: i32,
    /// Cycle 4: the **finish-off** branch. When the own army's military value is at least
    /// [`Self::finish_off_ratio`] times the value of the visible enemy army — or the enemy
    /// shows no armed unit at all — the tree stops trading and concentrates the whole army
    /// on the nearest enemy complex, attacking buildings and key units by `P(t)` (§3.5).
    /// A profile with the branch off is the cycle-3 tree (the before side of the cycle-4
    /// iteration table).
    pub finish_off: bool,
    /// Cycle 4: how many times the enemy's visible military value the own army must be
    /// worth before the finish-off branch takes over (`2` — the owner's "2×" threshold).
    pub finish_off_ratio: i32,
    /// Cycle 4: the approach keeps marching to the cell where the enemy was **last seen**
    /// after the enemy left the team's scan coverage. Without it a `FogOfWar` group stops
    /// at the edge of the fog, while the same group under `Visibility::Full` follows the
    /// enemy to the horizon — the biggest measured fog degradation of the tree.
    pub fog_memory: bool,
    /// Cycle 4: the economy reads the fog honestly. The mining allocation falls back to
    /// the default raw/fuel split when the mine's window carries no visible deposit (a
    /// mine still has to be allocated), and the surveyor explores the nearest unscouted
    /// ring when the slot knows no resource cell yet. Without it a `FogOfWar` slot that
    /// starts unsurveyed never allocates its mine and never explores.
    pub fog_survey: bool,
    /// Cycle 4: the fog search. With nothing visible the army sweeps the map waypoints so
    /// its units scan (a unit only scans while it moves) instead of standing blind at the
    /// base. The sweep waits for a formed group first ([`Aggression::army_target`],
    /// clamped to 3..=4 armed units), and a **defensive** strategy never searches: it
    /// holds its base and lets the enemy walk into its guns — the measured cycle-4
    /// regression of the turtle profile (its long-scenario fight at the base, which the
    /// search turned into a death march across the map).
    pub fog_search: bool,
}

/// One strategy of the original, as the training tree consumes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrategyProfile {
    /// The oracle's strategy variant this profile configures.
    pub strategy: AiStrategy,
    /// Team clan of the strategy (`select_team_clan`).
    pub clan: TeamClan,
    /// §2.1 unit multipliers.
    pub weights: &'static [UnitWeight],
    /// §2.1 strategic upgrade orders.
    pub upgrades: &'static [UpgradeOrder],
    /// Plants the strategy expands (its signature factory plus the strategies that
    /// mass a base factory). The training fixture uses them as a starting-plant
    /// stand-in; the live tree raises the shared `LIGHTPLT` → `LANDPLT` bootstrap and
    /// then applies the oracle's strategy arm (`bt/tree.rs::factory_branches`).
    pub plants: &'static [UnitType],
    /// The strategy's own factory as **profile data** — the training fixture's
    /// starting-plant stand-in and the profile-table pin. The live first-factory
    /// behaviour is the shared bootstrap (`factory_branches`): `LIGHTPLT` then
    /// `LANDPLT` for every profile (`taskmanagebuildings.cpp:1015-1021`), followed by
    /// the strategy arm. The field keeps the original factory the strategy fields:
    /// `AIRPLT` for `Air`, `SHIPYARD` for `Sea`, the missile/tank
    /// `LANDPLT` for `Missiles`/`TankHorde`, `TRAINHAL` for `Espionage`
    /// (`docs/ai/build-strategy-oracle.md` §2 B3).
    pub main_plant: UnitType,
    /// Mines the tree wants before it stops expanding.
    pub mines: usize,
    /// Combat numbers of the strategy.
    pub aggression: Aggression,
    /// Defensive structures the strategy raises (the `Defensive` turret orders).
    pub defense: &'static [UnitType],
    /// The strategy keeps its **scout units** on reconnaissance: idle scouts walk to the
    /// nearest resource no mine covers, or explore the unscouted frontier when none is
    /// known (`TaskExplore`, §1.3), instead of standing in the base. `ScoutHorde` is the
    /// strategy the practice is named after; cycle-2 fix 1 turned it on for the horde.
    pub scout_screen: bool,
    /// Cycle 3: a unit leaving a producer exits onto the surface it can travel — a hull
    /// leaves the shipyard onto **water**, a land unit onto land, an air unit onto
    /// either. Without it the exit picker always chose a land cell, so a produced ship
    /// was released ashore and could never sail (the `Sea` row of the cycle-2 report).
    pub surface_exit: bool,
    /// Cycle 5: spend **earned** gold on the strategy's attribute upgrades
    /// (`UpgradeOrder` list, `ChooseUpgrade` of `aiplayer.cpp:4194`).
    ///
    /// The purchase is the upgrade screen's own path: packet 10 (the 13 new attribute
    /// values of one unit type) plus packet 09 (the team state with the new gold and
    /// `stats_gold_spent_on_upgrades`). The list itself is the same §2.1 data the
    /// production weights already use; cycling it is the only new input (the driver
    /// reads the team's own base/current values from `PlayerView::economy`).
    pub upgrades_enabled: bool,
    /// Cycle 5: a profile with defensive structures first produces the **Engineer**
    /// that can raise them (`GunTurret`/`MissileLauncher`/`AntiAir` are Engineer
    /// builds, `production::BUILDABLE`), instead of waiting for the army fill to finish.
    /// The Constructor — the builder every base starts with — can build the economy
    /// buildings but not a turret, so without this branch a `Defensive` slot never
    /// raises the structures its profile declares.
    pub defense_builder: bool,
    /// Cycle 5: a factory whose top production weights **tie** queues the type the slot
    /// owns fewer of, instead of always the first `BUILDABLE` entry — the `Air` profile
    /// then fields both the Fighter and the Bomber (§2.1 ×5 each), `CombinedArms` both
    /// the Tank and the Missile Crawler. Off in the before-cut of the cycle-5 report.
    pub unit_variety: bool,
    /// Cycle 6: the **stale-target release** rules of the long soak.
    ///
    /// The soak found the army parked for ~90 rounds with three independent causes:
    ///
    /// 1. a `MoveToAttack` whose target died or left the scan stays on the unit (a new
    ///    packet is refused as "would reset a running attack"), so the combat group is
    ///    never ordered again — [`crate::bt::tree`] releases such an order when its
    ///    `enemy_unit` is no longer visible;
    /// 2. the weapon-reach test used the Chebyshev distance, which is larger on the
    ///    diagonal than the engine's Euclidean `Access_IsWithinAttackRange`: the tree
    ///    ordered an attack from a cell the engine refuses, and the order could never
    ///    fire. The flag selects the engine's own `dx² + dy² ≤ r²` test;
    /// 3. cycle 4's fog approach marches to the cell where the enemy was last seen; a
    ///    group that arrives there and still sees nothing holds for the rest of the match,
    ///    because the sighting is never spent and the waypoint sweep of
    ///    [`Aggression::fog_search`] cannot fire — the approach now falls through to the
    ///    sweep once the whole group stands within its engagement reach of the memory.
    ///
    /// Off in the cycle-6 before-cut (the cycle-5 tree).
    pub release_stale_targets: bool,
    /// Cycle 7 / `playact-adoption.md` §5: the value-function weights of the strategy
    /// (`V(c)` cell features and the `P(t)` target terms). Static profile data, one
    /// default per strategy; a per-slot override comes from
    /// [`crate::strategy::StrategySettings`]. The default reproduces the former
    /// `heuristics::scoring` constants bit-for-bit.
    pub value: ValueWeights,
}

/// Multiplier a type gets when the strategy's upgrade list names it.
///
/// `ChooseStrategicBuildOrders` says which types the strategy intends to field: a
/// factory that can build one of them prefers it over an unlisted type of the same role
/// (tree data, §2.1).
pub const UPGRADE_TARGET_BONUS: i32 = 2;

// The `profile` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::bt::profile::*` paths are unchanged.
mod reserve;
mod strategy;
mod tables;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::reserve::rules_for as reserve_rules_for;
pub use self::reserve::ReserveRule;
pub use self::reserve::RESERVE_GOAL_PERCENT;
use self::tables::AIR_PLANT;
use self::tables::AIR_UPGRADES;
use self::tables::AIR_WEIGHTS;
use self::tables::COMBINED_ARMS_UPGRADES;
use self::tables::COMBINED_ARMS_WEIGHTS;
use self::tables::DEFENSIVE_DEFENSE;
use self::tables::DEFENSIVE_UPGRADES;
use self::tables::DEFENSIVE_WEIGHTS;
use self::tables::ESPIONAGE_UPGRADES;
use self::tables::ESPIONAGE_WEIGHTS;
use self::tables::FAST_ATTACK_PLANTS;
use self::tables::FAST_ATTACK_UPGRADES;
use self::tables::FAST_ATTACK_WEIGHTS;
use self::tables::HEAVY_PLANT;
use self::tables::LIGHT_PLANT;
use self::tables::MISSILES_UPGRADES;
use self::tables::MISSILES_WEIGHTS;
use self::tables::NO_DEFENSE;
use self::tables::NO_PLANTS;
use self::tables::NO_UPGRADES;
use self::tables::NO_WEIGHTS;
use self::tables::SCOUT_HORDE_UPGRADES;
use self::tables::SCOUT_HORDE_WEIGHTS;
use self::tables::SEA_PLANT;
use self::tables::SEA_UPGRADES;
use self::tables::SEA_WEIGHTS;
use self::tables::TANK_HORDE_UPGRADES;
use self::tables::TANK_HORDE_WEIGHTS;
use self::tables::TRAINING_PLANT;

#[cfg(test)]
#[path = "profile_tests.rs"]
mod tests;
