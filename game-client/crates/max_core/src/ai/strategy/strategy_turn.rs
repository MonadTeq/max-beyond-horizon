//! Turn loop: begin and end turn, task initialization, cluster centres.
//! Split from `strategy` under HR-2.2; behaviour-neutral.

use super::*;

impl AiPlayer {
    // -----------------------------------------------------------------------
    // Turn
    // -----------------------------------------------------------------------

    /// `AiPlayer::BeginTurn` (`aiplayer.cpp:2213`).
    pub(crate) fn begin_turn(&mut self, world: &mut GameState) {
        if world.teams[self.player_team.0 as usize].team_type != TeamKind::Computer {
            return;
        }

        self.invalidate_threat_maps();
        self.end_turn_retry_counter = 0;
        self.transport_orders.clear();

        let position = team_cluster_coordinates(world, self.player_team);
        self.determine_target_location(world, position);
        self.update_priority_tasks(world);

        if self.need_init {
            self.init_tasks(world, position);
            self.need_init = false;
        }

        // Attacks on spotted units.
        let spotted: Vec<usize> = (0..self.spotted_units.len()).collect();
        for index in spotted {
            let has_task = self
                .spotted_units
                .get(index)
                .map(|spotted| spotted.task.is_some())
                .unwrap_or(true);

            if has_task {
                continue;
            }

            let Some(target_unit) = self.spotted_units[index]
                .unit
                .and_then(|unit_id| world.unit(unit_id).cloned())
            else {
                continue;
            };

            if crate::ai::attack::is_within_reach(world, &target_unit, self.player_team) {
                self.determine_attack(world, index as u32, TASK_PRIORITY_ATTACK_MOBILE);
            } else if (self.is_enemy_team(world, target_unit.team)
                || target_unit.team == TeamId::ALIEN)
                && ((target_unit.unit_type == UnitType::Constructor
                    && target_unit.orders == UnitOrder::Build)
                    || Self::is_key_facility(target_unit.unit_type)
                    || (target_unit.team == TeamId::ALIEN && target_unit.environment().is_some()))
            {
                self.determine_attack(world, index as u32, TASK_PRIORITY_ATTACK_DEFAULT);
            }
        }

        // Powering buildings (structurally, as in C++: ore stations always ON).
        let mut fuel_reserves = 0;
        for id in world.unit_list(UnitListKind::Stationary) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };
            if unit.team == self.player_team && unit.unit_type == UnitType::FuelStorage {
                fuel_reserves += i32::from(unit.storage);
            }
        }

        let mut power_on = Vec::new();
        for id in world.unit_list(UnitListKind::Stationary) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };
            if unit.team != self.player_team {
                continue;
            }

            let should_power = match unit.unit_type {
                UnitType::MiningStation => {
                    unit.orders != UnitOrder::PowerOn && unit.orders != UnitOrder::Idle
                }
                UnitType::GoldRefinery | UnitType::EcoSphere | UnitType::ResearchCentre => {
                    fuel_reserves >= 10
                        && unit.orders != UnitOrder::PowerOn
                        && unit.orders != UnitOrder::Idle
                }
                _ => false,
            };

            if should_power {
                power_on.push(*id);
            }
        }

        for id in power_on {
            world.set_order(id, UnitOrder::PowerOn, UnitOrderState::Init);
        }

        // Build-order planning (`aiplayer.cpp:2503-2504`): what to upgrade and
        // which unit types the strategy wants. `ChooseUpgrade` consumes both
        // lists; keeping them on the player mirrors the C++ locals of
        // `BeginTurn` so that the upgrade stage sees exactly the same orders.
        self.strategic_build_orders = self.choose_strategic_build_orders(world, false);
        self.generic_build_orders = self.choose_generic_build_orders(world);

        // `ChooseUpgrade` + the purchase loop (`aiplayer.cpp:2506-2522`): buy
        // attribute upgrades while the team gold covers the cheapest order.
        crate::ai::research::purchase_upgrades(self, world);

        self.register_idle_units(world);

        // `DetermineResearchProjects` (`aiplayer.cpp:2525`): move powered
        // research centers to the fastest topic.
        crate::ai::research::determine_research_projects(self, world);

        // Reminders: movement and attack over mobile lists in C++ order.
        for kind in [UnitListKind::MobileLandSea, UnitListKind::MobileAir] {
            let ids: Vec<UnitId> = world.unit_list(kind).to_vec();
            for id in ids {
                let Some(unit) = world.unit(id).cloned() else {
                    continue;
                };
                if unit.team != self.player_team {
                    continue;
                }

                if world.ai.task_manager.unit_task(id).is_some() {
                    world.ai_remind_move_finished(id, false);
                }

                if unit.shots > 0 {
                    world.ai_append_reminder(
                        crate::ai::reminders::Reminder::Attack { unit: id },
                        true,
                    );
                }
            }
        }

        {
            let mut tm = std::mem::take(&mut world.ai.task_manager);
            tm.begin_turn(world, self.player_team);
            world.ai.task_manager = tm;
        }
    }
    /// First-turn task initialization (`need_init`).
    pub(crate) fn init_tasks(&mut self, world: &mut GameState, position: Point) {
        let team = self.player_team;

        // `TaskCheckAssaults`.
        let kind = TaskKind::CheckAssaults {
            index: 0,
            active: false,
        };
        let task_id = world.ai_append_task(team, None, TASK_PRIORITY_CHECK_ASSAULTS, kind);
        self.check_assaults_task = Some(task_id);

        // Clan strategy (C++ `strategy == RANDOM` → by clan).
        if self.strategy == AiStrategy::Random {
            self.strategy = match world.teams[team.0 as usize].team_clan {
                TeamClan::TheChosen => AiStrategy::Air,
                TeamClan::CrimsonPath => AiStrategy::Sea,
                TeamClan::AyersHand => AiStrategy::Missiles,
                TeamClan::SacredEight => AiStrategy::FastAttack,
                TeamClan::SevenKnights => AiStrategy::Defensive,
                _ => AiStrategy::CombinedArms,
            };
        }

        if self.greenhouse_ratio < 0 {
            self.roll_greenhouse_ratio(world);
        }

        if self.minefield_density < 0 {
            self.roll_minefield_density(world);
        }

        // `UpdateWeightTables` (`aiplayer.cpp:2285`) — right after the strategy
        // and the rolls, before the information maps are initialized.
        self.update_weight_tables();

        // `info_map` from the team heat map.
        for y in 0..MAP_HEIGHT {
            for x in 0..MAP_WIDTH {
                if world.ai_heat_map_complete(team, i32::from(x), i32::from(y)) > 0 {
                    if let Some(index) = Self::map_index(Point::new(x, y)) {
                        self.info_map[index] = INFO_MAP_EXPLORED;
                    }
                }
            }
        }

        // Construction manager.
        let manage_kind = TaskKind::manage_buildings(position);
        world.ai_append_task(team, None, TASK_PRIORITY_MANAGE_BUILDINGS, manage_kind);

        // `AiPlayer::AddBuilding` for the units that already exist on the first
        // turn (`aiplayer.cpp:2335-2355`): platforms/bridges, every non-idle
        // stationary building and the mobile builders that are already building.
        // The manager's `units` list drives `PlanNextBuildJob`; without this
        // registration a mission's starting base would never be counted.
        for list in [UnitListKind::GroundCover, UnitListKind::Stationary] {
            let ids: Vec<UnitId> = world.unit_list(list).to_vec();

            for id in ids {
                let Some(unit) = world.unit(id) else {
                    continue;
                };

                // A building whose order settled to `ORDER_IDLE` while it is still
                // placed and unfolded (`ORDER_STATE_EXECUTING_ORDER`) is a base
                // building: the oracle's `GetOrder() != ORDER_IDLE` guard only skips
                // units in a factory hold (`ORDER_STATE_STORE`) or a finished site
                // waiting for its builder to leave (`ORDER_STATE_BUILDING_READY`).
                // Skipping every idle stationary unit lost the base after a load: the
                // manager's `units` is rebuilt here and `ReconnectBuildings` never saw
                // the building again (S3 of ai-disconnected-base-oracle.md §3.3).
                let idling_outside_the_base = unit.orders == UnitOrder::Idle
                    && matches!(
                        unit.state,
                        UnitOrderState::Store | UnitOrderState::BuildingReady
                    );

                if unit.team != team || idling_outside_the_base {
                    continue;
                }

                if list == UnitListKind::GroundCover
                    && !matches!(unit.unit_type, UnitType::WaterPlatform | UnitType::Bridge)
                {
                    continue;
                }

                crate::ai::strategy::add_building(world, team, id);
            }
        }

        let builders: Vec<UnitId> = world.unit_list(UnitListKind::MobileLandSea).to_vec();
        for id in builders {
            let Some(unit) = world.unit(id) else {
                continue;
            };

            if unit.team == team && unit.orders == UnitOrder::Build {
                crate::ai::strategy::add_building(world, team, id);
            }
        }

        // A builder that was mid-construction at save time keeps its order only
        // (`TaskManageBuildings::AddUnit` above). A builder that became idle after
        // a completed or aborted site keeps the site utilities, and the rebuilt
        // queue has no task for them: the site would stand alone on the map while
        // its constructor walks away (owner repro 2026-12-17). The oracle removes
        // the utilities at the exit; repair the port's leftover here.
        Self::clear_orphaned_construction_sites(world, team);

        // Reconnaissance and survey (`aiplayer.cpp:2318-2333`): created after
        // the construction manager in C++, so the first `BeginTurn` plans the
        // initial build jobs before reconnaissance requests its units.
        if position.x != 0 || position.y != 0 {
            let survey_kind = TaskKind::survey(position);
            world.ai_append_task(
                team,
                None,
                crate::ai::task::TASK_PRIORITY_AUTO_SURVEY,
                survey_kind,
            );

            let explore_kind = TaskKind::explore(position);
            world.ai_append_task(team, None, TASK_PRIORITY_EXPLORE, explore_kind);
        }

        // Mine assistant and terrain update.
        let mine_kind = TaskKind::mine_assistant();
        world.ai_append_task(team, None, TASK_PRIORITY_FRONTIER, mine_kind);

        let terrain_kind = TaskKind::update_terrain();
        world.ai_append_task(
            team,
            None,
            crate::ai::task::TASK_PRIORITY_EMERGENCY,
            terrain_kind,
        );

        if world.ai.settings.opponent >= Opponent::Apprentice as u8 {
            let scavenge_kind = TaskKind::scavenge();
            world.ai_append_task(team, None, TASK_PRIORITY_SCAVENGE, scavenge_kind);

            let assist_kind = TaskKind::AssistMove {
                transporters: Vec::new(),
            };
            world.ai_append_task(team, None, TASK_PRIORITY_ASSIST_MOVE, assist_kind);
        }

        // Defense: a reserve for every team.
        if self.defense_reserve_task.is_none() && position.x != 0 {
            let kind = TaskKind::DefenseReserve {
                managers: crate::ai::tasks::combat::defense_reserve_new(world, team),
                site: position,
            };
            let task_id = world.ai_append_task(
                team,
                None,
                crate::ai::task::TASK_PRIORITY_DEFENSE_RESERVE,
                kind,
            );
            self.defense_reserve_task = Some(task_id);
        }

        // Attack reserve pool (`TaskAttackReserve`): the C++ `FindManager`
        // creates it together with the building manager and the defense reserve
        // (`aiplayer.cpp:2183-2187`).
        if self.attack_reserve_task.is_none() {
            let kind = TaskKind::AttackReserve {
                units: Vec::new(),
                site: position,
                total_worth: 0,
            };
            let task_id = world.ai_append_task(
                team,
                None,
                crate::ai::task::TASK_PRIORITY_ATTACK_RESERVE_POOL,
                kind,
            );
            self.attack_reserve_task = Some(task_id);
        }

        // Vehicle escorts (C++ BeginTurn).
        let mut escorts = Vec::new();
        for kind_list in [UnitListKind::MobileAir, UnitListKind::MobileLandSea] {
            for id in world.unit_list(kind_list) {
                let Some(unit) = world.unit(*id) else {
                    continue;
                };
                if unit.team != team {
                    continue;
                }

                let escort_type = match unit.unit_type {
                    UnitType::Awac | UnitType::Bomber => Some(UnitType::Fighter),
                    UnitType::MissileCrawler | UnitType::Scanner => Some(UnitType::Tank),
                    UnitType::MobileAntiAir | UnitType::Escort => Some(UnitType::Fighter),
                    _ => None,
                };

                if let Some(escort_type) = escort_type {
                    escorts.push((*id, escort_type));
                }

                if unit
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_AMMO)
                    > 0
                {
                    self.add_military_unit(world, *id);
                }
            }
        }

        for (target, unit_type) in escorts {
            let kind = TaskKind::Escort {
                target: Some(target),
                escort: None,
                unit_type,
                is_escort_requested: false,
            };
            world.ai_append_task(team, None, TASK_PRIORITY_ESCORT, kind);
        }

        // Military units of stationary buildings.
        for id in world.unit_list(UnitListKind::Stationary) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };
            if unit.team == team
                && unit
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_AMMO)
                    > 0
            {
                self.add_military_unit(world, *id);
            }
        }

        // Enemy key objects → attack.
        let spotted: Vec<usize> = (0..self.spotted_units.len()).collect();
        for index in spotted {
            let Some(unit_id) = self.spotted_units[index].unit else {
                continue;
            };
            let Some(unit) = world.unit(unit_id) else {
                continue;
            };

            if Self::is_key_facility(unit.unit_type) && self.is_enemy_team(world, unit.team) {
                self.determine_attack(world, index as u32, TASK_PRIORITY_ATTACK_DEFAULT);
            }
        }

        // Minefields.
        if self.find_mines_task.is_none() && self.mine_map.iter().any(|value| *value > 0) {
            let kind = TaskKind::find_mines(position);
            let task_id = world.ai_append_task(team, None, TASK_PRIORITY_FIND_MINES, kind);
            self.find_mines_task = Some(task_id);
        }

        if self.place_mines_task.is_none() {
            let kind = TaskKind::place_mines();
            let task_id = world.ai_append_task(team, None, TASK_PRIORITY_FRONTIER, kind);
            self.place_mines_task = Some(task_id);
        }
    }
    /// `AiPlayer::RegisterIdleUnits` (`aiplayer.cpp:504`).
    pub(crate) fn register_idle_units(&mut self, world: &mut GameState) {
        let mut idle = Vec::new();

        for kind in [UnitListKind::MobileLandSea, UnitListKind::MobileAir] {
            for id in world.unit_list(kind) {
                let Some(unit) = world.unit(*id) else {
                    continue;
                };
                if unit.team != self.player_team || unit.hits == 0 {
                    continue;
                }

                if world.ai.task_manager.unit_task(*id).is_none()
                    && (unit.orders == UnitOrder::Await || unit.orders == UnitOrder::Sentry)
                {
                    idle.push(*id);
                }
            }
        }

        for unit in idle {
            world.ai_append_reminder(crate::ai::reminders::Reminder::Available { unit }, false);
        }
    }
    /// `AiPlayer::DetermineTargetLocation` (`aiplayer.cpp:298`).
    pub(crate) fn determine_target_location(&mut self, world: &GameState, position: Point) {
        if self.spotted_units.is_empty() {
            self.target_location = position;
            return;
        }

        let mut best: Option<(i32, Point)> = None;

        for spotted in &self.spotted_units {
            let Some(unit_id) = spotted.unit else {
                continue;
            };
            let Some(unit) = world.unit(unit_id) else {
                continue;
            };

            if unit.hits == 0 || !self.is_enemy_team(world, unit.team) {
                continue;
            }

            let last_position = spotted.last_position_of(world);
            let distance = crate::access::squared_distance(position, last_position);

            if best
                .map(|(best_distance, _)| distance < best_distance)
                .unwrap_or(true)
            {
                best = Some((distance, last_position));
            }
        }

        self.target_location = best.map(|(_, site)| site).unwrap_or(position);
    }
    /// Removes construction-site utilities whose builder is no longer building:
    /// the tape, cones and slab of a site that has no building and no active
    /// constructor. Called once after the load rebuilds the task queue.
    fn clear_orphaned_construction_sites(world: &mut GameState, team: TeamId) {
        let mut sites = Vec::new();

        for id in world.unit_list(UnitListKind::GroundCover).to_vec() {
            let Some(tape) = world.unit(id) else {
                continue;
            };

            if tape.team != team
                || !matches!(tape.unit_type, UnitType::LargeTape | UnitType::SmallTape)
            {
                continue;
            }

            let Some(builder) = tape.parent_unit.and_then(|parent| world.unit(parent)) else {
                continue;
            };

            if builder.team != team || builder.hits == 0 {
                continue;
            }

            // An active construction (or a finished builder waiting for its exit)
            // keeps its site; an idle builder with no queue is a leftover.
            if matches!(builder.orders, UnitOrder::Build | UnitOrder::HaltBuilding)
                || !builder.build_list.is_empty()
                || builder.parent_unit.is_some()
            {
                continue;
            }

            let size: i16 = if tape.unit_type == UnitType::LargeTape {
                2
            } else {
                1
            };
            let building_on_site = (0..size).any(|dy| {
                (0..size).any(|dx| {
                    let cell = Point::new(tape.grid.x + dx, tape.grid.y + dy);
                    world.units_at(cell).iter().any(|id| {
                        world.unit(*id).is_some_and(|unit| {
                            unit.team == team
                                && unit.is_building()
                                && !matches!(
                                    unit.unit_type,
                                    UnitType::LargeTape
                                        | UnitType::SmallTape
                                        | UnitType::LargeSlab
                                        | UnitType::SmallSlab
                                        | UnitType::LargeCones
                                        | UnitType::SmallCones
                                )
                        })
                    })
                })
            });

            if !building_on_site {
                sites.push(tape.grid);
            }
        }

        for site in sites {
            crate::access::destroy_utilities(world, site, true, false, false, false);
        }
    }

    /// `AiPlayer::CheckEndTurn` (`aiplayer.cpp:2828`).
    ///
    /// `tasks_pending` — the same flag as in C++: `Ai_SetTasksPendingFlag`
    /// is set from `UnitsManager_ProcessOrder*`/`UnitInfo::ExecuteMove` on
    /// every tick in which the unit actually does something, and is reset at
    /// the start of `UnitsManager_ProcessOrders` (`Ai_ClearTasksPendingFlags`).
    /// Therefore a unit that ran out of speed does not hold the turn.
    pub(crate) fn check_end_turn(&mut self, world: &mut GameState) -> bool {
        if self.need_init {
            self.begin_turn(world);
            return true;
        }

        if self.tasks_pending {
            self.end_turn_retry_counter = 0;
            return false;
        }

        if self.end_turn_retry_counter == 0 {
            world
                .ai
                .task_manager
                .mark_tasks_for_processing(self.player_team);
        }

        self.end_turn_retry_counter = self.end_turn_retry_counter.saturating_add(1);

        if self.end_turn_retry_counter < 10 {
            return false;
        }

        if self.end_turn_retry_counter != 10 || self.are_actions_pending(world) {
            match self.end_turn_retry_counter {
                20 => {
                    self.check_attacks(world);
                    true
                }
                30 => {
                    self.register_ready_and_able_units(world, UnitListKind::MobileLandSea);
                    self.register_ready_and_able_units(world, UnitListKind::MobileAir);
                    true
                }
                60 => {
                    world.with_task_manager(|task_manager, world| {
                        task_manager.end_turn(world, self.player_team);
                    });
                    true
                }
                value if value > 120 => {
                    // C++ `AiPlayer::CheckEndTurn` (`aiplayer.cpp:2845-2848`): in
                    // turn-based play (or at `GAME_STATE_9_END_TURN`) the AI closes
                    // its own turn **inside the tick** —
                    // `GameManager_RefreshOrders(player_team, true)` runs the
                    // end-of-turn pass and sets `finished_turn` (`:873`). The port
                    // used to leave the close to the application watcher
                    // (`max_app/local/clock.rs`), which ran several ticks later; any
                    // order processing in between resets the counter
                    // (`aiplayer.cpp:2882-2885`), so the AI's turn could be extended
                    // with fresh attack orders — the owner's window in which a spent
                    // unit kept acting into the opponent's turn.
                    //
                    // A **concurrent** network round (`TeamTurnConcurrent`,
                    // `SimultaneousMoves`) starts every computer team of the round
                    // (`game_manager.cpp:524-528`), so the AI must still close its
                    // own turn there: it has no client to send packet 06. A network
                    // **Turn Based** round reaches this branch through the
                    // `PlayMode::TurnBased` clause — the slot's own turn only.
                    if world.play_mode == crate::enums::PlayMode::TurnBased
                        || world.game_state == crate::enums::GameStateType::EndTurn
                        || (world.network_game
                            && world.play_mode == crate::enums::PlayMode::SimultaneousMoves)
                    {
                        world.refresh_orders(self.player_team, true);
                        world.teams[self.player_team.0 as usize].finished_turn = true;

                        // DEBUG evidence of a network round: the AI team of a
                        // lockstep match has no client and no packet 06, so this is
                        // the only turn-close line the playtest harness can count.
                        if world.network_game {
                            tracing::debug!(
                                "network AI: team {} closed its turn",
                                self.player_team.0
                            );
                        }
                    }

                    false
                }
                _ => false,
            }
        } else {
            world.with_task_manager(|task_manager, world| {
                task_manager.end_turn(world, self.player_team);
            });
            true
        }
    }
    /// `AiPlayer::AreActionsPending` (`aiplayer.cpp:489`) — simplified: there are
    /// reminders or unfinished orders.
    pub(crate) fn are_actions_pending(&self, world: &GameState) -> bool {
        world.ai.task_manager.reminders_count() > 0
            || world
                .unit_list(UnitListKind::MobileLandSea)
                .iter()
                .chain(world.unit_list(UnitListKind::MobileAir).iter())
                .any(|id| {
                    world
                        .unit(*id)
                        .map(|unit| {
                            unit.team == self.player_team
                                && matches!(
                                    unit.state,
                                    crate::enums::UnitOrderState::InProgress
                                        | crate::enums::UnitOrderState::InTransition
                                )
                        })
                        .unwrap_or(false)
                })
    }
    /// `AiPlayer::RegisterReadyAndAbleUnits` (`aiplayer.cpp:481`).
    pub(crate) fn register_ready_and_able_units(&self, world: &mut GameState, kind: UnitListKind) {
        let ids: Vec<UnitId> = world.unit_list(kind).to_vec();

        for id in ids {
            let Some(unit) = world.unit(id).cloned() else {
                continue;
            };
            if unit.team != self.player_team || unit.hits == 0 || unit.speed == 0 {
                continue;
            }

            if crate::ai::task::task_is_ready_to_take_orders(world, id) {
                world.ai_append_reminder(
                    crate::ai::reminders::Reminder::Available { unit: id },
                    true,
                );
            }
        }
    }
    /// `AiPlayer::CheckAttacks` (`aiplayer.cpp:452`) — structurally: recompute
    /// the rating of attack tasks.
    pub(crate) fn check_attacks(&mut self, world: &mut GameState) {
        self.update_priority_tasks(world);
    }
    /// `AiPlayer::InvalidateThreatMaps` (`aiplayer.cpp:620`).
    pub fn invalidate_threat_maps(&mut self) {
        for map in &mut self.threat_maps {
            map.set_risk_level(0);
        }
    }
}

/// `AiPlayer::GetTeamClusterCoordinates` (`aiplayer.cpp:184`).
pub(crate) fn team_cluster_coordinates(world: &GameState, team: TeamId) -> Point {
    let mut sum_x: i64 = 0;
    let mut sum_y: i64 = 0;
    let mut count: i64 = 0;

    for kind in [
        UnitListKind::Stationary,
        UnitListKind::MobileLandSea,
        UnitListKind::MobileAir,
    ] {
        for id in world.unit_list(kind) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };
            if unit.team != team {
                continue;
            }

            sum_x += i64::from(unit.grid.x);
            sum_y += i64::from(unit.grid.y);
            count += 1;
        }
    }

    if count == 0 {
        return Point::ZERO;
    }

    Point::new((sum_x / count) as i16, (sum_y / count) as i16)
}

/// `AiPlayer::GetUnitClusterCoordinates` (`aiplayer.cpp:162`).
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn unit_cluster_coordinates(
    world: &GameState,
    team: TeamId,
    kind: UnitListKind,
) -> Point {
    let mut sum_x: i64 = 0;
    let mut sum_y: i64 = 0;
    let mut count: i64 = 0;

    for id in world.unit_list(kind) {
        let Some(unit) = world.unit(*id) else {
            continue;
        };
        if unit.team != team {
            continue;
        }

        sum_x += i64::from(unit.grid.x);
        sum_y += i64::from(unit.grid.y);
        count += 1;
    }

    if count == 0 {
        return Point::ZERO;
    }

    Point::new((sum_x / count) as i16, (sum_y / count) as i16)
}
