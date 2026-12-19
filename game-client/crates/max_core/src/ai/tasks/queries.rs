//! Priority, caution, bounds and unit-usage queries of a task kind.
//! Split from `tasks` under HR-2.2; behaviour-neutral.

use super::*;

impl TaskKind {
    /// `Task::GetPriority()` — base by default; overridden in classes.
    pub(crate) fn get_priority(&self, world: &GameState, task: &Task) -> u16 {
        match self {
            // `TaskCreateUnit::GetPriority` (`taskcreateunit.cpp:56`).
            Self::CreateUnit { .. } => match task.parent {
                Some(parent) => world
                    .ai
                    .task_manager
                    .task(parent)
                    .map(|parent| parent.kind.get_priority(world, parent))
                    .unwrap_or(task.base_priority),
                None => task.base_priority,
            },
            // `TaskObtainUnits::GetPriority` (`taskobtainunits.cpp:157`).
            Self::ObtainUnits { .. } => match task.parent {
                Some(parent) => world
                    .ai
                    .task_manager
                    .task(parent)
                    .map(|parent| parent.kind.get_priority(world, parent))
                    .unwrap_or(crate::ai::task::TASK_PRIORITY_MOVE),
                None => crate::ai::task::TASK_PRIORITY_MOVE,
            },
            // `TaskGetMaterials::GetPriority` (`taskgetmaterials.cpp:39`) — the
            // parent's effective priority; without a parent the base one.
            Self::GetMaterials { .. } => match task.parent {
                Some(parent) => world
                    .ai
                    .task_manager
                    .task(parent)
                    .map(|parent| parent.kind.get_priority(world, parent))
                    .unwrap_or(task.base_priority),
                None => task.base_priority,
            },
            // `TaskAttack::GetPriority` (`taskattack.cpp:101`) — the first
            // target's priority while there is a target, otherwise the
            // "least urgent in my tier" penalty.
            Self::Attack(state) => {
                let target = state
                    .secondary_targets
                    .first()
                    .copied()
                    .or(state.kill_unit_task);

                match target.and_then(|task_id| world.ai.task_manager.task(task_id)) {
                    Some(target) => target.kind.get_priority(world, target),
                    None => task
                        .base_priority
                        .wrapping_add(crate::ai::task::TASK_PRIORITY_TOLERANCE),
                }
            }
            // `TaskKillUnit::GetPriority` (`taskkillunit.cpp:553`) — the base
            // priority plus the target flags computed without an attacker
            // (`AiAttack_GetTargetFlags(nullptr, target, team)`); without a
            // target the task gets the `TASK_PRIORITY_TOLERANCE` penalty.
            Self::KillUnit(state) => {
                let target = state
                    .spotted_unit
                    .and_then(|index| {
                        world
                            .ai
                            .players
                            .get(task.team.0 as usize)
                            .and_then(|player| player.spotted_units.get(index as usize))
                    })
                    .and_then(|spotted| spotted.unit)
                    .and_then(|unit_id| world.unit(unit_id));

                match target {
                    Some(target) => {
                        task.base_priority
                            .wrapping_add(crate::ai::attack::get_target_flags(
                                world, None, target, task.team,
                            ) as u16)
                    }
                    None => task
                        .base_priority
                        .wrapping_add(crate::ai::task::TASK_PRIORITY_TOLERANCE),
                }
            }
            _ => task.base_priority,
        }
    }
    /// `Task::GetCautionLevel(unit)` — class overrides.
    pub(crate) fn get_caution_level(
        &self,
        world: &GameState,
        task: &Task,
        unit: &UnitInfo,
    ) -> Option<CautionLevel> {
        let _ = task;
        match self {
            Self::Attack(state) => Some(combat::attack_caution_level(world, state, unit)),
            Self::FrontalAttack { caution_level, .. } => Some(*caution_level),
            Self::Retreat { caution_level, .. } => Some(*caution_level),
            Self::Move(state) => Some(state.caution_level),
            _ => {
                let _ = (world, unit);
                None
            }
        }
    }
    /// `Task::GetBounds(Rect*)`.
    pub(crate) fn get_bounds(&self, world: &GameState, header: TaskHeader) -> Rect {
        let _ = world;
        let _ = header;
        match self {
            Self::CreateBuilding {
                site, unit_type, ..
            } => {
                let size = if crate::access::unit_type_flags(*unit_type)
                    & crate::enums::unit_flags::BUILDING
                    != 0
                {
                    2
                } else {
                    1
                };
                Rect {
                    ulx: i32::from(site.x),
                    uly: i32::from(site.y),
                    lrx: i32::from(site.x) + size,
                    lry: i32::from(site.y) + size,
                }
            }
            Self::CreateUnit { site, .. } => Rect {
                ulx: i32::from(site.x),
                uly: i32::from(site.y),
                lrx: i32::from(site.x) + 1,
                lry: i32::from(site.y) + 1,
            },
            Self::Move(state) => Rect {
                ulx: i32::from(state.destination.x),
                uly: i32::from(state.destination.y),
                lrx: i32::from(state.destination.x),
                lry: i32::from(state.destination.y),
            },
            Self::KillUnit(state) => Rect {
                ulx: i32::from(state.target_position.x),
                uly: i32::from(state.target_position.y),
                lrx: i32::from(state.target_position.x),
                lry: i32::from(state.target_position.y),
            },
            Self::Attack(state) => Rect {
                ulx: i32::from(state.site.x),
                uly: i32::from(state.site.y),
                lrx: i32::from(state.site.x),
                lry: i32::from(state.site.y),
            },
            Self::ManageBuildings { building_site, .. } => Rect {
                ulx: i32::from(building_site.x),
                uly: i32::from(building_site.y),
                lrx: i32::from(building_site.x),
                lry: i32::from(building_site.y),
            },
            // `TaskTransport::GetBounds` (`tasktransport.cpp:400`): the
            // transporter's cell, or the last boarding waypoint.
            Self::Transport {
                unit_transporter,
                task_move,
                ..
            } => {
                let site = unit_transporter
                    .and_then(|id| world.unit(id).map(|unit| unit.grid))
                    .or_else(|| {
                        task_move.and_then(|id| match world.ai.task_manager.task(id) {
                            Some(task) => match &task.kind {
                                Self::Move(state) => Some(state.transport_waypoint),
                                _ => None,
                            },
                            None => None,
                        })
                    })
                    .unwrap_or(Point::ZERO);

                Rect {
                    ulx: i32::from(site.x),
                    uly: i32::from(site.y),
                    lrx: i32::from(site.x) + 1,
                    lry: i32::from(site.y) + 1,
                }
            }
            Self::SupportAttack { .. } | Self::Escort { .. } | Self::DefenseReserve { .. } => {
                Rect::default()
            }
            _ => Rect::default(),
        }
    }
    /// `Task::IsUnitUsable(unit)` — `false` by default.
    pub(crate) fn is_unit_usable(
        &self,
        world: &GameState,
        header: TaskHeader,
        unit: UnitId,
    ) -> bool {
        match self {
            Self::Attack(state) => combat::attack_is_unit_usable(world, header, state, unit),
            Self::KillUnit(state) => combat::kill_unit_is_unit_usable(world, header, state, unit),
            Self::AttackReserve { .. } => {
                combat::attack_reserve_is_unit_usable(world, header, unit)
            }
            Self::ManageBuildings { .. } => {
                build::manage_buildings_is_unit_usable(world, header, unit)
            }
            Self::ObtainUnits { .. } => {
                create::obtain_units_is_unit_usable(world, header, self, unit)
            }
            Self::DefenseReserve { .. } => {
                combat::defense_reserve_is_unit_usable(world, header, self, unit)
            }
            Self::PlaceMines { .. } => misc::place_mines_is_unit_usable(world, header, unit),
            Self::Scavenge { .. } => misc::scavenge_is_unit_usable(world, header, unit),
            Self::SupportAttack { .. } => {
                combat::support_attack_is_unit_usable(world, header, self, unit)
            }
            Self::AssistMove { .. } => move_tasks::assist_move_is_unit_usable(world, header, unit),
            Self::Explore { .. } => search::explore_is_unit_usable(world, header, self, unit),
            _ => {
                let _ = (world, header, unit);
                false
            }
        }
    }
    /// `Task::IsUnitTransferable(unit)` — `true` by default, considering the parent.
    pub(crate) fn is_unit_transferable(
        &self,
        world: &GameState,
        task: &Task,
        unit: &UnitInfo,
    ) -> bool {
        match self {
            Self::Attack(_)
            | Self::KillUnit(_)
            | Self::FrontalAttack { .. }
            | Self::Retreat { .. } => combat::is_unit_transferable(world, task, unit),
            Self::Repair { .. } | Self::Reload { .. } | Self::Upgrade { .. } => false,
            // `TaskTransport::IsUnitTransferable` (`tasktransport.cpp:362`):
            // every unit except the transporter itself is transferable.
            Self::Transport {
                unit_transporter, ..
            } => unit_transporter.map(|id| id != unit.id).unwrap_or(true),
            // A `TaskCreateBuilding` holds its single `builder` slot
            // (`taskcreatebuilding.cpp:588-602`): once the slot is set — and the plan
            // has not started building yet — the builder is not transferable. This is
            // the structural twin of the oracle's `HasCommittedToSite`
            // (`taskcreatebuilding.cpp:1458-1475`): a later `TaskObtainUnits` of equal
            // or higher priority must not take a committed builder.
            Self::CreateBuilding {
                builder, op_state, ..
            } if builder.is_some() && *op_state < create_building_state::BUILDING => false,
            _ => match task.parent {
                Some(parent) => match world.ai.task_manager.task(parent) {
                    Some(parent_task) => {
                        parent_task
                            .kind
                            .is_unit_transferable(world, parent_task, unit)
                    }
                    None => true,
                },
                None => true,
            },
        }
    }
    /// `Task::IsNeeded()` — overrides (CreateBuilding, ObtainUnits, …).
    pub(crate) fn is_needed_kind(&self, world: &GameState) -> bool {
        let _ = world;
        match self {
            Self::Attack(_) => true,
            Self::KillUnit(_) => true,
            Self::CreateBuilding { op_state, .. } => *op_state < create_building_state::BUILDING,
            // `TaskTransport::IsNeeded` (`tasktransport.cpp:419`).
            Self::Transport {
                unit_transporter,
                move_tasks,
                ..
            } => unit_transporter.is_none() && !move_tasks.is_empty(),
            _ => true,
        }
    }
    /// `Task::IsEndTurnNeeded()` — `true` by default.
    pub fn is_end_turn_needed_kind(&self) -> bool {
        match self {
            // `TaskCreateBuilding::IsEndTurnNeeded` (`taskcreatebuilding.cpp:699`).
            Self::CreateBuilding {
                builder,
                op_state,
                tasks,
                ..
            } => {
                builder.is_some()
                    || (*op_state != create_building_state::GETTING_BUILDER
                        && *op_state < create_building_state::BUILDING
                        && tasks.is_empty())
            }
            Self::CreateUnit { .. } => true,
            // `TaskObtainUnits::IsEndTurnNeeded` (`taskobtainunits.cpp:293`): only
            // the initial search, an empty request or a lost parent needs an
            // end-of-turn pass; the parent-not-needed case is handled in
            // `Task::is_end_turn_needed_with`.
            Self::ObtainUnits { init, units, .. } => *init || units.is_empty(),
            // `TaskTransport::IsEndTurnNeeded` (`tasktransport.cpp:494`).
            Self::Transport {
                unit_transporter, ..
            } => unit_transporter.is_some(),
            _ => true,
        }
    }
    /// `Task::IsThinking()` — `false` by default.
    pub fn is_thinking_kind(&self) -> bool {
        matches!(
            self,
            Self::CheckAssaults { .. }
                | Self::ClearZone { .. }
                | Self::FindPath { .. }
                | Self::WaitToAttack { .. }
        )
    }
    /// `WriteStatusLog()`.
    pub fn write_status_log(&self, task: &Task) -> String {
        let name = crate::ai::task::task_get_name(self.get_type());
        match self {
            Self::Move(state) => format!(
                "Move to [{},{}]",
                state.destination.x + 1,
                state.destination.y + 1
            ),
            Self::CreateBuilding {
                unit_type,
                site,
                op_state,
                ..
            } => format!(
                "Create {:?} at [{},{}] state {}",
                unit_type,
                site.x + 1,
                site.y + 1,
                op_state
            ),
            Self::CreateUnit {
                unit_type, site, ..
            } => {
                format!(
                    "Create a {:?} at [{},{}]",
                    unit_type,
                    site.x + 1,
                    site.y + 1
                )
            }
            Self::Attack(_) => "Attack".to_string(),
            // `TaskExplore::WriteStatusLog` (`taskexplore.cpp:81`).
            Self::Explore { .. } => "Explore map.".to_string(),
            // `TaskTransport::WriteStatusLog` (`tasktransport.cpp:364`).
            Self::Transport {
                unit_transporter, ..
            } => {
                if unit_transporter.is_some() {
                    "Transport units: working.".to_string()
                } else {
                    "Transport units: Waiting for a transporter.".to_string()
                }
            }
            Self::KillUnit(state) => format!(
                "Kill unit at [{},{}]",
                state.target_position.x + 1,
                state.target_position.y + 1
            ),
            Self::ManageBuildings { building_site, .. } => {
                format!(
                    "Manage buildings at [{},{}]",
                    building_site.x + 1,
                    building_site.y + 1
                )
            }
            _ => format!("{} ({})", name, task.base_priority),
        }
    }
    /// `Task::IsUnitTransferable` — base implementation for subclasses.
    pub(crate) fn _unused(&self) {}
    /// `TaskObtainUnits::CountInstancesOfUnitType`.
    pub fn count_instances_of_unit_type(&self, unit_type: UnitType) -> u32 {
        match self {
            Self::ObtainUnits { units, .. } => units
                .iter()
                .filter(|candidate| **candidate == unit_type)
                .count() as u32,
            _ => 0,
        }
    }
    /// `TaskCreate::GetUnitType` — the type being created (for the census).
    pub fn create_unit_type(&self) -> Option<UnitType> {
        match self {
            Self::CreateUnit { unit_type, .. } | Self::CreateBuilding { unit_type, .. } => {
                Some(*unit_type)
            }
            _ => None,
        }
    }
    /// `TaskCreate::IsActivelyBuilding`.
    pub fn is_actively_building(&self) -> bool {
        match self {
            Self::CreateUnit { op_state, .. } => *op_state >= create_unit_state::BUILDING,
            Self::CreateBuilding { op_state, .. } => *op_state >= create_building_state::BUILDING,
            _ => false,
        }
    }
}
