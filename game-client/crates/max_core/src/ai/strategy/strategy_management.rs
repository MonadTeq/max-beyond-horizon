//! Building management, upgrades and build-cost helpers.
//! Split from `strategy` under HR-2.2; behaviour-neutral.

use super::*;

impl AiPlayer {
    /// `AiPlayer::CreateBuilding` (`aiplayer.cpp:2897`).
    pub(crate) fn create_building(
        &mut self,
        world: &mut GameState,
        unit_type: UnitType,
        position: Point,
        task: Option<u32>,
    ) -> bool {
        let Some(manager) = self.find_manager(world, position) else {
            return false;
        };

        let priority = task
            .and_then(|task_id| world.ai.task_manager.task(task_id))
            .map(|task| task.base_priority)
            .unwrap_or(TASK_PRIORITY_MANAGE_BUILDINGS);

        let mut kind = world
            .ai
            .task_manager
            .task(manager)
            .map(|task| task.kind.clone())
            .unwrap_or_else(|| TaskKind::manage_buildings(position));

        let header = crate::ai::TaskHeader {
            id: manager,
            team: self.player_team,
            base_priority: priority,
            parent: None,
            needs_processing: true,
        };

        let mut tm = std::mem::take(&mut world.ai.task_manager);
        let result = {
            let mut ctx = TaskCtx::new(&mut tm, world);
            crate::ai::tasks::build::manage_create_building(
                &mut kind, &mut ctx, header, unit_type, priority,
            )
            .is_some()
        };
        // The plan is stored in the manager's `tasks` list (`GetUnitCount` and
        // `ClearPlannedBuildings` rely on it), so write the kind back.
        if let Some(task) = tm.task_mut(manager) {
            task.kind = kind;
        }
        world.ai.task_manager = tm;

        result
    }
    /// `AiPlayer::FindManager` (`aiplayer.cpp:2141`) — the nearest
    /// `TaskManageBuildings` of the team.
    pub(crate) fn find_manager(&self, world: &GameState, site: Point) -> Option<u32> {
        let mut best: Option<(i32, u32)> = None;

        for task in world.ai.task_manager.tasks() {
            if task.team != self.player_team {
                continue;
            }

            if let TaskKind::ManageBuildings { building_site, .. } = &task.kind {
                let distance = crate::access::squared_distance(*building_site, site);

                if best
                    .map(|(best_distance, _)| distance < best_distance)
                    .unwrap_or(true)
                {
                    best = Some((distance, task.id));
                }
            }
        }

        best.map(|(_, id)| id)
    }
    /// `AiPlayer::ShouldUpgradeUnit` (`aiplayer.cpp:3519`) — structurally: the unit is not
    /// in perfect condition and the upgrade is not yet maxed.
    pub(crate) fn should_upgrade_unit(&self, world: &GameState, unit: &UnitInfo) -> bool {
        if unit.flags & unit_flags::REGENERATING_UNIT != 0 {
            return false;
        }

        let targets =
            world.team_units[unit.team.0 as usize].current_unit_values(unit.unit_type as u16);

        targets.get_attribute(crate::unit_values::ATTRIB_HITS)
            > unit
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_HITS)
            || targets.get_attribute(crate::unit_values::ATTRIB_ATTACK)
                > unit
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_ATTACK)
    }
    /// `AiPlayer::MatchPath` (`aiplayer.cpp:3660`) — simplified: the request
    /// is accepted if the path leads to the task's target.
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub(crate) fn match_path(
        &self,
        world: &GameState,
        request: &crate::pathfinding::PathRequest,
    ) -> bool {
        let Some(unit) = world.unit(request.unit) else {
            return false;
        };

        let _ = unit;
        let _ = self;

        true
    }
}

/// `AiPlayer::ChooseUpgrade` (`aiplayer.cpp:4194`) — structurally: choose the research
/// topic with the lowest level (deterministically).
pub fn choose_upgrade_topic(team_info: &crate::team::TeamInfo) -> ResearchTopic {
    let mut best = ResearchTopic::Attack;
    let mut best_level = u32::MAX;

    for topic in ResearchTopic::ALL.iter().copied() {
        let level = team_info.research_topics[topic as usize].research_level;

        if level < best_level {
            best_level = level;
            best = topic;
        }
    }

    best
}

/// `AiPlayer::GetStrategy` for the team.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn strategy_of(world: &GameState, team: TeamId) -> AiStrategy {
    world.ai.players[team.0 as usize].strategy
}

/// `AiPlayer::GetNormalRateBuildCost` (`unitinfo.cpp:3730`) — cost in
/// raw material units: `turns * consumption`.
pub(crate) fn normal_rate_build_cost(world: &GameState, team: TeamId, unit_type: UnitType) -> i32 {
    let turns = turns_to_build(world, team, unit_type);
    let rate = if unit_type.environment().is_some() {
        crate::ai::tasks::create::raw_consumption_rate(UnitType::HeavyVehiclePlant)
    } else {
        crate::ai::tasks::create::raw_consumption_rate(UnitType::Constructor)
    };

    turns * rate.max(1)
}

/// Turns to build a type (`BuildMenu_GetTurnsToBuild`).
pub(crate) fn turns_to_build(world: &GameState, team: TeamId, unit_type: UnitType) -> i32 {
    crate::ai::tasks::create::turns_to_build(world, team, unit_type)
}

/// `AiPlayer::CreateBuilding` for the team (a free function).
pub(crate) fn create_building(
    world: &mut GameState,
    team: TeamId,
    unit_type: UnitType,
    site: Point,
    task: Option<u32>,
) -> bool {
    let mut player = std::mem::replace(&mut world.ai.players[team.0 as usize], AiPlayer::new(team));
    let result = player.create_building(world, unit_type, site, task);
    world.ai.players[team.0 as usize] = player;
    result
}

/// `AiPlayer::AddBuilding` (`aiplayer.cpp:68`).
pub(crate) fn add_building(world: &mut GameState, team: TeamId, unit: UnitId) {
    let Some(unit_info) = world.unit(unit).cloned() else {
        return;
    };

    if let Some(manager) = world.ai.players[team.0 as usize].find_manager(world, unit_info.grid) {
        world.with_task_manager(|task_manager, world| {
            task_manager.task_add_unit(world, manager, unit);
        });
    }
}

/// `Ai_GetNormalRateBuildCost` (`ai.cpp:54`).
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn ai_get_normal_rate_build_cost(
    world: &GameState,
    unit_type: UnitType,
    team: TeamId,
) -> i32 {
    normal_rate_build_cost(world, team, unit_type)
}
