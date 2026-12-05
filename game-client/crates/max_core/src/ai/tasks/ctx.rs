//! Task context over the task manager and the game state.
//! Split from `tasks` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskCtx — task + game at once
// ---------------------------------------------------------------------------

/// Task handler context: the task manager and the game state.
pub struct TaskCtx<'a> {
    /// Task manager (queues, lists, registration).
    pub tm: &'a mut TaskManager,
    /// Game state.
    pub(crate) world: &'a mut GameState,
}

impl<'a> TaskCtx<'a> {
    /// Creates the context.
    pub(crate) fn new(tm: &'a mut TaskManager, world: &'a mut GameState) -> Self {
        Self { tm, world }
    }
    /// Unit copy (`Hash_UnitHash[...]`).
    pub fn unit(&self, id: UnitId) -> Option<UnitInfo> {
        self.world.unit(id).cloned()
    }
    /// Whether the unit exists.
    pub fn has_unit(&self, id: UnitId) -> bool {
        self.world.has_unit(id)
    }
    /// Writes the unit.
    pub fn write_unit(&mut self, id: UnitId, unit: UnitInfo) {
        self.world.write_unit(id, unit);
    }
    /// Order data (`move_to`/`fire_on`).
    pub fn order_data(&self, id: UnitId) -> crate::game::OrderData {
        self.world.order_data(id)
    }
    /// Sets the order data.
    pub fn set_order_data(&mut self, id: UnitId, data: crate::game::OrderData) {
        self.world.set_order_data(id, data);
    }
    /// `UnitsManager_SetNewOrder` (`units_manager.cpp:1945`) for a unit.
    pub fn set_new_order(&mut self, id: UnitId, order: UnitOrder, state: UnitOrderState) {
        self.world.set_order(id, order, state);
    }
    /// `Task_IsReadyToTakeOrders` for a unit.
    pub fn ready_to_take_orders(&self, unit: UnitId) -> bool {
        crate::ai::task::task_is_ready_to_take_orders(self.world, unit)
    }
    /// `Task_RemindMoveFinished`.
    pub fn remind_move_finished(&mut self, unit: UnitId, priority: bool) {
        self.tm.remind_move_finished(self.world, unit, priority);
    }
    /// `Task::RemindTurnEnd` for a task.
    pub fn remind_turn_end(&mut self, task_id: u32, priority: bool) {
        self.tm.remind_turn_end(task_id, priority);
    }
    /// `Task::RemindTurnStart` for a task.
    pub fn remind_turn_start(&mut self, task_id: u32, priority: bool) {
        self.tm.remind_turn_start(task_id, priority);
    }
    /// `UnitInfo::AddTask` — the unit's "top" task.
    pub fn attach(&mut self, task_id: u32, unit: UnitId) {
        self.tm.attach_task_to_unit(unit, task_id);
    }
    /// `UnitInfo::RemoveTask` (with a reminder to the new top task if `mode`).
    pub fn detach(&mut self, task_id: u32, unit: UnitId, mode: bool) {
        self.tm
            .detach_task_from_unit(self.world, task_id, unit, mode);
    }
    /// `TaskManager::ClearUnitTasksAndRemindAvailable`.
    pub fn clear_unit_tasks(&mut self, unit: UnitId, priority: bool) {
        self.tm
            .clear_unit_tasks_and_remind_available(self.world, unit, priority);
    }
    /// Registers a task (`TaskManager::AppendTask`).
    pub fn append_task(
        &mut self,
        team: TeamId,
        parent: Option<u32>,
        priority: u16,
        kind: TaskKind,
    ) -> u32 {
        self.tm
            .append_task(self.world, Task::new(0, team, parent, priority, kind))
    }
    /// `Task::RemoveSelf` for a task.
    pub fn remove_self(&mut self, task_id: u32) {
        self.tm.remove_task(self.world, task_id);
    }
    /// Task base priority.
    pub fn priority_of(&self, task_id: u32) -> u16 {
        self.tm
            .task(task_id)
            .map(|task| task.base_priority)
            .unwrap_or(0)
    }
    /// Sets the priority (`Task::SetPriority`).
    pub fn set_priority(&mut self, task_id: u32, priority: u16) {
        if let Some(task) = self.tm.task_mut(task_id) {
            task.base_priority = priority;
        }
    }
    /// Sets the parent (`Task::SetParent`).
    pub fn set_parent(&mut self, task_id: u32, parent: Option<u32>) {
        if let Some(task) = self.tm.task_mut(task_id) {
            task.parent = parent;
        }
    }
    /// `Task::SetProcessingNeeded`.
    pub fn set_processing_needed(&mut self, task_id: u32, value: bool) {
        if let Some(task) = self.tm.task_mut(task_id) {
            task.needs_processing = value;
        }
    }
    /// Registers a unit as "having lost its task" (`RemindAvailable`).
    pub fn remind_available(&mut self, unit: UnitId, priority: bool) {
        self.tm.append_reminder(
            self.world,
            crate::ai::reminders::Reminder::Available { unit },
            priority,
        );
    }
    /// `AiPlayer::CreateBuilding` for the team.
    pub fn create_building(
        &mut self,
        team: TeamId,
        unit_type: UnitType,
        site: Point,
        task: Option<u32>,
    ) {
        crate::ai::strategy::create_building(self.world, team, unit_type, site, task);
    }
    /// Issues an `ORDER_MOVE` with a target (like `UnitsManager_SetNewOrder`).
    pub fn issue_move(&mut self, unit_id: UnitId, site: Point) -> bool {
        let Some(mut unit) = self.unit(unit_id) else {
            return false;
        };

        if !self.ready_to_take_orders(unit_id)
            && unit.orders != UnitOrder::Move
            && unit.orders != UnitOrder::MoveToAttack
        {
            return false;
        }

        unit.target_grid = site;
        self.write_unit(unit_id, unit);

        let mut data = self.order_data(unit_id);
        data.move_to = site;
        self.set_order_data(unit_id, data);

        self.set_new_order(unit_id, UnitOrder::Move, UnitOrderState::Init);

        true
    }
    /// `UnitInfo::BuildOrder` (`unitinfo.cpp:1380`): build queue + `ORDER_BUILD`.
    pub fn build_order(
        &mut self,
        unit_id: UnitId,
        unit_type: UnitType,
        site: Point,
        build_rate: u16,
    ) -> bool {
        let Some(mut unit) = self.unit(unit_id) else {
            return false;
        };

        let turns = crate::ai::strategy::turns_to_build(self.world, unit.team, unit_type);
        unit.build_time = turns as u8;
        unit.build_rate = build_rate;
        unit.build_list.clear();
        unit.build_list.push(unit_type);
        unit.target_grid = site;
        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;
        self.write_unit(unit_id, unit);

        let mut data = self.order_data(unit_id);
        data.move_to = site;
        self.set_order_data(unit_id, data);

        self.set_new_order(unit_id, UnitOrder::Build, UnitOrderState::Init);

        let _ = unit_order::start_building;
        true
    }
    /// `UnitsManager_SetNewOrder(unit, ORDER_HALT_BUILDING(_2), BUILD_CANCEL)`.
    pub fn halt_building(&mut self, unit_id: UnitId) {
        self.set_new_order(
            unit_id,
            UnitOrder::HaltBuilding,
            UnitOrderState::BuildCancel,
        );
    }
    /// Team unit list with flags (`Task_GetReadyUnitsCount` filter).
    pub fn team_units_in(&self, team: TeamId, kind: UnitListKind) -> Vec<UnitId> {
        self.world
            .unit_list(kind)
            .iter()
            .copied()
            .filter(|id| {
                self.world
                    .unit(*id)
                    .map(|unit| unit.team == team)
                    .unwrap_or(false)
            })
            .collect()
    }
    /// Copy of a list of units.
    pub fn list(&self, kind: UnitListKind) -> Vec<UnitId> {
        self.world.unit_list(kind).to_vec()
    }
    /// `AiPlayer::IsEnemyTeam`.
    pub fn is_enemy_team(&self, team: TeamId) -> bool {
        crate::ai::task::is_enemy_team(self.world, team)
    }
    /// `Access_IsAccessible` for a type.
    pub fn accessible(&self, unit_type: UnitType, team: TeamId, grid: Point, flags: u32) -> bool {
        crate::access::is_accessible(self.world, unit_type, team, grid, flags) != 0
    }
}
