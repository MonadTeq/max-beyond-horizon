//! Reaction checks of computer teams and units.
//! Split from `task_manager` under HR-2.2; behaviour-neutral.

use super::*;

impl TaskManager {
    /// `TaskManager_IsReadyToReact` (`task_manager.cpp:198`).
    pub(crate) fn is_ready_to_react(world: &GameState, unit: UnitId) -> bool {
        let Some(info) = world.unit(unit) else {
            return false;
        };

        world.is_active_turn(info.team)
            && info.speed > 0
            && task_is_ready_to_take_orders(world, unit)
    }
    /// `TaskManager::CheckComputerReactions` (`task_manager.cpp:143`).
    pub(crate) fn check_computer_reactions(&mut self, world: &mut GameState) {
        tracy_zone!("TaskManager::check_computer_reactions");

        if world.play_mode == crate::enums::PlayMode::Unknown {
            return;
        }

        let active_team_computer =
            world.teams[world.active_turn_team.0 as usize].team_type == TeamKind::Computer;

        if world.play_mode != crate::enums::PlayMode::TurnBased || active_team_computer {
            let ids: Vec<u32> = self.tasks.iter().map(|task| task.id).collect();

            for task_id in ids {
                let Some(team) = self.task(task_id).map(|task| task.team) else {
                    continue;
                };

                if world.is_active_turn(team) && self.task_check_reactions(world, task_id) {
                    return;
                }
            }

            if world.ai.reaction_state == crate::ai::AiReactionState::Idle {
                let awaiting = std::mem::take(&mut self.units_awaiting_reaction);

                for unit in awaiting {
                    let finished = world
                        .unit(unit)
                        .map(|info| {
                            info.hits == 0
                                || world.teams[info.team.0 as usize].team_type != TeamKind::Computer
                                || Self::is_ready_to_react(world, unit)
                        })
                        .unwrap_or(true);

                    if finished {
                        self.append_reminder(world, Reminder::Retreat { unit }, true);
                    } else {
                        self.units_awaiting_reaction.push(unit);
                    }
                }
            }
        }
    }
    /// `TaskManager::CheckUnitReaction` (`task_manager.cpp:173`).
    pub(crate) fn check_unit_reaction(&mut self, world: &mut GameState, unit: UnitId) {
        let Some(info) = world.unit(unit).cloned() else {
            return;
        };

        let is_computer = world.teams[info.team.0 as usize].team_type == TeamKind::Computer;

        if info.hits > 0 && is_computer {
            if Self::is_ready_to_react(world, unit) {
                if let Some(mut info) = world.unit(unit).cloned() {
                    info.ai_state_bits &= !crate::enums::AI_STATE_RETREAT_REMINDER;
                    world.write_unit(unit, info);
                }

                let caution = crate::ai::ai_determine_caution_level(world, unit);

                match self.unit_task(unit) {
                    Some(task_id) => {
                        crate::ai::task::task_retreat_from_danger(
                            self, world, task_id, unit, caution,
                        );
                    }
                    None => {
                        crate::ai::task::task_retreat_if_necessary(
                            self, world, None, unit, caution,
                        );
                    }
                }
            } else {
                self.units_awaiting_reaction.push(unit);
            }
        } else if let Some(mut info) = world.unit(unit).cloned() {
            info.ai_state_bits &= !crate::enums::AI_STATE_RETREAT_REMINDER;
            world.write_unit(unit, info);
        }
    }
    /// `TaskManager::EnqueueUnitForReactionCheck` (`task_manager.cpp:232`).
    pub(crate) fn enqueue_unit_for_reaction_check(&mut self, world: &mut GameState, unit: UnitId) {
        let Some(info) = world.unit(unit) else {
            return;
        };

        if info.ai_state_bits & crate::enums::AI_STATE_RETREAT_REMINDER != 0 {
            return;
        }

        if info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_SPEED)
            > 0
        {
            self.append_reminder(world, Reminder::Retreat { unit }, true);
        }
    }
    /// `TaskManager::CollectPotentialAttackTargets` (`task_manager.cpp:202`).
    pub(crate) fn collect_potential_attack_targets(&mut self, world: &mut GameState, unit: UnitId) {
        let Some(attacker) = world.unit(unit).cloned() else {
            return;
        };

        if attacker.ammo == 0 {
            return;
        }

        let mut range = attacker
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_RANGE);
        range *= range;

        let target_types = crate::access::valid_attack_target_types(attacker.unit_type);

        if target_types & unit_flags::MOBILE_LAND_UNIT != 0 {
            let ids: Vec<UnitId> = world.unit_list(UnitListKind::MobileLandSea).to_vec();
            for other_id in ids {
                let Some(other) = world.unit(other_id) else {
                    continue;
                };
                if other.team != attacker.team
                    && other.is_visible_to_team(attacker.team)
                    && world.teams[other.team.0 as usize].team_type == TeamKind::Computer
                    && crate::access::squared_distance(other.grid, attacker.grid) <= range
                {
                    self.enqueue_unit_for_reaction_check(world, other_id);
                }
            }
        }

        if target_types & unit_flags::MOBILE_AIR_UNIT != 0 {
            let ids: Vec<UnitId> = world.unit_list(UnitListKind::MobileAir).to_vec();
            for other_id in ids {
                let Some(other) = world.unit(other_id) else {
                    continue;
                };
                if other.team != attacker.team
                    && other.is_visible_to_team(attacker.team)
                    && world.teams[other.team.0 as usize].team_type == TeamKind::Computer
                    && crate::access::squared_distance(other.grid, attacker.grid) <= range
                {
                    self.enqueue_unit_for_reaction_check(world, other_id);
                }
            }
        }
    }
    /// `TaskManager::RemoveDestroyedUnit` (`task_manager.cpp:613`).
    pub(crate) fn remove_destroyed_unit(&mut self, world: &mut GameState, unit: UnitId) {
        self.units_awaiting_reaction.retain(|id| *id != unit);

        let ids: Vec<u32> = self.tasks.iter().map(|task| task.id).collect();
        for task_id in ids {
            self.task_event_unit_destroyed(world, task_id, unit);
        }

        self.unit_tasks.retain(|(id, _)| *id != unit);
    }
    /// `TaskManager::AddSpottedUnit` (`task_manager.cpp:619`).
    pub(crate) fn add_spotted_unit(&mut self, world: &mut GameState, unit: UnitId) {
        let ids: Vec<u32> = self.tasks.iter().map(|task| task.id).collect();
        for task_id in ids {
            self.task_event_enemy_unit_spotted(world, task_id, unit);
        }
    }
}
