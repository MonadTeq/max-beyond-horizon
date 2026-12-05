//! Military value, attack task slots and projected damage.
//! Split from `strategy` under HR-2.2; behaviour-neutral.

use super::*;

/// `AiPlayer::AttackTaskLimitMin`.
pub const ATTACK_TASK_LIMIT_MIN: i32 = 3;

/// `AiPlayer::AttackTaskLimitMax`.
pub const ATTACK_TASK_LIMIT_MAX: i32 = 8;

/// `AiPlayer::AttackValue`.
pub const ATTACK_VALUE: i32 = 600;

impl AiPlayer {
    // -----------------------------------------------------------------------
    // Military value and attacks
    // -----------------------------------------------------------------------

    /// `AiPlayer::GetMilitaryValue` (`aiplayer.cpp:242`).
    pub(crate) fn get_military_value(&self, world: &GameState) -> i32 {
        let mut result = 0;

        for kind in [UnitListKind::MobileLandSea, UnitListKind::MobileAir] {
            for id in world.unit_list(kind) {
                let Some(unit) = world.unit(*id) else {
                    continue;
                };

                if unit.team == self.player_team
                    && unit.hits > 0
                    && unit
                        .base_values
                        .get_attribute(crate::unit_values::ATTRIB_ATTACK)
                        > 0
                {
                    result += normal_rate_build_cost(world, unit.team, unit.unit_type);
                }
            }
        }

        result
    }
    /// `AiPlayer::UpdatePriorityTasks` (`aiplayer.cpp:258`).
    pub(crate) fn update_priority_tasks(&mut self, world: &mut GameState) {
        let military_value = self.get_military_value(world);
        let task_limit = ((military_value + ATTACK_VALUE - 1) / ATTACK_VALUE)
            .clamp(ATTACK_TASK_LIMIT_MIN, ATTACK_TASK_LIMIT_MAX);

        self.attack_value_share = ATTACK_VALUE.max((2 * military_value) / task_limit.max(1));
        self.attack_tasks = vec![None; task_limit as usize];

        let ids: Vec<u32> = world
            .ai
            .task_manager
            .tasks()
            .iter()
            .filter(|task| {
                task.team == self.player_team
                    && task.get_type() == crate::ai::task::TASK_TYPE_ATTACK
            })
            .map(|task| task.id)
            .collect();

        for task_id in ids {
            let Some(task) = world.ai.task_manager.task(task_id) else {
                continue;
            };

            let task_priority = task.base_priority;
            let mut index = 0;

            while index < task_limit
                && self.attack_tasks[index as usize]
                    .and_then(|slot| world.ai.task_manager.task(slot))
                    .map(|slot| slot.compare_priority(world, task_priority) <= 0)
                    .unwrap_or(false)
            {
                index += 1;
            }

            if index == task_limit {
                world.ai_task_remove_self(task_id);
            } else {
                if let Some(last) = self.attack_tasks[(task_limit - 1) as usize] {
                    world.ai_task_remove_self(last);
                }

                let mut slot = task_limit - 1;
                while slot > index {
                    self.attack_tasks[slot as usize] = self.attack_tasks[(slot - 1) as usize];
                    slot -= 1;
                }

                self.attack_tasks[index as usize] = Some(task_id);
            }
        }
    }
    /// `AiPlayer::DetermineAttack` (`aiplayer.cpp:194`).
    pub(crate) fn determine_attack(
        &mut self,
        world: &mut GameState,
        spotted_index: u32,
        mut task_priority: u16,
    ) {
        let already_tasked = self
            .spotted_units
            .get(spotted_index as usize)
            .map(|spotted| spotted.task.is_some())
            .unwrap_or(true);

        if already_tasked {
            return;
        }

        // `AiPlayer::BeginTurn` temporarily removes the player from
        // `world.ai.players` (see `GameState::ai_begin_turn`), so the spotted
        // units must be read from `self`, not from the world-side player slot.
        let Some((target_id, position, target_type)) = self
            .spotted_units
            .get(spotted_index as usize)
            .and_then(|spotted| {
                let unit_id = spotted.unit?;
                let info = world.unit(unit_id)?;
                Some((unit_id, spotted.last_position, info.unit_type))
            })
        else {
            return;
        };

        let Some(target) = world.unit(target_id).cloned() else {
            return;
        };

        if task_priority > TASK_PRIORITY_ATTACK_MOBILE
            && crate::ai::attack::is_priority_target(world, &target, self.player_team)
        {
            task_priority = TASK_PRIORITY_ATTACK_PRIORITY_TARGET;
        }

        let target_flags =
            crate::ai::attack::get_target_flags(world, None, &target, self.player_team) as u16;
        let target_task_priority = target_flags
            .wrapping_add(task_priority)
            .wrapping_add(crate::ai::task::TASK_PRIORITY_OFFSET_CENSUS_SLACK);

        let task_limit = self.attack_tasks.len() as i32;

        let mut task_index = 0;
        while task_index < task_limit && self.attack_tasks[task_index as usize].is_some() {
            task_index += 1;
        }

        if task_index == task_limit {
            task_index -= 1;
            while task_index >= 0
                && self.attack_tasks[task_index as usize]
                    .and_then(|slot| world.ai.task_manager.task(slot))
                    .map(|slot| slot.compare_priority(world, target_task_priority) <= 0)
                    .unwrap_or(false)
            {
                task_index -= 1;
            }
        }

        if task_index < 0 {
            return;
        }

        if let Some(previous) = self.attack_tasks[task_index as usize] {
            world.ai_task_remove_self(previous);
        }

        let kind = TaskKind::attack(target.team, position, Some(spotted_index));
        let task_id = world.ai_append_task(self.player_team, None, task_priority, kind);

        self.attack_tasks[task_index as usize] = Some(task_id);

        if let Some(spot) = self.spotted_units.get_mut(spotted_index as usize) {
            spot.task = Some(task_id);
        }

        let _ = target_type;
    }
    /// `AiPlayer::GetTotalProjectedDamage` (`aiplayer.cpp:531`).
    pub(crate) fn get_total_projected_damage(
        world: &GameState,
        unit: &UnitInfo,
        caution_level: CautionLevel,
        team: TeamId,
        kind: UnitListKind,
    ) -> i32 {
        let mut result = 0;

        for id in world.unit_list(kind) {
            let Some(other) = world.unit(*id) else {
                continue;
            };
            if other.team == team {
                result += get_projected_damage(world, other, unit, caution_level);
            }
        }

        result
    }
    /// `AiPlayer::GetPredictedAttack` (`aiplayer.cpp:3307`).
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub(crate) fn get_predicted_attack(
        &self,
        world: &GameState,
        unit: &UnitInfo,
        caution: CautionLevel,
    ) -> i32 {
        Self::get_total_projected_damage(
            world,
            unit,
            caution,
            self.player_team,
            UnitListKind::MobileLandSea,
        ) + Self::get_total_projected_damage(
            world,
            unit,
            caution,
            self.player_team,
            UnitListKind::MobileAir,
        )
    }
}

// ---------------------------------------------------------------------------
// Free `AiPlayer_*` functions
// ---------------------------------------------------------------------------

/// `AiPlayer_CalculateProjectedDamage` (`aiplayer.cpp`): the damage the target
/// will deal back to a friendly unit.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn calculate_projected_damage(
    world: &GameState,
    friendly: &UnitInfo,
    enemy: &UnitInfo,
    caution_level: CautionLevel,
) -> i32 {
    let _ = caution_level;

    if !crate::access::is_valid_attack_target(world, enemy, friendly) {
        return 0;
    }

    let rounds = enemy
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS);
    let damage = crate::combat::get_attack_damage(enemy, friendly, 0);

    rounds * damage
}

/// `AiPlayer_GetProjectedDamage` — expected damage from `friendly` to `enemy`.
pub(crate) fn get_projected_damage(
    world: &GameState,
    friendly: &UnitInfo,
    enemy: &UnitInfo,
    caution_level: CautionLevel,
) -> i32 {
    let _ = caution_level;

    if !crate::access::is_valid_attack_target(world, friendly, enemy) {
        return 0;
    }

    let rounds = friendly
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS);
    let damage = crate::combat::get_attack_damage(friendly, enemy, 0);

    rounds * damage
}

/// `AiPlayer::GetPredictedAttack` for the team.
pub(crate) fn get_predicted_attack(
    world: &GameState,
    unit: &UnitInfo,
    caution_level: CautionLevel,
) -> i32 {
    AiPlayer::get_total_projected_damage(
        world,
        unit,
        caution_level,
        unit.team,
        UnitListKind::MobileLandSea,
    ) + AiPlayer::get_total_projected_damage(
        world,
        unit,
        caution_level,
        unit.team,
        UnitListKind::MobileAir,
    )
}

/// `AiPlayer::GetDamagePotential` (`aiplayer.cpp:3345`).
pub(crate) fn get_damage_potential(
    world: &GameState,
    team: TeamId,
    unit: &UnitInfo,
    site: Point,
    caution_level: CautionLevel,
) -> i32 {
    if caution_level == CautionLevel::None {
        return 0;
    }

    let map = get_damage_potential_map(world, team, unit, caution_level);

    match map {
        Some(map) => {
            let armor = unit
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_ARMOR);
            map.damage_at(i32::from(site.x), i32::from(site.y))
                + map.shots_at(i32::from(site.x), i32::from(site.y))
                    * (i32::from(map.armor) - armor)
        }
        None => 0,
    }
}

/// `AiPlayer::GetDamagePotentialMap` (`aiplayer.cpp:3312`) — damage map for
/// the unit risk type and caution level.
pub(crate) fn get_damage_potential_map(
    world: &GameState,
    team: TeamId,
    unit: &UnitInfo,
    caution_level: CautionLevel,
) -> Option<ThreatMap> {
    let risk_level = ThreatMap::get_risk_level_for_type(unit.unit_type);
    let mut map = build_threat_map(world, team, risk_level, caution_level);

    map.update(
        unit.base_values
            .get_attribute(crate::unit_values::ATTRIB_ARMOR),
    );

    Some(map)
}
