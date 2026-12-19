//! Task creation and lookup for units and buildings.
//! Split from `task_manager` under HR-2.2; behaviour-neutral.

use super::*;

impl TaskManager {
    // -----------------------------------------------------------------------
    // Production
    // -----------------------------------------------------------------------

    /// `TaskManager::CreateBuilding` (`task_manager.cpp:240`).
    pub(crate) fn create_building(
        &mut self,
        world: &mut GameState,
        unit_type: UnitType,
        team: TeamId,
        site: Point,
        task: u32,
    ) {
        let priority = self.task(task).map(|task| task.base_priority).unwrap_or(0);

        if self.is_unit_needed(world, unit_type, team, priority) {
            crate::ai::strategy::create_building(world, team, unit_type, site, Some(task));
        }
    }
    /// `TaskManager::CreateUnit` (`task_manager.cpp:246`).
    pub(crate) fn create_unit(
        &mut self,
        world: &mut GameState,
        unit_type: UnitType,
        team: TeamId,
        site: Point,
        task: u32,
    ) {
        let priority = self.task(task).map(|task| task.base_priority).unwrap_or(0);

        if self.is_unit_needed(world, unit_type, team, priority) {
            // A builder that by type must build itself
            // (`CONSTRCT`/`MASTER_BUILDER`) is not produced by a factory: the request
            // is cut off, otherwise the chain `TaskCreateUnit → TaskObtainUnits →
            // TaskCreateUnit` would not terminate.
            if crate::ai::tasks::create::builder_type_for(unit_type) == unit_type {
                return;
            }

            let parent = Some(task);
            self.append_task(world, {
                let kind = TaskKind::create_unit(unit_type, site);
                Task::new(0, team, parent, priority, kind)
            });
        }
    }
    /// `TaskManager::IsUnitNeeded` (`task_manager.cpp:51`).
    pub(crate) fn is_unit_needed(
        &mut self,
        world: &GameState,
        unit_type: UnitType,
        team: TeamId,
        task_priority: u16,
    ) -> bool {
        let turns_till_mission_end = task_estimate_turns_till_mission_end(world);
        let current = world.team_units[team.0 as usize].current_unit_values(unit_type as u16);
        let turns_to_build = current.get_attribute(crate::unit_values::ATTRIB_TURNS);

        if turns_till_mission_end < turns_to_build + 5 {
            return false;
        }

        if unit_type == UnitType::Constructor && turns_till_mission_end < 25 {
            return false;
        }

        let list_kind = if !unit_type.is_mobile() {
            UnitListKind::Stationary
        } else {
            UnitListKind::MobileLandSea
        };

        let mut available_count = 0;
        for id in world.unit_list(list_kind) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };
            if unit.team == team && unit.unit_type == unit_type {
                available_count += 1;

                if self.unit_task(*id).is_none() {
                    return false;
                }
            }
        }

        let mut requested_count = 0;
        const CENSUS_SLACK: u16 = TASK_PRIORITY_OFFSET_CENSUS_SLACK;

        for request_id in &self.unit_requests {
            let Some(request) = self.task(*request_id) else {
                continue;
            };
            let count = request.kind.count_instances_of_unit_type(unit_type);

            if request.team == team
                && count > 0
                && request.compare_priority(world, task_priority.wrapping_add(CENSUS_SLACK)) <= 0
            {
                requested_count += count;
            }
        }

        for task in &self.tasks {
            if task.team != team {
                continue;
            }

            let task_type = task.get_type();
            if task_type != TASK_TYPE_CREATE_BUILDING && task_type != TASK_TYPE_CREATE_UNIT {
                continue;
            }

            if task.kind.create_unit_type() != Some(unit_type) {
                continue;
            }

            if task.kind.is_actively_building()
                || task.compare_priority(world, task_priority.wrapping_add(CENSUS_SLACK)) <= 0
            {
                return false;
            }
        }

        if requested_count >= available_count {
            if available_count == 0 {
                return true;
            }

            !crate::ai::task_manager_need_to_reserve_raw_materials(world, team)
        } else {
            false
        }
    }
    // -----------------------------------------------------------------------
    // Assigning tasks to units
    // -----------------------------------------------------------------------

    /// `TaskManager::FindTaskForUnit` (`task_manager.cpp:430`).
    pub(crate) fn find_task_for_unit(&mut self, world: &mut GameState, unit: UnitId) {
        tracy_zone!("TaskManager::find_task_for_unit");

        let Some(info) = world.unit(unit).cloned() else {
            return;
        };

        if world.teams[info.team.0 as usize].team_type != TeamKind::Computer {
            self.remove_unit_tasks(world, unit);
            return;
        }

        let station_ok = info.is_mobile()
            || info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_AMMO)
                != 0
            || matches!(
                info.unit_type,
                UnitType::LightVehiclePlant
                    | UnitType::HeavyVehiclePlant
                    | UnitType::Shipyard
                    | UnitType::AirUnitsPlant
                    | UnitType::TrainingHall
            );

        if !station_ok {
            return;
        }

        if self.unit_task(unit).is_some() || info.hits == 0 {
            return;
        }

        // A unit "in the hold" (factory/transport: `ORDER_IDLE` + `ORDER_STATE_STORE`)
        // receives no tasks: C++ does not see such units in any task-issuing
        // cycle (`GetOrder() != ORDER_IDLE` in `AiPlayer`), and they are brought out by
        // `UnitsManager_ActivateUnit` on the order of `TaskCreateUnit`/`TaskActivate`
        // (`unitinfo.cpp:3489-3520`, `taskcreateunit.cpp:147-155`).
        if info.orders == UnitOrder::Idle && info.state == UnitOrderState::Store {
            return;
        }

        // A disabled unit receives no task (C++: `ORDER_DISABLE`/`IDLE` after it).
        if info.orders == UnitOrder::Disable
            || (info.orders == UnitOrder::Idle && info.prior_orders == UnitOrder::Disable)
        {
            return;
        }

        let opponent = world.ai.settings.opponent;

        if opponent >= Opponent::Apprentice as u8
            && info.is_mobile()
            && i32::from(info.hits)
                != info
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_HITS)
        {
            let kind = TaskKind::repair(unit);
            self.append_task(
                world,
                Task::new(
                    0,
                    info.team,
                    None,
                    crate::ai::task::TASK_PRIORITY_REPAIR,
                    kind,
                ),
            );
            return;
        }

        if i32::from(info.ammo)
            < info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_ROUNDS)
        {
            let kind = TaskKind::reload(unit);
            self.append_task(
                world,
                Task::new(
                    0,
                    info.team,
                    None,
                    crate::ai::task::TASK_PRIORITY_REPAIR,
                    kind,
                ),
            );
            return;
        }

        // `ExchangeOperator` — swapping the operator of a building/complex.
        if info.environment().is_some() {
            let ids: Vec<u32> = self.tasks.iter().map(|task| task.id).collect();
            for task_id in ids {
                if self.task(task_id).map(|task| task.team) != Some(info.team) {
                    continue;
                }

                if self.task_exchange_operator(world, task_id, unit) {
                    return;
                }
            }
        }

        // Unit requests (`unit_requests`): a matching type and urgency.
        let mut obtain_units_task: Option<u32> = None;
        let mut task_priority = u16::MAX;

        for request_id in self.unit_requests.clone() {
            let Some(request) = self.task(request_id) else {
                continue;
            };

            if request.team != info.team {
                continue;
            }

            // A request whose `CreateBuilding` parent already holds a builder would
            // drop the unit (`create_building_add_unit`, "Already have builder."):
            // skip it so the unit is offered to the next request.
            let parent_has_builder = request.parent.is_some_and(|parent| {
                self.task(parent).is_some_and(|task| {
                    matches!(
                        &task.kind,
                        TaskKind::CreateBuilding {
                            builder: Some(_),
                            ..
                        }
                    )
                })
            });

            if !parent_has_builder
                && obtain_units_task
                    .map(|_best| request.compare_priority(world, task_priority) < 0)
                    .unwrap_or(true)
                && request.kind.count_instances_of_unit_type(info.unit_type) > 0
                && request.kind.is_needed_kind(world)
            {
                obtain_units_task = Some(request_id);
                task_priority = request.kind.get_priority(world, request);
            }
        }

        if let Some(request_id) = obtain_units_task {
            self.task_add_unit(world, request_id, unit);
            return;
        }

        // The best task by distance to its `GetBounds().ul` (task order).
        let mut best_task: Option<u32> = None;
        let mut minimum_distance = i32::MAX;

        for task in &self.tasks {
            if task.team != info.team {
                continue;
            }

            if !self.task_is_unit_usable(world, task.id, unit) {
                continue;
            }

            let bounds = self.task_get_bounds(world, task.id);
            let dx = i32::from(info.grid.x) - bounds.ulx;
            let dy = i32::from(info.grid.y) - bounds.uly;
            let distance = dx * dx + dy * dy;

            if best_task.is_none() || distance < minimum_distance {
                best_task = Some(task.id);
                minimum_distance = distance;
            }
        }

        if let Some(task_id) = best_task {
            self.task_add_unit(world, task_id, unit);
        }
    }
}
