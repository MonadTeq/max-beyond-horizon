//! Attack decisions — a port of `aiattack.cpp`.
//!
//! Oracle: `origins/max-cpp-port/src/aiattack.cpp/.hpp`:
//! `AiAttack_GetTargetValue`, `AiAttack_GetReach`, `AiAttack_IsWithinReach`,
//! `AiAttack_IsValidSabotageTarget`, `AiAttack_ProcessAttack`,
//! `AiAttack_CanAttack`, `AiAttack_GetAttackPotential`,
//! `AiAttack_SetAttackTargetCooldown`, `AiAttack_EvaluateAttack`,
//! `AiAttack_SelectTargetToAttack`, `AiAttack_GetTargetFlags`,
//! `AiAttack_GetTargetWorth`, `AiAttack_IsPriorityTarget`,
//! `AiAttack_EstimateAttackValue`, `AiAttack_IsAttackProfitable`,
//! `AiAttack_DecideDesperationAttack`, `AiAttack_FindAttackSupport`,
//! `AiAttack_ChooseSiteForAttacker`, `AiAttack_ChooseSiteToSabotage`.
//!
//! # RNG order
//!
//! `AiAttack_EvaluateAttack` consumes `Randomizer_Generate(2)` (the "consider
//! target cooldown" flag), `AiAttack_ProcessAttack` for the saboteur —
//! `Randomizer_Generate(101)` (stealth roll). Both calls are at the same
//! places as in C++, in the same order (DESIGN §4.3).
//!
//! # Simplifications
//!
//! * `TransporterMap` (`ChooseSiteForAttacker`, `mode = true`) is not ported:
//!   reachability is checked by `Access_IsAccessible` (P5) without transports;
//! * `AiPlayer_TerrainDistanceField->GetMinimumRange` is replaced by the Euclidean
//!   distance on the map (P5 `TerrainDistanceField` is not set up in the crate);
//! * `Ai_FindAttackSupport` iterates units in list order
//!   `MobileAir` → `MobileLandSea`, as in C++.

use crate::enums::{CautionLevel, UnitOrder, UnitOrderState, UnitType};
use crate::game::GameState;
use crate::geo::Point;
use crate::unit::{UnitId, UnitInfo, UnitListKind};

use super::task::{
    task_is_adjacent, task_is_ready_to_take_orders, task_is_unit_doomed_to_destruction,
    task_retreat_if_necessary, TASK_PRIORITY_EMERGENCY,
};
use super::task_manager::TaskManager;
use super::tasks::{TaskCtx, TaskKind};
use super::AiReactionState;
mod attack_assault;
mod attack_capability;
mod attack_evaluation;
mod attack_order;
mod target_value;

pub(crate) use self::attack_assault::evaluate_assault;
pub(crate) use self::attack_capability::can_attack;
pub(crate) use self::attack_capability::get_attack_potential;
pub(crate) use self::attack_capability::is_valid_sabotage_target;
pub(crate) use self::attack_capability::select_target_to_attack;
pub(crate) use self::attack_capability::set_attack_target_cooldown;
pub(crate) use self::attack_evaluation::decide_desperation_attack;
pub(crate) use self::attack_evaluation::evaluate_attack;
pub use self::attack_evaluation::evaluate_attack_ctx;
pub use self::attack_evaluation::EMERGENCY_PRIORITY;
pub(crate) use self::attack_order::append_wait_to_attack;
pub(crate) use self::attack_order::choose_site_for_attacker;
pub(crate) use self::attack_order::choose_site_to_sabotage;
pub(crate) use self::attack_order::find_attack_support;
pub(crate) use self::attack_order::process_attack;
pub use self::target_value::estimate_attack_value;
pub use self::target_value::get_reach;
pub(crate) use self::target_value::get_target_flags;
pub use self::target_value::get_target_value;
pub(crate) use self::target_value::is_attack_profitable;
pub(crate) use self::target_value::is_attack_profitable_with;
pub(crate) use self::target_value::is_priority_target;
pub(crate) use self::target_value::is_within_reach;

/// `AiAttack_IsReadyToMove` (`aiattack.cpp:1240`).
pub(crate) fn is_ready_to_move(unit: &UnitInfo) -> bool {
    unit.orders == UnitOrder::Move && unit.state != UnitOrderState::ExecutingOrder
}
