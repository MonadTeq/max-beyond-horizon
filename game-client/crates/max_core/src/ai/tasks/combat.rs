//! Combat: `TaskAttack`, `TaskKillUnit`, `TaskFrontalAttack`, `TaskWaitToAttack`,
//! `TaskSupportAttack`, `TaskAttackReserve`, `TaskDefenseReserve`,
//! `TaskEscort`, `TaskRetreat`.
//!
//! Oracle: `taskattack.cpp/.hpp`, `taskkillunit.cpp/.hpp`,
//! `taskfrontalattack.cpp/.hpp`, `taskwaittoattack.cpp/.hpp`,
//! `tasksupportattack.cpp/.hpp`, `taskattackreserve.cpp/.hpp`,
//! `taskdefensereserve.cpp/.hpp`, `taskescort.cpp/.hpp`,
//! `taskretreat.cpp/.hpp`, `aiattack.cpp` (attack decisions — the module
//! [`crate::ai::attack`]).
//!
//! # What is ported
//!
//! * `TaskAttack`: `target_team`/`op_state`/`primary_targets`/
//!   `secondary_targets`, `Init`, `BeginTurn`, `EndTurn`, `AddUnit`,
//!   `IsUnitUsable`, `Execute`, `RemoveSelf`, `RemoveUnit`, `ChildComplete`,
//!   `ExchangeOperator` (structurally), `GetCautionLevel`.
//! * `TaskKillUnit`: `spotted_unit`, `units`, `unit_damages`,
//!   `required_damage`, `weight_table`, `seek_target`, `recruit_turn`;
//!   `GetProjectedDamage`, `IsUnitSuitable`, `BeginTurn`, `EndTurn`,
//!   `Execute`, `EventUnitDestroyed`, `EventEnemyUnitSpotted`,
//!   `HoldRecruitsThisTurn`.
//! * `TaskWaitToAttack`: `Init`, `EndTurn`, `CheckReactions`, `IsThinking`.
//! * `TaskRetreat`: searching a safe cell by the damage map
//!   (`Ai_IsDangerousLocation`/`GetDamagePotentialMap`) and `TaskMove` to it.
//! * `TaskAttack` merging (`AssessEnemyUnits` → `CopyTargets`/`Finish`) and
//!   `TaskSupportAttack` (supply/repair gathering, the >5-target spawn and the
//!   group follow-up) are ported.
//! * `TaskFrontalAttack`, `TaskAttackReserve`, `TaskDefenseReserve`,
//!   `TaskEscort` — life cycle and orders; their internal heuristics (transport
//!   maps, defense sectors, `TransporterMap`) are reduced to deterministic
//!   site/unit selection (see notes in the functions).

use crate::enums::{unit_flags, CautionLevel, Opponent, UnitOrder, UnitOrderState, UnitType};
use crate::geo::Point;
use crate::team::TeamId;
use crate::unit::{UnitId, UnitInfo, UnitListKind};

use super::{attack_state, TaskCtx, TaskKind, UnitDamage};
use crate::ai::attack;
use crate::ai::task::{
    TaskHeader, TASK_PRIORITY_ATTACK_DEFAULT, TASK_PRIORITY_ATTACK_MOBILE,
    TASK_PRIORITY_ATTACK_PRIORITY_TARGET, TASK_PRIORITY_ESCORT, TASK_PRIORITY_FOLLOW_ATTACK,
    TASK_PRIORITY_FOLLOW_DEFENSE, TASK_PRIORITY_MASK, TASK_PRIORITY_REPAIR,
    TASK_PRIORITY_SUPPORT_ATTACK, TASK_TYPE_OBTAIN_UNITS,
};

mod attack_assessment;
mod attack_land_sea;
mod attack_leadership;
mod attack_lifecycle;
mod attack_reserve;
mod attack_targets;
mod common;
mod defense_manager;
mod defense_reserve;
mod dispatch;
mod dispatch_events;
mod frontal_attack;
mod kill_unit;
mod minor_tasks;
mod support_attack;

pub(crate) use self::attack_assessment::attack_assess_enemy_units;
pub(crate) use self::attack_assessment::attack_evaluate_readiness;
pub(crate) use self::attack_land_sea::attack_evaluate_land_attack;
pub(crate) use self::attack_leadership::attack_determine_leader;
pub(crate) use self::attack_leadership::attack_is_attack_under_control;
pub(crate) use self::attack_leadership::attack_move_units;
pub(crate) use self::attack_lifecycle::attack_add_unit;
pub(crate) use self::attack_lifecycle::attack_begin_turn;
pub(crate) use self::attack_lifecycle::attack_copy_targets;
pub(crate) use self::attack_lifecycle::attack_end_turn;
pub(crate) use self::attack_lifecycle::attack_finish;
pub(crate) use self::attack_lifecycle::attack_is_unit_usable;
pub(crate) use self::attack_lifecycle::attack_move_combat_unit;
pub(crate) use self::attack_lifecycle::attack_remove_kill_task;
pub(crate) use self::attack_lifecycle::is_unit_transferable;
pub(crate) use self::attack_lifecycle::kill_unit_is_unit_usable;
pub(crate) use self::attack_reserve::attack_reserve_add_unit;
pub(crate) use self::attack_reserve::attack_reserve_chase_attacker;
pub(crate) use self::attack_reserve::attack_reserve_end_turn;
pub(crate) use self::attack_reserve::attack_reserve_execute;
pub(crate) use self::attack_reserve::attack_reserve_is_unit_usable;
pub(crate) use self::attack_reserve::support_attack_is_unit_usable;
pub(crate) use self::attack_targets::attack_choose_first_target;
pub(crate) use self::attack_targets::attack_choose_initial_target;
pub(crate) use self::attack_targets::attack_create_kill_task;
pub(crate) use self::attack_targets::attack_current_target;
pub(crate) use self::attack_targets::attack_is_any_target_in_range;
pub(crate) use self::attack_targets::attack_is_recon_unit_available;
pub(crate) use self::attack_targets::attack_is_recon_unit_usable;
pub(crate) use self::attack_targets::attack_is_target_group_in_sight;
pub(crate) use self::attack_targets::attack_is_within_attack_range;
pub(crate) use self::attack_targets::attack_safe_distances;
pub(crate) use self::attack_targets::attack_target_within_range;
pub(crate) use self::attack_targets::kill_unit_target_from_world;
pub(crate) use self::common::get_projected_damage;
pub(crate) use self::common::is_attack_share_left;
pub(crate) use self::common::is_unit_suitable;
pub(crate) use self::common::kill_unit_find_valid_types;
pub(crate) use self::common::kill_unit_record_damage;
pub(crate) use self::common::kill_unit_target;
pub(crate) use self::common::kill_unit_total_projected_damage;
pub(crate) use self::common::kill_unit_update_demand;
pub(crate) use self::common::spotted_target;
pub(crate) use self::common::spotted_target_for_ai;
pub(crate) use self::defense_manager::defense_reserve_new;
pub use self::defense_manager::DefenseManager;
pub use self::defense_manager::DEFENSE_TYPE_ADVANCED_LAND;
pub use self::defense_manager::DEFENSE_TYPE_ADVANCED_SEA;
pub use self::defense_manager::DEFENSE_TYPE_BASIC_LAND;
pub use self::defense_manager::DEFENSE_TYPE_BASIC_SEA;
pub use self::defense_manager::DEFENSE_TYPE_LAND_ANTIAIR;
pub use self::defense_manager::DEFENSE_TYPE_LAND_STEALTH;
pub use self::defense_manager::DEFENSE_TYPE_SEA_ANTIAIR;
pub use self::defense_manager::DEFENSE_TYPE_SEA_STEALTH;
pub use self::defense_manager::GOAL_PERCENT;
pub use self::defense_manager::TASK_DEFENSE_MANAGER_COUNT;
pub(crate) use self::defense_reserve::defense_reserve_add_unit;
pub(crate) use self::defense_reserve::defense_reserve_end_turn;
pub(crate) use self::defense_reserve::defense_reserve_is_unit_usable;
pub(crate) use self::defense_reserve::defense_reserve_remove_unit;
pub use self::defense_reserve::defense_reserve_units;
pub use self::dispatch::add_unit;
pub use self::dispatch::begin_turn;
pub use self::dispatch::child_complete;
pub use self::dispatch::end_turn;
pub use self::dispatch::execute;
pub use self::dispatch::init;
pub use self::dispatch::remove_self;
pub use self::dispatch::remove_unit;
pub(crate) use self::dispatch_events::attack_caution_level;
pub use self::dispatch_events::check_reactions;
pub use self::dispatch_events::event_cargo_transfer;
pub use self::dispatch_events::event_enemy_unit_spotted;
pub use self::dispatch_events::event_unit_destroyed;
pub use self::dispatch_events::event_unit_loaded;
pub use self::dispatch_events::event_unit_unloaded;
pub use self::dispatch_events::exchange_operator;
pub use self::dispatch_events::move_finished;
pub(crate) use self::frontal_attack::frontal_attack_begin_turn;
pub(crate) use self::frontal_attack::frontal_attack_end_turn;
pub(crate) use self::frontal_attack::frontal_attack_execute;
pub(crate) use self::frontal_attack::frontal_attack_init;
pub(crate) use self::frontal_attack::frontal_attack_move_finished;
pub(crate) use self::kill_unit::kill_unit_add_unit;
pub(crate) use self::kill_unit::kill_unit_begin_turn;
pub(crate) use self::kill_unit::kill_unit_child_complete;
pub(crate) use self::kill_unit::kill_unit_end_turn;
pub(crate) use self::kill_unit::kill_unit_event_enemy_spotted;
pub(crate) use self::kill_unit::kill_unit_event_unit_destroyed;
pub(crate) use self::kill_unit::kill_unit_execute;
pub(crate) use self::kill_unit::kill_unit_remove_unit;
pub(crate) use self::minor_tasks::escort_end_turn;
pub(crate) use self::minor_tasks::retreat_run;
pub(crate) use self::minor_tasks::wait_to_attack_init;
pub(crate) use self::minor_tasks::wait_to_attack_run;
pub(crate) use self::support_attack::support_attack_add_reminders;
pub(crate) use self::support_attack::support_attack_add_unit;
pub(crate) use self::support_attack::support_attack_begin_turn;
pub(crate) use self::support_attack::support_attack_end_turn;
pub(crate) use self::support_attack::support_attack_execute;
pub(crate) use self::support_attack::support_attack_move_finished;
pub(crate) use self::support_attack::support_attack_remove_self;
pub(crate) use self::support_attack::support_attack_remove_unit;

#[cfg(test)]
#[path = "combat_tests.rs"]
mod tests;
