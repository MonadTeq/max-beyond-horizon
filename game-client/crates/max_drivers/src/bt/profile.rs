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
//! A strategy is **configuration**, not code: the driver parses
//! `DriverConfig::settings` (`{"strategy":"tank_horde"}`, [`StrategyProfile::from_settings`]),
//! rebuilds the tree with [`crate::bt::driver::training_tree_for`] and the tree reads the
//! numbers from its own nodes. No setting (or an unknown one) selects
//! [`AiStrategy::CombinedArms`] — the owner-decided default.

use max_core::enums::{AiStrategy, TeamClan, UnitType};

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
    /// mine still has to be allocated), and the surveyor walks toward the map centre when
    /// the slot knows no resource cell yet. Without it a `FogOfWar` slot that starts
    /// unsurveyed never allocates its mine and never explores.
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
    /// Plants the strategy works with (its starting plant plus the expansion of §2.1).
    /// The first entry is the plant the training fixture starts; the tree raises the
    /// remaining ones as the build-order expansion.
    pub plants: &'static [UnitType],
    /// Mines the tree wants before it stops expanding.
    pub mines: usize,
    /// Combat numbers of the strategy.
    pub aggression: Aggression,
    /// Defensive structures the strategy raises (the `Defensive` turret orders).
    pub defense: &'static [UnitType],
    /// The strategy keeps its **scout units** on reconnaissance: idle scouts walk to the
    /// nearest resource no mine covers (`TaskExplore`, §1.3) instead of standing in the
    /// base. `ScoutHorde` is the strategy the practice is named after; cycle-2 fix 1
    /// turned it on for the horde.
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
}

/// Multiplier a type gets when the strategy's upgrade list names it.
///
/// `ChooseStrategicBuildOrders` says which types the strategy intends to field: a
/// factory that can build one of them prefers it over an unlisted type of the same role
/// (tree data, §2.1).
pub const UPGRADE_TARGET_BONUS: i32 = 2;

// ---------------------------------------------------------------------------
// §2.1 tables of the ten strategies
// ---------------------------------------------------------------------------

const NO_WEIGHTS: &[UnitWeight] = &[];
const NO_UPGRADES: &[UpgradeOrder] = &[];
const NO_PLANTS: &[UnitType] = &[];
const NO_DEFENSE: &[UnitType] = &[];

const DEFENSIVE_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::GunTurret,
        multiplier: 3,
    },
    UnitWeight {
        unit_type: UnitType::MissileLauncher,
        multiplier: 3,
    },
    UnitWeight {
        unit_type: UnitType::AntiAir,
        multiplier: 3,
    },
];

const DEFENSIVE_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::MissileLauncher,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileLauncher,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Radar,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::GunTurret,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::GunTurret,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::GunTurret,
        attribute: max_core::ATTRIB_ARMOR,
    },
    UpgradeOrder {
        unit_type: UnitType::GunTurret,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::GunTurret,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::AntiAir,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::AntiAir,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::AntiAir,
        attribute: max_core::ATTRIB_ATTACK,
    },
];

const MISSILES_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::MissileCrawler,
        multiplier: 5,
    },
    UnitWeight {
        unit_type: UnitType::MissileCruiser,
        multiplier: 5,
    },
];

const MISSILES_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Scanner,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Scanner,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCruiser,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCruiser,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCruiser,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_SPEED,
    },
];

const AIR_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::Fighter,
        multiplier: 5,
    },
    UnitWeight {
        unit_type: UnitType::Bomber,
        multiplier: 5,
    },
];

const AIR_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::Fighter,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Fighter,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::Fighter,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Fighter,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::Fighter,
        attribute: max_core::ATTRIB_ARMOR,
    },
    UpgradeOrder {
        unit_type: UnitType::Awac,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Bomber,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Bomber,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Bomber,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::Bomber,
        attribute: max_core::ATTRIB_ARMOR,
    },
];

const SEA_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::Escort,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::Corvette,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::Submarine,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::Gunboat,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::MissileCruiser,
        multiplier: 2,
    },
];

const SEA_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::Gunboat,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Gunboat,
        attribute: max_core::ATTRIB_ARMOR,
    },
    UpgradeOrder {
        unit_type: UnitType::Gunboat,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::Gunboat,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCruiser,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCruiser,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Submarine,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Submarine,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_SCAN,
    },
];

const SCOUT_HORDE_WEIGHTS: &[UnitWeight] = &[UnitWeight {
    unit_type: UnitType::Scout,
    multiplier: 10,
}];

const SCOUT_HORDE_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_ARMOR,
    },
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_SPEED,
    },
];

const TANK_HORDE_WEIGHTS: &[UnitWeight] = &[UnitWeight {
    unit_type: UnitType::Tank,
    multiplier: 10,
}];

const TANK_HORDE_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_ARMOR,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_RANGE,
    },
];

const FAST_ATTACK_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::AssaultGun,
        multiplier: 3,
    },
    UnitWeight {
        unit_type: UnitType::Bomber,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::MobileAntiAir,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::Corvette,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::Escort,
        multiplier: 2,
    },
];

const FAST_ATTACK_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::AssaultGun,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::AssaultGun,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::AssaultGun,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::AssaultGun,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::MobileAntiAir,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::MobileAntiAir,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::MobileAntiAir,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::MobileAntiAir,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Bomber,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_SCAN,
    },
];

const COMBINED_ARMS_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::Tank,
        multiplier: 5,
    },
    UnitWeight {
        unit_type: UnitType::MissileCrawler,
        multiplier: 5,
    },
];

const COMBINED_ARMS_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_ARMOR,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::Scanner,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Scanner,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_SPEED,
    },
];

const ESPIONAGE_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::Submarine,
        multiplier: 4,
    },
    UnitWeight {
        unit_type: UnitType::Infiltrator,
        multiplier: 4,
    },
    UnitWeight {
        unit_type: UnitType::MissileCrawler,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::MissileCruiser,
        multiplier: 2,
    },
];

const ESPIONAGE_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::Infiltrator,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Infiltrator,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::Submarine,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Submarine,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Scanner,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Awac,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCruiser,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::ArmouredPersonnelCarrier,
        attribute: max_core::ATTRIB_SPEED,
    },
];

const DEFENSIVE_DEFENSE: &[UnitType] = &[
    UnitType::GunTurret,
    UnitType::MissileLauncher,
    UnitType::AntiAir,
];

const LIGHT_PLANT: &[UnitType] = &[UnitType::LightVehiclePlant];
const HEAVY_PLANT: &[UnitType] = &[UnitType::HeavyVehiclePlant];
const AIR_PLANT: &[UnitType] = &[UnitType::AirUnitsPlant];
const SEA_PLANT: &[UnitType] = &[UnitType::Shipyard];
const TRAINING_PLANT: &[UnitType] = &[UnitType::TrainingHall];
const FAST_ATTACK_PLANTS: &[UnitType] = &[UnitType::LightVehiclePlant, UnitType::HeavyVehiclePlant];

impl Default for StrategyProfile {
    /// The owner-decided default of the training tree: **CombinedArms**.
    fn default() -> Self {
        Self::for_strategy(AiStrategy::CombinedArms)
    }
}

impl StrategyProfile {
    /// The profile the oracle derives from a **team clan** when the strategy is
    /// `RANDOM` (`aiplayer.cpp:2249-2275`, the `need_init` block of
    /// `AiPlayer::BeginTurn`; the builtin port's table is
    /// `max_core/src/ai/strategy.rs:1466-1475`).
    ///
    /// The training tree has no `RANDOM` roll of its own: a slot that names no
    /// explicit strategy plays the clan it was given. `The Chosen` (an air clan)
    /// therefore gets the `Air` tables — `AIRPLT` and avionics weights — instead of
    /// the `CombinedArms` default and its tanks
    /// (`docs/analysis/glow-clan-landing.md` §2).
    ///
    /// The `clan` field is the **actual** clan of the slot, not the strategy's
    /// canonical clan: the tree reports it in its records and a clan-derived
    /// profile must not relabel the slot (e.g. `Musashi` keeps `CombinedArms` but
    /// stays `Musashi`).
    pub const fn for_clan(clan: TeamClan) -> Self {
        let strategy = match clan {
            TeamClan::TheChosen => AiStrategy::Air,
            TeamClan::CrimsonPath => AiStrategy::Sea,
            TeamClan::AyersHand => AiStrategy::Missiles,
            TeamClan::SacredEight => AiStrategy::FastAttack,
            TeamClan::SevenKnights => AiStrategy::Defensive,
            // Von Griffin, Musashi, Axis Inc. and an unresolved `Random` clan.
            _ => AiStrategy::CombinedArms,
        };

        let mut profile = Self::for_strategy(strategy);
        profile.clan = clan;

        profile
    }

    /// The profile of `strategy` (tree data of §2.1).
    pub const fn for_strategy(strategy: AiStrategy) -> Self {
        let (clan, weights, upgrades, plants, mines, aggression, defense) = match strategy {
            AiStrategy::Random => (
                // The strategy is resolved from the clan on the first turn; with no
                // multipliers the tables stay the generic ones (§2.1 `Random`).
                TeamClan::Random,
                NO_WEIGHTS,
                NO_UPGRADES,
                NO_PLANTS,
                2,
                Aggression {
                    threat_radius: 4,
                    retreat_steps: 3,
                    engagement_range: 8,
                    army_target: 3,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::Defensive => (
                TeamClan::SevenKnights,
                DEFENSIVE_WEIGHTS,
                DEFENSIVE_UPGRADES,
                LIGHT_PLANT,
                3,
                Aggression {
                    threat_radius: 6,
                    retreat_steps: 3,
                    engagement_range: 7,
                    army_target: 5,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                DEFENSIVE_DEFENSE,
            ),
            AiStrategy::Missiles => (
                TeamClan::AyersHand,
                MISSILES_WEIGHTS,
                MISSILES_UPGRADES,
                // The oracle lands its missile army from the mission supply, which the
                // port does not implement (`ai-port-status.md:25`): the training fixture
                // starts the plant that produces the signature type instead.
                HEAVY_PLANT,
                2,
                Aggression {
                    threat_radius: 5,
                    retreat_steps: 3,
                    engagement_range: 10,
                    army_target: 3,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::Air => (
                TeamClan::TheChosen,
                AIR_WEIGHTS,
                AIR_UPGRADES,
                AIR_PLANT,
                2,
                Aggression {
                    threat_radius: 4,
                    retreat_steps: 3,
                    engagement_range: 9,
                    // Cycle-2 fix 3: the air plant must keep producing, not hand the
                    // complex to an economy unit after a single fighter.
                    army_target: 6,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::Sea => (
                TeamClan::CrimsonPath,
                SEA_WEIGHTS,
                SEA_UPGRADES,
                SEA_PLANT,
                1,
                Aggression {
                    threat_radius: 5,
                    retreat_steps: 3,
                    engagement_range: 9,
                    army_target: 3,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::ScoutHorde => (
                TeamClan::SacredEight,
                SCOUT_HORDE_WEIGHTS,
                SCOUT_HORDE_UPGRADES,
                LIGHT_PLANT,
                1,
                Aggression {
                    threat_radius: 3,
                    retreat_steps: 2,
                    engagement_range: 6,
                    // Cycle-2 fix 1: a horde must not stop at two armed units — the
                    // light plant kept switching to engineers after the first scout.
                    army_target: 6,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::TankHorde => (
                TeamClan::Musashi,
                TANK_HORDE_WEIGHTS,
                TANK_HORDE_UPGRADES,
                HEAVY_PLANT,
                2,
                Aggression {
                    threat_radius: 3,
                    retreat_steps: 3,
                    engagement_range: 7,
                    army_target: 4,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::FastAttack => (
                TeamClan::SacredEight,
                FAST_ATTACK_WEIGHTS,
                FAST_ATTACK_UPGRADES,
                FAST_ATTACK_PLANTS,
                2,
                Aggression {
                    threat_radius: 3,
                    retreat_steps: 2,
                    engagement_range: 9,
                    army_target: 3,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::CombinedArms => (
                // The oracle draws one of VonGriffin/AyersHand/Musashi; the profile pins
                // VonGriffin so a run is reproducible (`MatchStart` is not re-rolled).
                TeamClan::VonGriffin,
                COMBINED_ARMS_WEIGHTS,
                COMBINED_ARMS_UPGRADES,
                HEAVY_PLANT,
                2,
                Aggression {
                    threat_radius: 4,
                    retreat_steps: 3,
                    engagement_range: 8,
                    // Cycle-5 tournament fix: the three-unit army of cycles 1–4 was
                    // measured to lose a full 80-round match against the built-in AI
                    // (the factory switched to economy units while the opponent still
                    // fielded an army); six armed units make the combined-arms group.
                    army_target: 6,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
            AiStrategy::Espionage => (
                TeamClan::CrimsonPath,
                ESPIONAGE_WEIGHTS,
                ESPIONAGE_UPGRADES,
                TRAINING_PLANT,
                1,
                Aggression {
                    threat_radius: 5,
                    retreat_steps: 3,
                    engagement_range: 8,
                    // Cycle-2 fix 2: the training hall produced one infiltrator and
                    // then the factory switched to economy units.
                    army_target: 5,
                    advance: true,
                    demand_quarters: 5,
                    finish_off: true,
                    finish_off_ratio: 2,
                    fog_memory: true,
                    fog_survey: true,
                    fog_search: true,
                },
                NO_DEFENSE,
            ),
        };

        // Cycle 4: only a **strike** strategy sweeps the map when the fog hides the enemy;
        // a defensive profile holds its base and lets the enemy come to it. The search
        // itself waits until the army reaches `army_target` armed units (the gather gate),
        // so a cheap horde does not sweep piecemeal — the measured seed-dependent loss
        // spike of the horde (`fog_search` alone was not enough: the sweep started with
        // the two units that existed).
        let aggression = Aggression {
            fog_search: !matches!(strategy, AiStrategy::Defensive),
            ..aggression
        };

        Self {
            strategy,
            clan,
            weights,
            upgrades,
            plants,
            mines,
            aggression,
            defense,
            // Cycle-2 fix 1: the horde keeps its scouts on reconnaissance (§1.3).
            scout_screen: matches!(strategy, AiStrategy::ScoutHorde),
            // Cycle-3 fix 2: every producer exits onto the surface its unit travels.
            surface_exit: true,
            // Cycle 5: the strategy's own upgrade list is the purchase plan; a profile
            // without one (Random) has nothing to buy.
            upgrades_enabled: !upgrades.is_empty(),
            // Cycle 5: only a profile that declares defensive structures needs the
            // Engineer that builds them.
            defense_builder: !defense.is_empty(),
            // Cycle 5: the tied top weights become a portfolio (Fighter + Bomber).
            unit_variety: true,
            // Cycle 6: a stale attack order and a spent sighting are released; the
            // sweep then takes over (the long soak's late-game stall).
            release_stale_targets: true,
        }
    }

    /// The **before** cut of cycle 3 — the tree as cycles 1–2 left it.
    ///
    /// The cycle-3 fixes are measured against this value: no approach branch
    /// ([`Aggression::advance`] is off), the oracle's `hits × 5/4` engagement demand
    /// ([`Aggression::demand_quarters`] = 5) and a land-only exit picker
    /// ([`Self::surface_exit`] off, the cycle-2 behaviour where a hull left the shipyard
    /// ashore). [`Self::for_strategy`] is the tuned value the tree runs.
    pub const fn cycle3_initial(strategy: AiStrategy) -> Self {
        let mut profile = Self::for_strategy(strategy);

        profile.aggression.advance = false;
        profile.aggression.demand_quarters = 5;
        profile.surface_exit = false;
        // Cycle 4: the earlier cut must not inherit the cycle-4 branches either — a
        // before/after table compares one tree change at a time.
        profile.aggression.finish_off = false;
        profile.aggression.fog_memory = false;
        profile.aggression.fog_survey = false;
        profile.aggression.fog_search = false;
        // Cycle 5: no attribute purchases and no defensive engineer either.
        profile.upgrades_enabled = false;
        profile.defense_builder = false;
        profile.unit_variety = false;
        // Cycle 5: the combined-arms army target of cycle 4 was three units.
        if matches!(strategy, AiStrategy::CombinedArms) {
            profile.aggression.army_target = 3;
        }

        profile
    }

    /// The **before** cut of cycle 4 — the tree exactly as cycle 3 left it.
    ///
    /// Only the cycle-4 features are reverted: the finish-off branch, the fog memory of
    /// the approach and the fog-safe economy. The cycle-3 tree (approach, oracle demand,
    /// surface exit) stays on, so the measured difference is the cycle-4 change alone.
    /// Cycle-5 fields are reverted too, so a cycle-4 table keeps its historical values.
    pub const fn cycle4_initial(strategy: AiStrategy) -> Self {
        let mut profile = Self::for_strategy(strategy);

        profile.aggression.finish_off = false;
        profile.aggression.fog_memory = false;
        profile.aggression.fog_survey = false;
        profile.aggression.fog_search = false;
        profile.upgrades_enabled = false;
        profile.defense_builder = false;
        profile.unit_variety = false;
        if matches!(strategy, AiStrategy::CombinedArms) {
            profile.aggression.army_target = 3;
        }

        profile
    }

    /// The **before** cut of cycle 5 — the tree as cycle 4 shipped it.
    ///
    /// The cycle-5 polish is reverted: no attribute purchases with earned gold and no
    /// defensive Engineer (the turrets of a `Defensive` profile were declared but never
    /// built). Everything cycles 1–4 added stays on, so the before/after rows of the
    /// cycle-5 report measure one polish item at a time.
    pub const fn cycle5_initial(strategy: AiStrategy) -> Self {
        let mut profile = Self::for_strategy(strategy);

        profile.upgrades_enabled = false;
        profile.defense_builder = false;
        profile.unit_variety = false;
        // The tournament before-run: the cycle-4 three-unit combined-arms army.
        if matches!(strategy, AiStrategy::CombinedArms) {
            profile.aggression.army_target = 3;
        }

        profile
    }

    /// The **before** cut of cycle 6 — the tree as cycle 5 shipped it.
    ///
    /// Only the cycle-6 stale-target release is reverted: a dead `MoveToAttack` keeps the
    /// unit parked and a reached sighting is never spent, so the group holds instead of
    /// resuming the waypoint sweep. Everything cycles 1–5 added stays on, so the
    /// cycle-6 before/after rows measure the release rules alone.
    pub const fn cycle6_initial(strategy: AiStrategy) -> Self {
        let mut profile = Self::for_strategy(strategy);

        profile.release_stale_targets = false;

        profile
    }

    /// The first §2.1-faithful cut of cycle 2 — the **before** of the iteration report.
    ///
    /// [`Self::for_strategy`] is the tuned value the tree runs; the harness plays both
    /// so that the before/after numbers of the report are measured, not remembered. The
    /// cycle-2 fixes are: the horde's scouts stay on reconnaissance ([`Self::scout_screen`])
    /// and the army thresholds of the horde, the espionage and the air profiles no longer
    /// let the factory switch to economy units before the strategy's army had formed.
    /// The cycle-3 fields are reverted too, so the cut is the tree of cycle 2.
    pub const fn cycle2_initial(strategy: AiStrategy) -> Self {
        let mut profile = Self::cycle3_initial(strategy);

        profile.scout_screen = false;
        profile.aggression.army_target = match strategy {
            AiStrategy::ScoutHorde | AiStrategy::Espionage => 2,
            AiStrategy::Air => 3,
            _ => profile.aggression.army_target,
        };

        profile
    }

    /// Every profile, in `AiStrategy` declaration order (`AI_STRATEGY_MAX` = 10).
    pub fn all() -> impl Iterator<Item = Self> {
        AiStrategy::ALL.iter().copied().map(Self::for_strategy)
    }

    /// The oracle name of the strategy (`ScoutHorde`, `FastAttack`, …).
    pub const fn name(&self) -> &'static str {
        match self.strategy {
            AiStrategy::Random => "Random",
            AiStrategy::Defensive => "Defensive",
            AiStrategy::Missiles => "Missiles",
            AiStrategy::Air => "Air",
            AiStrategy::Sea => "Sea",
            AiStrategy::ScoutHorde => "ScoutHorde",
            AiStrategy::TankHorde => "TankHorde",
            AiStrategy::FastAttack => "FastAttack",
            AiStrategy::CombinedArms => "CombinedArms",
            AiStrategy::Espionage => "Espionage",
        }
    }

    /// The settings token of the strategy (`scout_horde`, `fast_attack`, …).
    pub const fn slug(&self) -> &'static str {
        match self.strategy {
            AiStrategy::Random => "random",
            AiStrategy::Defensive => "defensive",
            AiStrategy::Missiles => "missiles",
            AiStrategy::Air => "air",
            AiStrategy::Sea => "sea",
            AiStrategy::ScoutHorde => "scout_horde",
            AiStrategy::TankHorde => "tank_horde",
            AiStrategy::FastAttack => "fast_attack",
            AiStrategy::CombinedArms => "combined_arms",
            AiStrategy::Espionage => "espionage",
        }
    }

    /// The driver-settings text that selects this profile
    /// (`DriverConfig::settings`, `{"strategy":"…"}`).
    pub fn settings(&self) -> String {
        format!("{{\"strategy\":\"{}\"}}", self.slug())
    }

    /// The multiplier of `unit_type` (§2.1); `1` when the strategy does not touch it.
    pub fn multiplier(&self, unit_type: UnitType) -> u32 {
        self.weights
            .iter()
            .find(|weight| weight.unit_type == unit_type)
            .map_or(1, |weight| weight.multiplier.max(1))
    }

    /// Whether the strategy's upgrade list names `unit_type`.
    pub fn is_upgrade_target(&self, unit_type: UnitType) -> bool {
        self.upgrades
            .iter()
            .any(|order| order.unit_type == unit_type)
    }

    /// The production weight of `unit_type`: the §2.1 multiplier, doubled when the
    /// strategy plans to upgrade the type ([`UPGRADE_TARGET_BONUS`]).
    pub fn production_weight(&self, unit_type: UnitType) -> i32 {
        let multiplier = i32::try_from(self.multiplier(unit_type)).unwrap_or(i32::MAX);

        if self.is_upgrade_target(unit_type) {
            multiplier.saturating_mul(UPGRADE_TARGET_BONUS)
        } else {
            multiplier
        }
    }

    /// The distinct unit types of the strategic upgrade list, in order.
    pub fn upgrade_types(&self) -> Vec<UnitType> {
        let mut types = Vec::new();

        for order in self.upgrades {
            if !types.contains(&order.unit_type) {
                types.push(order.unit_type);
            }
        }

        types
    }

    /// Resolves the profile from the driver settings text.
    ///
    /// The settings are opaque to the host (`DriverConfig::settings`): a driver parses
    /// what it needs. The accepted form is `{"strategy":"<token>"}`, where `<token>` is
    /// a [`Self::slug`], the oracle name (`TankHorde`) or any spelling that differs only
    /// in case/underscores. Anything else — absent, unknown, malformed — is
    /// [`AiStrategy::CombinedArms`] (the owner-decided default).
    pub fn from_settings(settings: &str) -> Self {
        Self::requested(settings).unwrap_or_default()
    }

    /// The profile the settings **name**, or `None` when they name none.
    ///
    /// A driver keeps its constructed profile when the settings do not carry a
    /// `strategy` key: [`crate::bt::driver::BtDriver::training_with`] is then the source
    /// of the cut (`cycle2_initial` for the before/after table) rather than the default.
    pub fn requested(settings: &str) -> Option<Self> {
        let value = setting_value(settings, "strategy")?;
        let wanted = normalize(value);

        for strategy in AiStrategy::ALL.iter().copied() {
            let profile = Self::for_strategy(strategy);

            if wanted == normalize(profile.slug()) || wanted == normalize(profile.name()) {
                return Some(profile);
            }
        }

        None
    }
}

/// ASCII-lowercase alphanumeric form of a settings token (`Scout_Horde` → `scouthorde`).
fn normalize(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// The value of `"key"` in a flat JSON-ish settings text, if it is a string.
fn setting_value<'a>(settings: &'a str, key: &str) -> Option<&'a str> {
    let start = settings.find(&format!("\"{key}\""))?;
    let pair = &settings[start..];
    let colon = pair.find(':')?;
    let rest = pair[colon + 1..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;

    Some(&rest[..end])
}

#[cfg(test)]
#[path = "profile_tests.rs"]
mod tests;
