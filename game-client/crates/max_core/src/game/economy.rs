//! Economy: production, research and score graph of a team turn.
//! Split from `game` under HR-2.2; behaviour-neutral.

use super::*;

impl GameState {
    /// `GameManager_ManageEconomy` — updating the team's production, supply and
    /// research at the start of its turn.
    pub(crate) fn manage_economy(&mut self, team: TeamId) {
        // `team_units->OptimizeComplexes(team)` (`teamunits.cpp:170`):
        // `Access_UpdateResourcesTotal(complex)` — the complex stocks (including
        // mine mining by their `raw/fuel/gold_mining`) are recomputed at the start
        // of the turn; then `ProductionManager_OptimizeProduction` — turning
        // power producers on, turning consumers off on a deficit and
        // pausing constructions (`production_manager.cpp:830-901`).
        let complexes: Vec<crate::team::ComplexId> = self
            .team_units
            .get(team.0 as usize)
            .map(|units| {
                units
                    .complexes
                    .iter()
                    .map(|complex| complex.complex_id())
                    .collect()
            })
            .unwrap_or_default();

        self.update_complex_resources(team);

        for complex in &complexes {
            let _ = crate::power::optimize_complex(self, team, *complex, None, None, false);
        }

        for kind in [
            UnitListKind::MobileLandSea,
            UnitListKind::Stationary,
            UnitListKind::MobileAir,
        ] {
            let ids = self.lists[kind.index()].clone();
            for id in ids {
                let Some(unit) = self.unit(id) else { continue };
                if unit.team != team {
                    continue;
                }
                let mut unit = unit.clone();
                self.update_production(&mut unit);
                self.write_unit(id, unit);
            }
        }

        for kind in [
            UnitListKind::MobileLandSea,
            UnitListKind::Stationary,
            UnitListKind::MobileAir,
        ] {
            let ids = self.lists[kind.index()].clone();
            for id in ids {
                let Some(unit) = self.unit(id) else { continue };
                if unit.team != team || unit.orders == UnitOrder::Disable {
                    continue;
                }
                let mut unit = unit.clone();
                self.resupply(&mut unit);
                self.write_unit(id, unit);
            }
        }

        // Repeated optimization is **not** needed here: `update_production` does not
        // reset the pause of stationary factories (its decision was made by
        // `ProductionManager_OptimizeProduction` above), and
        // `Access_UpdateResourcesTotal` after distributing storages would restore the
        // complex cache to "inventory + mining" (C++ `ManageEconomy` does not do this).
        if let Some(team_info) = self.teams.get_mut(team.0 as usize) {
            for index in 0..RESEARCH_TOPIC_COUNT {
                let topic = team_info.research_topics[index];
                if topic.allocation != 0 && topic.turns_to_complete == 0 {
                    // `ResearchMenu_UpdateResearchProgress(team, i, 0)`:
                    // compute turns for the new level (C++ `manage_economy`).
                    crate::research::update_research_progress(
                        &mut team_info.research_topics[index],
                        crate::research::RESEARCH_TOPIC_FACTORS[index],
                        0,
                    );
                }
            }
        }
    }
    // -----------------------------------------------------------------------
    // Research (P6: `researchmenu.cpp` / `upgradecontrol.cpp`)
    // -----------------------------------------------------------------------

    /// `ResearchMenu_UpdateResearchProgress(team, topic, allocation)` —
    /// change the number of a topic's research centers and recompute progress.
    pub fn update_research_progress(
        &mut self,
        team: TeamId,
        topic: ResearchTopic,
        allocation: i32,
    ) {
        let index = topic as usize;
        if index >= RESEARCH_TOPIC_COUNT {
            return;
        }
        let Some(team_info) = self.teams.get_mut(team.0 as usize) else {
            return;
        };
        crate::research::update_research_progress(
            &mut team_info.research_topics[index],
            crate::research::RESEARCH_TOPIC_FACTORS[index],
            allocation,
        );
    }
    /// The current allocation of research centers by topic (C++
    /// `TeamInfo::research_topics[i].allocation`).
    pub fn research_allocation(&self, team: TeamId) -> [u32; RESEARCH_TOPIC_COUNT] {
        let mut result = [0u32; RESEARCH_TOPIC_COUNT];
        if let Some(info) = self.teams.get(team.0 as usize) {
            for (index, topic) in info.research_topics.iter().enumerate() {
                result[index] = topic.allocation;
            }
        }
        result
    }
    /// `ResearchMenu_OnClick_Done` (`researchmenu.cpp:518`): apply the new
    /// allocation of centers by topic.
    ///
    /// For each enabled `RESEARCH` center: if the target allocation
    /// has room for its topic — keep it; otherwise move it to the first topic with
    /// room (updating allocation `-1/+1`), and if there is no room — turn it off
    /// (`ORDER_POWER_OFF`/`INIT`, as in C++).
    ///
    /// Returns the actual allocation (C++ does not guarantee the sum equals the number
    /// of centers if the target exceeds the number of centers).
    ///
    /// This is the port of the whole `Done` handler; packet 09 carries the same
    /// `target` array, so [`crate::events::apply_packet_09`] delegates here and the
    /// owner and the peers run identical code.
    pub fn set_research_allocation(
        &mut self,
        team: TeamId,
        target: [u32; RESEARCH_TOPIC_COUNT],
    ) -> [u32; RESEARCH_TOPIC_COUNT] {
        let mut remaining = target;
        let ids = self.lists[UnitListKind::Stationary.index()].clone();

        for id in ids {
            let Some(unit) = self.unit(id).cloned() else {
                continue;
            };
            if unit.team != team
                || unit.unit_type != UnitType::ResearchCentre
                || unit.orders != UnitOrder::PowerOn
            {
                continue;
            }

            let old_index = unit.research_topic as usize;
            if old_index < RESEARCH_TOPIC_COUNT && remaining[old_index] > 0 {
                remaining[old_index] -= 1;
                continue;
            }

            let Some(new_index) = remaining.iter().position(|count| *count > 0) else {
                let mut unit = unit;
                unit_order::set_new_order_int(&mut unit, UnitOrder::PowerOff, UnitOrderState::Init);
                self.write_unit(id, unit);
                continue;
            };

            let mut unit = unit;
            if old_index < RESEARCH_TOPIC_COUNT {
                self.update_research_progress(team, unit.research_topic, -1);
            }
            let Some(new_topic) = ResearchTopic::try_from(new_index as u8).ok() else {
                continue;
            };
            unit.research_topic = new_topic;
            self.update_research_progress(team, new_topic, 1);
            remaining[new_index] -= 1;
            self.write_unit(id, unit);
        }

        self.research_allocation(team)
    }
    /// `ResearchMenu_NewTurn(team)` — the team's research turn: deduct
    /// allocation, complete levels, apply upgrades to current values.
    pub fn advance_research(&mut self, team: TeamId) -> Vec<crate::research::ResearchEvent> {
        let index = team.0 as usize;
        if index >= TEAM_SLOTS {
            return Vec::new();
        }
        let teams = &mut self.teams;
        let team_units = &mut self.team_units;
        crate::research::research_new_turn(&mut team_units[index], &mut teams[index], team)
    }
    /// Takes the research events of the last turn (for the HUD log).
    pub(crate) fn take_research_events(&mut self) -> Vec<crate::research::ResearchEvent> {
        std::mem::take(&mut self.research_events)
    }
    /// Takes combat sound events (for `AudioPlayer`).
    ///
    /// Accumulated by `PrepareFire`/`UnitsManager_StartExplosion`; the client reads
    /// them (`max_app::App::collect_combat_sounds`) right after the tick.
    pub(crate) fn take_unit_sounds(&mut self) -> Vec<UnitSound> {
        std::mem::take(&mut self.unit_sounds)
    }
    /// Takes the "enemy spotted" reports of the local player's team
    /// (`UnitInfo::SpotByTeam` → `RadarPing`, `unitinfo.cpp:2833-2834`).
    ///
    /// The facade turns them into [`crate::universe::GameEvent::EnemySpotted`];
    /// the client shows the `MESSAGE_BOX_NOTICE` «Enemy %s in radar range.»
    /// (`GameManager_NotifyEvent`, `game_manager.cpp:3458-3470`).
    pub(crate) fn take_spotted_reports(&mut self) -> Vec<UnitId> {
        std::mem::take(&mut self.spotted_reports)
    }
    /// Takes the sabotage reports — a successful capture or disable
    /// ([`SabotageReport`]).
    ///
    /// The facade turns them into [`crate::universe::GameEvent::Sabotage`]; the
    /// client shows the `GameManager_NotifyEvent` message and the voice
    /// (`game_manager.cpp:3445-3527`, `units_manager.cpp:4339-4488`).
    pub(crate) fn take_sabotage_reports(&mut self) -> Vec<SabotageReport> {
        std::mem::take(&mut self.sabotage_reports)
    }
    /// Takes the failed sabotage reports — a revealed or already-disabled target
    /// ([`SabotageFailureReport`]).
    ///
    /// The facade turns them into [`crate::universe::GameEvent::SabotageFailed`]; the
    /// client draws the side-correct message and voice
    /// (`units_manager.cpp:4287-4332`, `game_manager.cpp:3503-3515`).
    pub(crate) fn take_sabotage_failures(&mut self) -> Vec<SabotageFailureReport> {
        std::mem::take(&mut self.sabotage_failures)
    }
    /// Takes the combat notices — the victim's «under attack»/«destroyed» and the
    /// visible enemy's «destroyed at [x,y]» report of `UnitInfo::AttackUnit`
    /// (`unitinfo.cpp:1594-1610`).
    ///
    /// The facade turns them into [`crate::universe::GameEvent::Combat`]; a UI
    /// report and never part of the snapshot/CRC.
    pub(crate) fn take_combat_notices(&mut self) -> Vec<crate::game::CombatNotice> {
        std::mem::take(&mut self.combat_notices)
    }
    /// Takes the reaction-fire reports (`V_M250`) — a UI report, never part of the
    /// snapshot/CRC.
    pub(crate) fn take_reaction_fire_reports(&mut self) -> Vec<UnitId> {
        std::mem::take(&mut self.reaction_fire_reports)
    }
    /// Takes the own-submarine-spotted reports (`V_M201`).
    pub(crate) fn take_submarine_spotted_reports(&mut self) -> Vec<UnitId> {
        std::mem::take(&mut self.submarine_spotted_reports)
    }
    /// Takes the first-gold reports (`V_M276`).
    pub(crate) fn take_gold_earned_reports(&mut self) -> Vec<TeamId> {
        std::mem::take(&mut self.gold_earned_reports)
    }
    /// Takes the low-ammo reports (`V_M270`, voiced only for the selected unit).
    pub(crate) fn take_ammo_low_reports(&mut self) -> Vec<UnitId> {
        std::mem::take(&mut self.ammo_low_reports)
    }
    /// Takes the enemy-ecosphere reports (`V_M098 + team * 2`).
    pub(crate) fn take_enemy_ecosphere_reports(&mut self) -> Vec<TeamId> {
        std::mem::take(&mut self.enemy_ecosphere_reports)
    }
    /// `UnitInfo::UpdateProduction` (`unitinfo.cpp:2904`) — reset of speeds,
    /// shots, supply and **distribution of the complex stock over building storages** at
    /// the start of the turn.
    ///
    /// The exact C++ order:
    /// 1. a mobile builder in `ORDER_BUILD` pays with raw material
    ///    (`Cargo_GetRawConsumptionRate`), having first cut `build_rate` to
    ///    `BuildMenu_GetMaxPossibleBuildRate`;
    /// 2. `COMMTWR` in `ORDER_POWER_ON` adds gold to the team
    ///    (`Cargo_GetGoldConsumptionRate` = 5);
    /// 3. `GREENHSE` in `ORDER_POWER_ON` — `++storage` and `++team_points`;
    /// 4. shots/speed/disable;
    /// 5. if the unit has a complex — `storage = min(complex.<field>,
    ///    ATTRIB_STORAGE)`, `complex.<field> -= storage`.
    ///
    /// Step 5 is the "mine mining → storages" transfer: `Access_UpdateResourcesTotal`
    /// (see [`Self::update_complex_resources`]) puts the mining into the complex field,
    /// and here it is distributed over storages (`ADUMP`/`FDUMP`/`GOLDSM` etc.).
    /// The remainder beyond the `ATTRIB_STORAGE` sum stays in the complex field and is lost
    /// on the next recomputation — as in C++.
    pub fn update_production(&mut self, unit: &mut UnitInfo) {
        let team_index = unit.team.0 as usize;

        // The mobile builder's pause flag is recomputed every turn:
        // only the payment branch below sets `true`. The pause of a **stationary**
        // factory belongs to `ProductionManager::progress` (the power
        // optimizer) and is not reset here — otherwise the shutdown decision
        // would be lost between `ManageEconomy` and `ProgressBuildState`.
        if unit.is_ground() || unit.is_amphibious() {
            unit.build_paused = false;
        }

        if unit.orders == UnitOrder::Build
            && unit.state != UnitOrderState::UnitReady
            && (unit.is_ground() || unit.is_amphibious())
        {
            let max_rate = crate::production::max_possible_build_rate(
                unit.unit_type,
                i32::from(unit.build_time),
                i32::from(unit.storage),
            );

            if max_rate >= 0 {
                unit.build_rate = unit.build_rate.min(max_rate as u16);
            }

            let target_turns = unit
                .build_list
                .first()
                .and_then(|unit_type| {
                    self.team_units.get(team_index).map(|units| {
                        units
                            .current_unit_values(*unit_type as u16)
                            .get_attribute(ATTRIB_TURNS)
                    })
                })
                .unwrap_or(0);

            let skip_for_ai = self
                .teams
                .get(team_index)
                .is_some_and(|info| info.team_type == TeamKind::Computer)
                && self.ai.settings.opponent >= crate::enums::Opponent::Master as u8
                && target_turns <= 1;

            if !skip_for_ai {
                // C++ `storage -= Cargo_GetRawConsumptionRate(unit_type,
                // build_rate)` (`unitinfo.cpp:2914`) charges raw material **always**
                // and lets the storage go negative; `GameManager_SpawnNewUnits`
                // then advances `build_time` anyway, and the construction
                // "completes on debt". The port must keep the resource
                // non-negative, so charging happens only with
                // a sufficient remainder, and an unpaid turn is marked
                // `build_paused` — such a turn makes no progress
                // (`production::spawn_units`).
                let cost = cargo_raw_consumption_rate(unit.unit_type, i32::from(unit.build_rate));

                if cost > 0 {
                    if i32::from(unit.storage) >= cost {
                        unit.storage -= cost as i16;
                    } else {
                        unit.build_paused = true;
                    }
                }
            }
        }

        let mut first_gold = false;

        if unit.unit_type == UnitType::GoldRefinery && unit.orders == UnitOrder::PowerOn {
            if let Some(team_units) = self.team_units.get_mut(team_index) {
                let reserves = team_units.gold();
                let income = cargo_gold_consumption_rate(UnitType::GoldRefinery).max(0) as u32;
                team_units.set_gold(reserves.wrapping_add(income));
                // `unitinfo.cpp:2924-2925`: the first gold of the player's team is
                // voiced with `V_M276`.
                first_gold = reserves == 0 && income > 0 && unit.team == self.player_team;
            }
        }

        if first_gold {
            self.gold_earned_reports.push(unit.team);
        }

        if unit.unit_type == UnitType::EcoSphere && unit.orders == UnitOrder::PowerOn {
            unit.storage = unit.storage.wrapping_add(1);

            let first_enemy_point = if let Some(info) = self.teams.get_mut(team_index) {
                info.team_points = info.team_points.wrapping_add(1);
                info.team_points == 1 && unit.team != self.player_team
            } else {
                false
            };

            // `unitinfo.cpp:2933-2935`: the first enemy ecosphere point
            // (`V_M098 + team * 2`).
            if first_enemy_point {
                self.enemy_ecosphere_reports.push(unit.team);
            }
        }

        let base = unit.base_values;
        let rounds = base.get_attribute(ATTRIB_ROUNDS);

        // Owner item 2.1: observation-only trace of the writer that restores
        // shots at the unit's own turn start (`unitinfo.cpp:2939-2954`).
        let shots_before = unit.shots;

        if rounds > 0 {
            if rounds > i32::from(unit.ammo) {
                unit.shots = unit.ammo;

                // `unitinfo.cpp:2943-2944`: the selected unit's low ammo is voiced
                // with `V_M270`; the selected check belongs to the client.
                if unit.team == self.player_team {
                    self.ammo_low_reports.push(unit.id);
                }
            } else if rounds != i32::from(unit.shots) {
                unit.shots = rounds as u8;
            }
        }

        unit.speed = base.get_attribute(ATTRIB_SPEED) as u16;

        crate::shots_trace::trace_shots_write(
            self,
            unit,
            "economy::update_production",
            shots_before,
        );

        if unit.speed > 0 {
            for spotted in unit.spotted_by_team.iter_mut() {
                *spotted = false;
            }
        }

        if (unit.orders == UnitOrder::Disable
            || (unit.orders == UnitOrder::Idle && unit.prior_orders == UnitOrder::Disable))
            && unit.team != TeamId::ALIEN
        {
            // A disable that ended at zero stays zero.
            if unit.disabled_turns_remaining > 0 {
                unit.disabled_turns_remaining -= 1;
            }

            if unit.disabled_turns_remaining == 0 {
                if unit.orders == UnitOrder::Idle {
                    unit.prior_orders = UnitOrder::Await;
                    unit.prior_state = UnitOrderState::ExecutingOrder;
                } else {
                    unit_order::restore_orders(unit);

                    // A hit during disable left DISABLE
                    // as a deferred order; `RestoreOrders` preserves it
                    // for powered buildings.
                    if unit.orders == UnitOrder::Disable {
                        unit.prior_orders = UnitOrder::PowerOff;
                        unit.prior_state = UnitOrderState::ExecutingOrder;

                        unit_order::restore_orders(unit);
                    }
                }
            }
        }

        if unit.state == UnitOrderState::ReadyToExecuteOrder {
            unit.state = UnitOrderState::ExecutingOrder;
        }

        // `if (complex) { storage = min(complex-><field>, ATTRIB_STORAGE);
        // complex-><field> -= storage; }` (`unitinfo.cpp:3004`).
        if let Some(complex) = unit.complex {
            let capacity = unit.base_values.get_attribute(ATTRIB_STORAGE);
            let cargo = cargo_type_of(unit.unit_type);

            let pulled = state_complex_pull(self, unit.team, complex, cargo, capacity);

            if let Some(value) = pulled {
                unit.storage = value as i16;
            }
        }
    }
    /// `UnitInfo::Resupply` (`unitinfo.cpp:2885`) — ammo replenishment from
    /// the complex stock (`Complex::GetCargoInfo` + `Complex::Transfer(-1,0,0)`)
    /// and regeneration.
    ///
    /// `Regenerate()` (green alien units) is absent from the model —
    /// TODO, as in the rest of the port.
    pub fn resupply(&mut self, unit: &mut UnitInfo) {
        if unit.is_complex_member()
            && unit.base_values.get_attribute(ATTRIB_ATTACK) > 0
            && unit.base_values.get_attribute(ATTRIB_ROUNDS) > i32::from(unit.ammo)
        {
            let Some(complex) = unit.complex else {
                return;
            };
            let (materials, _) = crate::alloc::get_cargo_info(self, unit.team, complex);

            if materials.raw > 0 {
                unit.ammo = unit.base_values.get_attribute(ATTRIB_AMMO) as u8;
                crate::transfer::complex_transfer(self, unit.team, complex, -1, 0, 0);
            }
        }
    }
    /// `GameManager_UpdateScoreGraph` (`game_manager.cpp:2078`): shift the score
    /// graph one place left, the last element — the team's current points.
    pub fn update_score_graph(&mut self) {
        for team in 0..PLAYER_TEAM_COUNT {
            let points = self.teams[team].team_points;
            let graph = &mut self.teams[team].score_graph;
            graph.copy_within(1..SCORE_GRAPH_LEN, 0);
            graph[SCORE_GRAPH_LEN - 1] = points as i16;
        }
    }
}
