//! Chebyshev heuristics of the training tree (`scripted-ai-training.md` §3).
//!
//! Every estimate in this module uses **one** metric: the Chebyshev distance
//! `d∞(a, b) = max(|dx|, |dy|)` of the eight-way grid. Rings are
//! `R(p, k) = { c : d∞(p, c) = k }`, discs are `D(p, k) = { c : d∞(p, c) ≤ k }`; the
//! march estimate carries the oracle's diagonal surcharge
//! `C(a, b) = d∞ + ½·min(|dx|, |dy|)` (§3.2).
//!
//! The inputs are the driver's own observation (`PlayerView`) and the static unit
//! tables of `max_core` (`SC_ATTRI`); the never-touched inputs are the simulation's
//! `AiState`, `ResourceMap` and `Randomizer` (§3.6, §4.2 of the design). The
//! score weights below are the tree's **data**, not canon: they tune the baseline
//! and are expected to change during training.
//!
//! # Formulae (analyst's §3)
//!
//! * threat rings — [`crate::bt::ThreatMap::damage_at`]: `T(c) = Σ w(e)·(R(e) −
//!   k)/R(e)`, `R(e) = range(e) + attack_radius(e)`, `w(e) = base_weight ·
//!   attack(e) · shots(e)`; a cell is lethal when `T(c) ≥ hits(u)`;
//! * mine site — [`best_mine_site`]: `E_mine(c) = α·Ore(c) − β·d∞(c, hub) −
//!   γ·T(c) − δ·(1 − Flat(c))`, `Ore(c)` summed over the 4×4 window of the
//!   built-in AI (`create.rs:379-389`), candidates by rings `d∞ ≤ 8`;
//! * building site — [`best_build_site`]: `E_build(c) = α'·Connectivity(c) −
//!   β'·d∞(c, hub) − γ'·T(c)`;
//! * target score — [`TargetScore`]: the oracle's priority/`TaskKillUnit` demand
//!   re-expressed with static type data and the Chebyshev reach of the attack.

use max_core::enums::{unit_flags, UnitOrder, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::map::ResourceKind;
use max_core::observer::{PlayerView, ViewUnit};
use max_core::production::{footprint, is_factory, is_mobile_builder};
use max_core::unit::UnitId;
use max_core::{
    base_unit_values, ATTRIB_ATTACK, ATTRIB_ATTACK_RADIUS, ATTRIB_HITS, ATTRIB_RANGE,
    ATTRIB_ROUNDS, ATTRIB_TURNS,
};

use super::blackboard::{chebyshev, ThreatMap};
pub use super::blackboard::{TargetFeatures, TargetScore, ValueFeatures, ValueField, ValueWeights};

// The `heuristics` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::bt::heuristics::*` paths are unchanged.
mod defense;
mod geometry;
mod scoring;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::defense::best_defense_site;
pub use self::defense::best_defense_site_with;
pub use self::defense::is_defense_structure;
pub use self::defense::DEFENSE_SITE_VALUE;
pub use self::geometry::blocks_factory_clearance;
pub use self::geometry::blocks_factory_clearance_for_type;
pub use self::geometry::blocks_factory_exit;
pub use self::geometry::can_attack_target;
pub use self::geometry::can_be_ordered;
pub use self::geometry::damage;
pub use self::geometry::disk;
pub use self::geometry::factory_exit_cell;
pub use self::geometry::flat_site;
pub use self::geometry::footprint_cells;
pub use self::geometry::footprint_ore;
pub use self::geometry::footprint_ore_of_kind;
pub use self::geometry::footprint_ring;
pub use self::geometry::hits;
pub use self::geometry::hub;
pub use self::geometry::in_bounds;
pub use self::geometry::is_armed;
pub use self::geometry::is_favorable_mining_site;
pub use self::geometry::is_land;
pub use self::geometry::is_mobile;
pub use self::geometry::is_water;
pub use self::geometry::kept_footprint_ore;
pub use self::geometry::kept_ore;
pub use self::geometry::map_index;
pub use self::geometry::march_cost_half;
pub use self::geometry::ore_of_kind;
pub use self::geometry::ore_window;
pub use self::geometry::reach;
pub use self::geometry::reaches_surface;
pub use self::geometry::ring;
pub use self::geometry::surface_of;
pub use self::geometry::turns;
pub use self::geometry::unit_blocks;
pub use self::geometry::unit_exit_ring;
pub use self::geometry::unit_flags_for;
pub use self::geometry::unit_on_cell;
pub use self::geometry::unit_value;
pub use self::geometry::window_4x4;
pub use self::geometry::MINING_SITE_FLOOR;
pub use self::scoring::best_build_site;
pub use self::scoring::best_build_site_with;
pub use self::scoring::best_mine_site;
pub use self::scoring::best_mine_site_for;
pub use self::scoring::best_mine_site_for_with;
pub use self::scoring::build_site_score;
pub use self::scoring::build_site_score_with_weights;
pub use self::scoring::connectivity;
pub use self::scoring::covering_sites;
pub use self::scoring::is_builder;
pub use self::scoring::is_building;
pub use self::scoring::is_key_facility;
pub use self::scoring::is_producer;
pub use self::scoring::is_quad;
pub use self::scoring::mine_covers;
pub use self::scoring::mine_site_score;
pub use self::scoring::mine_site_score_with_ore;
pub use self::scoring::mine_site_score_with_ore_and_weights;
pub use self::scoring::mine_site_score_with_weights;
pub use self::scoring::near_own_building;
pub use self::scoring::site_still_usable;
pub use self::scoring::target_features;
pub use self::scoring::target_priority;
pub use self::scoring::target_score;
pub use self::scoring::target_score_with_weights;
pub use self::scoring::target_worth;
pub use self::scoring::unit_footprint;
pub use self::scoring::BUILD_WEIGHT_CONNECTIVITY;
pub use self::scoring::MINE_WEIGHT_FLAT;
pub use self::scoring::MINE_WEIGHT_ORE;
pub use self::scoring::SITE_SEARCH_RADIUS;
pub use self::scoring::SITE_WEIGHT_HUB;
pub use self::scoring::SITE_WEIGHT_THREAT;
pub use self::scoring::TARGET_WEIGHT_DAMAGE;
pub use self::scoring::TARGET_WEIGHT_DISTANCE;
pub use self::scoring::TARGET_WEIGHT_PRIORITY;
pub use self::scoring::TARGET_WEIGHT_WORTH;
