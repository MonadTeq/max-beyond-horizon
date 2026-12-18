//! ProductionManager construction, queue and build-rate control.
//! Split from `production` under HR-2.2; behaviour-neutral.

use super::*;

impl<'a> ProductionManager<'a> {
    /// A manager for the team.
    pub(crate) fn new(state: &'a mut GameState, team: TeamId) -> Self {
        Self { state, team }
    }
    /// The manager's team.
    pub const fn team(&self) -> TeamId {
        self.team
    }
    /// `Builder_GetBuildableUnits` for a builder.
    pub fn buildable(&self, builder: UnitType) -> &'static [UnitType] {
        buildable_units(builder)
    }
    /// `BuildMenu_GetTurnsToBuild` for a type.
    pub fn turns_to_build(&self, unit_type: UnitType) -> i32 {
        turns_to_build(self.state, self.team, unit_type)
    }
    /// The unit's current build queue (a copy).
    pub fn queue(&self, unit_id: UnitId) -> Vec<UnitType> {
        self.state
            .unit(unit_id)
            .map(|unit| unit.build_list.clone())
            .unwrap_or_default()
    }
    /// `FactoryBuildMenu::AddSelection` — add a type to the end of the queue.
    ///
    /// For a mobile builder the queue is exactly one element (`Build` replaces
    /// the selection, like `MobileBuildMenu::Build`: `build_list.Clear(); PushBack`).
    pub fn enqueue(&mut self, unit_id: UnitId, unit_type: UnitType) -> Result<usize, BuildError> {
        let Some(mut unit) = self.state.unit(unit_id).cloned() else {
            return Err(BuildError::NotABuilder);
        };

        if unit.team != self.team || !is_builder(unit.unit_type) {
            return Err(BuildError::NotABuilder);
        }

        if !can_build(unit.unit_type, unit_type) {
            return Err(BuildError::NotBuildable);
        }

        if is_mobile_builder(unit.unit_type) {
            unit.build_list.clear();
            unit.repeat_build = false;
        }

        unit.build_list.push(unit_type);
        let len = unit.build_list.len();
        self.state.write_unit(unit_id, unit);

        Ok(len)
    }
    /// `FactoryBuildMenu::RemoveSelection` — remove the last selected type.
    pub fn dequeue_last(&mut self, unit_id: UnitId) -> bool {
        let Some(mut unit) = self.state.unit(unit_id).cloned() else {
            return false;
        };

        if unit.build_list.pop().is_none() {
            return false;
        }

        self.state.write_unit(unit_id, unit);
        true
    }
    /// `SetRepeatBuildState` (the `Repeat` button).
    pub fn set_repeat(&mut self, unit_id: UnitId, repeat: bool) -> bool {
        let Some(mut unit) = self.state.unit(unit_id).cloned() else {
            return false;
        };

        if !is_factory(unit.unit_type) {
            return false;
        }

        unit.repeat_build = repeat;
        self.state.write_unit(unit_id, unit);
        true
    }
    /// Repeat state.
    pub fn repeat(&self, unit_id: UnitId) -> bool {
        self.state
            .unit(unit_id)
            .map(|unit| unit.repeat_build)
            .unwrap_or(false)
    }
    /// Selected build rate (`GetBuildRate`).
    pub fn build_rate(&self, unit_id: UnitId) -> u16 {
        self.state
            .unit(unit_id)
            .map(|unit| unit.build_rate)
            .unwrap_or(1)
    }
    /// `SetBuildRate` with a clamp by `BuildMenu_GetMaxPossibleBuildRate`.
    ///
    /// Before `Build` (`build_time == 0`) the rate is limited by the queue head's
    /// time, otherwise the 2×/4× buttons could not be pressed before the order.
    pub fn set_build_rate(&mut self, unit_id: UnitId, rate: u16) -> bool {
        let Some(mut unit) = self.state.unit(unit_id).cloned() else {
            return false;
        };

        let storage = if is_factory(unit.unit_type) {
            i32::from(i16::MAX)
        } else {
            i32::from(unit.storage)
        };
        let build_time = if unit.build_time > 0 {
            i32::from(unit.build_time)
        } else {
            unit.build_list
                .first()
                .map(|unit_type| self.turns_to_build(*unit_type))
                .unwrap_or(1)
                .max(1)
        };
        let max_rate = max_possible_build_rate(unit.unit_type, build_time, storage);
        let rate = i32::from(rate.max(1)).min(max_rate.max(1)) as u16;

        unit.build_rate = rate;
        self.state.write_unit(unit_id, unit);
        true
    }
    /// `BuildMenu::Build` — fix the queue head and issue `ORDER_BUILD`.
    ///
    /// For a mobile builder the site is searched by [`find_build_site`]
    /// (`UnitsManager_IssueBuildOrder`), for a factory no cell is needed.
    pub fn commit(&mut self, unit_id: UnitId) -> Result<BuildReport, BuildError> {
        let Some(mut unit) = self.state.unit(unit_id).cloned() else {
            return Err(BuildError::InvalidTeam);
        };

        if unit.team != self.team {
            return Err(BuildError::InvalidTeam);
        }

        if !is_builder(unit.unit_type) {
            return Err(BuildError::NotABuilder);
        }

        let Some(&unit_type) = unit.build_list.first() else {
            return Err(BuildError::EmptyQueue);
        };

        if !can_build(unit.unit_type, unit_type) {
            return Err(BuildError::NotBuildable);
        }

        let site = if is_mobile_builder(unit.unit_type) {
            match find_build_site(self.state, self.team, unit_type, unit.grid) {
                Some(site) => site,
                None => return Err(BuildError::NoSite),
            }
        } else {
            unit.grid
        };

        // `UnitInfo::GetTurnsToBuild` (`unitinfo.cpp:3398-3403`): a speed change
        // re-issues `ORDER_BUILD` for the same queue head, so `build_time` keeps the
        // remaining work instead of restarting from the full `ATTRIB_TURNS`
        // (`FactoryBuildMenu::GetTurnsToBuild`, `buildmenu.cpp:1158-1169`).
        let turns = order_build_time(self.state, &unit, unit_type);
        let storage = if is_factory(unit.unit_type) {
            i32::from(i16::MAX)
        } else {
            i32::from(unit.storage)
        };
        let max_rate = max_possible_build_rate(unit.unit_type, turns, storage);
        let build_rate = i32::from(unit.build_rate.max(1)).min(max_rate.max(1)) as u16;
        let builder_type = unit.unit_type;

        // `MobileBuildMenu::Build` (`buildmenu.cpp:903-906`): at 1× rate
        // all raw material must be on hand — `storage >= rate(1) * turns`, otherwise
        // the `_(c529)` message and the order is not issued. C++ computes by
        // `Cargo_GetRawConsumptionRate(unit->GetUnitType(), 1)` and `turns_to_build`
        // from `BuildMenu_GetTurnsToBuild`.
        if is_mobile_builder(builder_type)
            && build_rate == 1
            && i32::from(unit.storage)
                < crate::victory::cargo_raw_consumption_rate(builder_type, 1) * turns
        {
            return Err(BuildError::NotEnoughMaterials);
        }

        let prior_orders = unit.orders;
        let prior_state = unit.state;

        unit.build_time = turns.min(i32::from(u8::MAX)) as u8;
        unit.build_rate = build_rate;
        unit.target_grid = site;
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::Init;
        unit.build_paused = false;
        self.state.write_unit(unit_id, unit.clone());

        // `ORDER_BUILD` with a target: the build cell in `order_data.move_to`.
        let mut data = self.state.order_data(unit_id);
        data.move_to = site;
        self.state.set_order_data(unit_id, data);

        // `UnitInfo::StartBuilding` (`unitinfo.cpp:2751-2794`) would immediately charge
        // `complex->material/power/workers` and call
        // `GameManager_OptimizeProduction` (`game_manager.cpp:2555-2584`):
        // on a shortage `ValidateIndustry` (`production_manager.cpp:677-711`)
        // interrupts the order. The port does not lose the queue: it checks the balance before starting and
        // returns `BuildError`, leaving `build_list` untouched.
        if is_factory(builder_type) {
            let Some(complex) = unit.complex else {
                let mut unit = self.state.unit(unit_id).cloned().unwrap_or(unit);
                unit.build_time = 0;
                unit.orders = prior_orders;
                unit.state = prior_state;
                unit.build_paused = false;
                self.state.write_unit(unit_id, unit);
                return Err(BuildError::NotEnoughMaterials);
            };

            let is_player = self
                .state
                .teams
                .get(self.team.0 as usize)
                .is_some_and(|info| info.team_type == TeamKind::Player);
            let outcome = crate::power::optimize_complex(
                self.state,
                self.team,
                complex,
                Some(unit_id),
                Some(unit_id),
                is_player,
            );

            if let Some(message) = outcome.message.as_ref() {
                self.state.push_industry_message(message.clone());
            }

            if outcome.paused.iter().any(|(id, _)| *id == unit_id) {
                let mut unit = self.state.unit(unit_id).cloned().unwrap_or(unit);
                unit.build_time = 0;
                unit.orders = prior_orders;
                unit.state = prior_state;
                unit.build_paused = false;
                self.state.write_unit(unit_id, unit);
                let shortage = outcome
                    .paused
                    .iter()
                    .find(|(id, _)| *id == unit_id)
                    .map(|(_, shortage)| *shortage)
                    .unwrap_or(crate::power::Shortage::Raw);
                return Err(crate::power::shortage_build_error(shortage));
            }
        }

        // In C++ `UnitInfo::StartBuilding` is called synchronously from `Build`:
        // `DeployConstructionSiteUtilities` + `PrepareConstructionSite`.
        // The site is placed immediately so it is visible on the order frame, and
        // the order machine (`start_building`) does not duplicate it.
        if is_mobile_builder(builder_type) {
            crate::production::clear_abandoned_sites(self.state, self.team, unit_id, site);
            let _ = deploy_construction_site(self.state, unit_id, unit_type, site);
        }

        Ok(BuildReport {
            unit_type,
            turns,
            build_rate,
            cost_per_turn: cost_per_turn(builder_type, i32::from(build_rate)),
            site,
        })
    }
    /// `UnitInfo::CancelBuilding` — abort the construction and clear the queue.
    ///
    /// Charges for past turns are not refunded (in C++ the material is also
    /// not refunded), the queue is cleared.
    pub fn cancel(&mut self, unit_id: UnitId) -> bool {
        let Some(mut unit) = self.state.unit(unit_id).cloned() else {
            return false;
        };

        if unit.team != self.team {
            return false;
        }

        if unit.build_list.is_empty() && unit.build_time == 0 {
            return false;
        }

        if unit.orders == UnitOrder::Build {
            unit.orders = if unit.state == UnitOrderState::BuildCancel {
                UnitOrder::HaltBuilding
            } else {
                UnitOrder::HaltBuilding2
            };
        }

        unit.state = UnitOrderState::BuildCancel;
        unit.build_list.clear();
        unit.build_time = 0;
        self.state.write_unit(unit_id, unit);
        true
    }
    /// Production turn: power optimization → per-turn charging →
    /// `SpawnNewUnits` (C++ order).
    ///
    /// Returns events (spawns/stops) in C++ order — for the HUD log and
    /// tests.
    pub fn progress(&mut self) -> Vec<ProductionEvent> {
        let (mut events, paused) = self.charge_units();
        events.extend(self.spawn_units(&paused));

        // `GameManager_ProgressBuildState` (`game_manager.cpp:8183-8204`):
        // after `SpawnNewUnits` C++ recomputes the complexes once more and calls
        // `ProductionManager_OptimizeProduction`. Factories in `UNIT_READY` no longer
        // consume power, so surplus producers are turned off.
        let team = self.team;
        let complexes = self.team_complexes();
        for complex in complexes {
            let _ = crate::power::optimize_complex(self.state, team, complex, None, None, false);
        }

        events
    }
    /// Team complexes in `TeamUnits::complexes` order (ascending id).
    pub(crate) fn team_complexes(&self) -> Vec<crate::team::ComplexId> {
        self.state
            .team_units
            .get(self.team.0 as usize)
            .map(|units| {
                units
                    .complexes
                    .iter()
                    .map(|complex| complex.complex_id())
                    .collect()
            })
            .unwrap_or_default()
    }
}
