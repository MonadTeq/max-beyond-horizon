//! Per-turn charging, spawning, clearing and the GameState production entry points.
//! Split from `production` under HR-2.2; behaviour-neutral.

use super::*;

impl<'a> ProductionManager<'a> {
    /// `GameManager_ManageEconomy` → `GameManager_UpdateProductions`
    /// (`UnitInfo::UpdateProduction`): charging the per-turn rate.
    ///
    /// The mobile builder has already paid in raw material from its storage in
    /// [`crate::game::GameState::update_production`]; the factory pays here
    /// **with its complex's materials** (`Cargo_GetRawConsumptionRate` →
    /// [`complex_raw_materials`]) — like C++ `UnitInfo::StartBuilding`/
    /// `Cargo_GetNetProduction`.
    ///
    /// Before charging, every complex goes through
    /// [`crate::power::optimize_complex`] (C++
    /// `TeamUnits::OptimizeComplexes`): power producers are turned on,
    /// consumers are turned off on a deficit, constructions without power/workers
    /// are paused.
    ///
    /// Returns events and the set of constructions that **do not
    /// advance** this turn due to a resource shortage (C++ `ValidateIndustry` interrupts
    /// the construction; the port pauses it — see the module header).
    pub(crate) fn charge_units(&mut self) -> (Vec<ProductionEvent>, Vec<UnitId>) {
        let mut events = Vec::new();
        let mut paused = Vec::new();
        let team = self.team;
        let is_player = self
            .state
            .teams
            .get(team.0 as usize)
            .is_some_and(|info| info.team_type == TeamKind::Player);

        // `TeamUnits::OptimizeComplexes(team)` + `ProductionManager_OptimizeProduction`:
        // the pause and producer-mode decision is made before charging.
        let mut pause_reason: Vec<(UnitId, crate::power::Shortage)> = Vec::new();
        let complexes = self.team_complexes();

        for complex in complexes {
            let outcome =
                crate::power::optimize_complex(self.state, team, complex, None, None, is_player);

            if let Some(message) = outcome.message.as_ref() {
                self.state.push_industry_message(message.clone());
            }

            for (id, shortage) in outcome.paused {
                paused.push(id);
                pause_reason.push((id, shortage));
            }
        }

        for kind in CHARGE_LIST_ORDER {
            let ids = self.state.unit_list(kind).to_vec();

            for id in ids {
                let Some(unit) = self.state.unit(id).cloned() else {
                    continue;
                };

                if unit.team != team || unit.build_list.is_empty() || unit.build_time == 0 {
                    continue;
                }

                // C++ charges only during `ORDER_BUILD`
                // (`UnitInfo::UpdateProduction`/`StartBuilding`).
                if unit.orders != UnitOrder::Build {
                    continue;
                }

                if unit.state == UnitOrderState::UnitReady {
                    continue;
                }

                // `max_allowed_build_rate`: buildings are not limited by storage.
                let storage = if is_factory(unit.unit_type) {
                    i32::from(i16::MAX)
                } else {
                    i32::from(unit.storage)
                };
                let max_rate =
                    max_possible_build_rate(unit.unit_type, i32::from(unit.build_time), storage);
                // For a mobile builder `UnitInfo::UpdateProduction` has already
                // this turn cut `build_rate` by storage **and** charged raw material
                // exactly by it; a repeated computation over the reduced `storage` would cut
                // the rate a second time, and the port's "gold" would stop
                // matching the consumed raw material (the `Cost` column).
                let mobile_land = unit.is_ground() || unit.is_amphibious();
                let build_rate = if mobile_land {
                    i32::from(unit.build_rate.max(1))
                } else {
                    i32::from(unit.build_rate.max(1))
                        .min(max_rate.max(1))
                        .max(1)
                };

                // A mobile builder pays **in raw material from its storage** (C++
                // `Cargo_GetRawConsumptionRate` → `UnitInfo::UpdateProduction`),
                // rather than team gold; the payment fact is already computed there
                // (`build_paused`). A turn without payment does not advance the construction.
                if mobile_land {
                    if unit.build_paused {
                        paused.push(id);
                        events.push(ProductionEvent {
                            builder: id,
                            unit_type: unit.build_list[0],
                            spawned: None,
                            kind: ProductionEventKind::PausedNoResources,
                        });
                    }

                    continue;
                }

                let cost = cost_per_turn(unit.unit_type, build_rate);

                // A construction the power optimizer paused (C++
                // `ProductionManager::ValidateIndustry`, `production_manager.cpp:677-711`)
                // stays in `ORDER_BUILD` but is marked `build_paused`: it spends no RAW
                // this turn and does not advance (`GameManager_SpawnNewUnits`,
                // `game_manager.cpp:8078`), the queue and `build_time` are kept.
                // The pause decision of this very turn carries the reason; a pause
                // left over without one is still honoured (silently) — a paused
                // factory never pays.
                if unit.build_paused {
                    paused.push(id);

                    if let Some((_, shortage)) =
                        pause_reason.iter().find(|(unit_id, _)| *unit_id == id)
                    {
                        events.push(ProductionEvent {
                            builder: id,
                            unit_type: unit.build_list[0],
                            spawned: None,
                            kind: pause_event_kind(*shortage),
                        });
                    }

                    continue;
                }

                // C++ `UnitInfo::StartBuilding` (`unitinfo.cpp:2757`):
                // `complex->material -= Cargo_GetRawConsumptionRate(...)`;
                // `Cargo_GetNetProduction` (`cargo.cpp:88-95`) subtracts the rate
                // every turn while `ORDER_BUILD` and the state is not `UNIT_READY`.
                // Materials — of the **factory's complex** ([`complex_raw_materials`]),
                // not of the whole team: a factory without a connected storage
                // (`ADUMP`/mine) stands still, as in the oracle.
                let Some(complex) = unit.complex else {
                    paused.push(id);
                    events.push(ProductionEvent {
                        builder: id,
                        unit_type: unit.build_list[0],
                        spawned: None,
                        kind: ProductionEventKind::PausedNoMaterials,
                    });
                    continue;
                };

                if !spend_complex_raw_materials(self.state, team, complex, cost) {
                    paused.push(id);
                    events.push(ProductionEvent {
                        builder: id,
                        unit_type: unit.build_list[0],
                        spawned: None,
                        kind: ProductionEventKind::PausedNoMaterials,
                    });
                    continue;
                }
            }
        }

        (events, paused)
    }
    /// `GameManager_SpawnNewUnits` for all four lists in C++ order.
    ///
    /// `paused` — constructions not paid for this turn: they do not
    /// advance and do not spawn units.
    pub(crate) fn spawn_units(&mut self, paused: &[UnitId]) -> Vec<ProductionEvent> {
        let mut events = Vec::new();
        let team = self.team;

        for kind in PROGRESS_LIST_ORDER {
            let ids = self.state.unit_list(kind).to_vec();

            for id in ids {
                if paused.contains(&id) {
                    continue;
                }

                let Some(unit) = self.state.unit(id).cloned() else {
                    continue;
                };

                if unit.team != team || unit.build_time == 0 {
                    continue;
                }

                // `GameManager_SpawnNewUnits` (`game_manager.cpp:8078`) advances
                // `build_time` for the bulldozer too (`ORDER_CLEAR`, empty queue):
                // at zero `UnitInfo::SpawnNewUnit` is called, which demolishes
                // the rubble and takes its cargo.
                if unit.build_list.is_empty() && unit.unit_type != UnitType::Bulldozer {
                    continue;
                }

                if matches!(
                    unit.orders,
                    UnitOrder::HaltBuilding | UnitOrder::HaltBuilding2
                ) {
                    continue;
                }

                // Only a **running** construction advances: a stationary factory that
                // was switched off (`ORDER_POWER_OFF`/`ORDER_DISABLE`), is ready
                // (`UNIT_READY`) or was paused by the power optimizer (`build_paused`)
                // spends no RAW and produces nothing — `GameManager_SpawnNewUnits`
                // (`game_manager.cpp:8078`) advances the construction that
                // `Cargo_GetNetProduction` charged for ([`is_construction_running`]).
                if unit.build_paused
                    || (is_factory(unit.unit_type) && !is_construction_running(&unit))
                {
                    continue;
                }

                if i32::from(unit.build_time) <= i32::from(unit.build_rate.max(1)) {
                    events.push(self.spawn_new_unit(id));
                } else {
                    let mut unit = unit;
                    unit.build_time = unit.build_time.saturating_sub(unit.build_rate.max(1) as u8);
                    self.state.write_unit(id, unit);
                }
            }
        }

        events
    }
    /// `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3441-3487`), the `BULLDOZR` branch:
    /// the rubble is cleared.
    ///
    /// C++ demolishes `SMLRUBLE`/`LRGRUBLE` on the bulldozer's cell (for the large one also
    /// `+1` on both axes), takes their `storage` (the rubble cargo) for itself, clamps to
    /// `ATTRIB_STORAGE`, removes the cell utilities, returns the idle pose
    /// (`image_index - 8`) and goes `ORDER_AWAIT`/`EXECUTING_ORDER`. For **building**
    /// rubble the constructor-style drive-off follows: `move_to = grid` and
    /// `AWAIT_TAPE_POSITIONING`/`DEINIT` (`:3475-3480`) — `PositionInTape` slides the
    /// bulldozer out of the tape centre it was driven into by `StartClearing`.
    pub(crate) fn finish_bulldozer_clearing(&mut self, id: UnitId) -> ProductionEvent {
        let Some(mut builder) = self.state.unit(id).cloned() else {
            return ProductionEvent {
                builder: id,
                unit_type: UnitType::Bulldozer,
                spawned: None,
                kind: ProductionEventKind::NoSpawnCell,
            };
        };

        let parent = builder
            .parent_unit
            .and_then(|parent_id| self.state.unit(parent_id).cloned());
        let limit = if parent
            .as_ref()
            .is_some_and(|parent| parent.unit_type == UnitType::LargeRubble)
        {
            1
        } else {
            0
        };
        let drive_off = parent
            .as_ref()
            .is_some_and(|parent| parent.flags & unit_flags::BUILDING != 0);

        let mut storage = i32::from(builder.storage);

        for dx in 0..=limit {
            for dy in 0..=limit {
                let cell = Point::new(builder.grid.x + dx, builder.grid.y + dy);

                for rubble_id in self.state.units_at(cell).to_vec() {
                    let Some(rubble) = self.state.unit(rubble_id) else {
                        continue;
                    };

                    if matches!(
                        rubble.unit_type,
                        UnitType::SmallRubble | UnitType::LargeRubble
                    ) {
                        storage += i32::from(rubble.storage);
                        self.state.destroy_unit(rubble_id);
                    }
                }
            }
        }

        crate::access::destroy_utilities(self.state, builder.grid, false, false, false, false);

        let capacity = builder
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_STORAGE);
        builder.storage = storage.min(capacity).clamp(0, i32::from(i16::MAX)) as i16;
        // `DrawSpriteFrame(image_index - 8)` — back to the idle pose.
        builder.image_index = builder.image_index.saturating_sub(8);
        builder.orders = UnitOrder::Await;
        builder.state = UnitOrderState::ExecutingOrder;
        builder.build_time = 0;
        builder.build_paused = false;
        builder.parent_unit = None;
        builder.target_grid = builder.grid;
        let clear_grid = builder.grid;
        self.state.write_unit(id, builder);

        if drive_off {
            // `move_to_grid_x/y = grid_x/grid_y` (`unitinfo.cpp:3475-3477`): the
            // pixel is still in the tape centre, so `GetTargetUnitAngle` turns the
            // bulldozer to the diagonal opposite of its entry — the same drive-off
            // a cancelled construction uses (`CancelBuilding`, `:4280-4286`).
            let mut data = self.state.order_data(id);
            data.move_to = clear_grid;
            self.state.set_order_data(id, data);

            let Some(mut unit) = self.state.unit(id).cloned() else {
                return ProductionEvent {
                    builder: id,
                    unit_type: UnitType::Bulldozer,
                    spawned: None,
                    kind: ProductionEventKind::NoSpawnCell,
                };
            };
            if crate::unit_order::set_new_order_int(
                &mut unit,
                UnitOrder::AwaitTapePositioning,
                UnitOrderState::TapePositioningDeinit,
            ) {
                self.state.remove_path_request(id);
            }
            self.state.write_unit(id, unit);
        }

        ProductionEvent {
            builder: id,
            unit_type: UnitType::Bulldozer,
            spawned: None,
            kind: ProductionEventKind::RubbleCleared,
        }
    }
    /// `UnitInfo::SpawnNewUnit` — spawning a unit/completing a building.
    pub(crate) fn spawn_new_unit(&mut self, id: UnitId) -> ProductionEvent {
        let team = self.team;
        let Some(builder) = self.state.unit(id).cloned() else {
            return ProductionEvent {
                builder: id,
                unit_type: UnitType::Tank,
                spawned: None,
                kind: ProductionEventKind::NoSpawnCell,
            };
        };

        // `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3441-3487`), BULLDOZR branch:
        // rubble clearing is complete — the rubble is demolished, its cargo goes
        // to the bulldozer.
        if builder.unit_type == UnitType::Bulldozer {
            return self.finish_bulldozer_clearing(id);
        }

        let Some(&unit_type) = builder.build_list.first() else {
            return ProductionEvent {
                builder: id,
                unit_type: builder.unit_type,
                spawned: None,
                kind: ProductionEventKind::NoSpawnCell,
            };
        };

        let factory = is_factory(builder.unit_type);
        // `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3489-3494`): a stationary
        // factory places the ready unit **on its own cell** —
        // `UnitsManager_DeployUnit(GetConstructedUnitType(), team, GetComplex(),
        // position_x = this->grid_x, position_y = this->grid_y, …)`. A free
        // adjacent cell is not searched: the unit is "inside" the factory until the player's order.
        let cell = if factory {
            builder.grid
        } else {
            // C++ `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3529-3534`): the mobile
            // builder places the building on the **construction site decal at its
            // own cell** (`Access_GetConstructionUtility(team, this->grid_x,
            // this->grid_y)` → `utility_unit->grid_x/grid_y`). The lookup is
            // cell-only and parentless: a builder that drifted off the footprint
            // has no utility (C++ asserts), so there is no stale-tape fallback.
            // Never `target_grid`: that is the builder's movement goal and can
            // point at another plan's site — the "two plans on one site" regression.
            let tape = construction_utility_for_builder(self.state, team, builder.grid)
                .and_then(|tape| self.state.unit(tape))
                .map(|tape| tape.grid);

            let Some(tape) = tape else {
                // No tape for this builder: the site was cancelled while the builder
                // was re-tasked. C++ asserts the utility exists; spawning at an
                // arbitrary cell instead laid the building over another plan
                // (`target_grid` was the next plan's site). Drop the stale queue so
                // the builder stops retrying and is available again.
                let mut builder = builder;
                builder.build_list.clear();
                builder.build_time = 0;
                builder.build_rate = 1;
                builder.orders = UnitOrder::Await;
                builder.state = UnitOrderState::ExecutingOrder;
                builder.target_grid = builder.grid;
                self.state.write_unit(id, builder);

                return ProductionEvent {
                    builder: id,
                    unit_type,
                    spawned: None,
                    kind: ProductionEventKind::NoSpawnCell,
                };
            };

            tape
        };

        // The placement gate is the last word on the overlap invariant: every cell
        // of the constructed footprint must be free of any other unit (only the
        // builder and the decals of this site stand there). The oracle keeps this
        // invariant through `IsSafeSite` over a construction map that marks every
        // stationary building (`ClearBuildingAreas`, `taskmanagebuildings.cpp:308-317`)
        // and re-runs the search until the builder commits; the port's selection
        // and commit gates can still be bypassed by a stale, re-pinned or
        // concurrently-overlapped plan, so placement refuses instead of laying a
        // building over an existing one. The factory branch places its mobile unit
        // on its own cell and is not a building footprint.
        if !factory {
            let mut allowed = vec![id];
            allowed.extend(crate::production::construction_site_decals_at(
                self.state, team, cell,
            ));

            if !crate::production::site_is_free_except(self.state, team, unit_type, cell, &allowed)
                || !crate::production::site_surface_allowed(self.state, unit_type, cell)
            {
                // Do not place on top of the existing building: drop the stale
                // order, as in the no-tape path, and remove this site's decals so
                // the AI plan can lay its site elsewhere on its next turn.
                crate::access::destroy_utilities(self.state, cell, true, false, false, false);
                let mut builder = builder;
                builder.build_list.clear();
                builder.build_time = 0;
                builder.build_rate = 1;
                builder.orders = UnitOrder::Await;
                builder.state = UnitOrderState::ExecutingOrder;
                builder.target_grid = builder.grid;
                self.state.write_unit(id, builder);

                return ProductionEvent {
                    builder: id,
                    unit_type,
                    spawned: None,
                    kind: ProductionEventKind::NoSpawnCell,
                };
            }
        }

        // A friendly connector on the footprint is a build surface
        // (`Access_IsAccessible`, `access.cpp:216-224`) and the building replaces it
        // (`UnitsManager_BuildNext`, `units_manager.cpp:3813-3817`).
        if !factory {
            crate::production::remove_connectors_on_footprint(self.state, team, unit_type, cell);
        }

        let Some(spawned) = self.state.spawn_unit(unit_type, team, cell, 0) else {
            return ProductionEvent {
                builder: id,
                unit_type,
                spawned: None,
                kind: ProductionEventKind::NoSpawnCell,
            };
        };
        // `UnitsManager_DeployUnit` (`units_manager.cpp:2354`) ignores its `complex`
        // argument: only a complex-member type gets a complex, from its constructor
        // (`UnitInfo::UnitInfo`, `unitinfo.cpp:316-318`), and the connectors merge it
        // with the neighbours. A mobile unit — even the one a factory just produced —
        // has no complex; the port must not copy the builder's pointer onto it (that
        // made the x-fer menu treat a mobile receiver as a complex member and read
        // the local `storage` instead of the complex pool).

        if let Some(info) = self.state.teams.get_mut(team.0 as usize) {
            info.stats_units_built = info.stats_units_built.saturating_add(1);
        }

        // Queue accounting is **per branch**: C++ `UnitInfo::SpawnNewUnit`
        // (`unitinfo.cpp:3489-3520`) removes the head only in the stationary
        // (factory) branch; a mobile builder keeps its queue when it has a path
        // (`:3536-3538` `if (!path) build_list.Clear()`), otherwise it is cleared.
        let mut builder = builder;

        let kind = if factory {
            ProductionEventKind::Spawned
        } else {
            ProductionEventKind::BuildingDone
        };

        if factory {
            builder.build_list.remove(0);

            if builder.repeat_build {
                builder.build_list.push(unit_type);
            }
            // `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3489-3520`), the
            // `flags & STATIONARY` branch — the built unit stays **in the factory**:
            // * `factory_unit->SetParent(this)` — the unit's parent is the factory;
            // * `factory_unit->SetOrder(ORDER_IDLE)`;
            //   `factory_unit->SetOrderState(ORDER_STATE_STORE)` — the unit is "in
            //   the hold" (`GetTeamUnit` does not select such units, `Access_IsAccessible`
            //   does not count it, the `IsRelevant` render does not draw it);
            // * `factory_unit->scaler_adjust = 4` — compressed (1/32 size, beyond
            //   the drawing bounds), while it stands in the factory;
            // * `SetParent(factory_unit.Get())` — the **factory's** parent is now
            //   the ready unit: this is exactly what `UnitsManager_ActivateUnit` reads
            //   (`units_manager.cpp:3827`: `client = unit->GetParent()`) when
            //   the player orders the unit out;
            // * `storage = 1` — the counter of ready units in the factory;
            // * `orders = ORDER_BUILD`, `state = ORDER_STATE_UNIT_READY` —
            //   the factory waits for the exit (the next order starts only in
            //   `UnitsManager_ActivateUnit`, `units_manager.cpp:3843-3848`, not
            //   here: auto-starting the queue was a port divergence).
            if let Some(mut unit) = self.state.unit(spawned).cloned() {
                unit.parent_unit = Some(id);
                // C++: `SetOrder(ORDER_IDLE)` + `SetOrderState(STORE)` — the order
                // is set directly, `prior` stays from `DeployUnit`
                // (`ORDER_AWAIT`/`EXECUTING_ORDER`).
                unit.orders = UnitOrder::Idle;
                unit.state = UnitOrderState::Store;
                unit.target_grid = cell;
                unit.scaler_adjust = 4;
                self.state.write_unit(spawned, unit);
            }

            builder.parent_unit = Some(spawned);
            builder.storage = 1;
            builder.orders = UnitOrder::Build;
            builder.state = UnitOrderState::UnitReady;
            builder.build_time = 0;
            builder.build_paused = false;
        } else {
            // `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3552-3582`), the connector
            // branch: `ROAD`/`BRIDGE`/`WTRPLTFM`/`CNCT_4W` are finished right away
            // and wired into the complexes (`UnitsManager_UpdateConnectors`). There
            // is **no** building-style exit: no parent link and no
            // `ORDER_BUILD`/`ORDER_STATE_UNIT_READY`; the next route tile continues
            // through `UnitsManager_BuildNext`, which `ProcessOrderBuild`/`UNIT_READY`
            // already calls ([`build_next`]).
            if matches!(
                unit_type,
                UnitType::Connector | UnitType::Road | UnitType::Bridge | UnitType::WaterPlatform
            ) {
                // `Access_DestroyUtilities(position_x, position_y, false, false,
                // false, false)` — the site tape and cones.
                crate::access::destroy_utilities(self.state, cell, false, false, false, false);

                if let Some(mut unit) = self.state.unit(spawned).cloned() {
                    // `SetParent(nullptr)` on the builder side. The connector keeps
                    // the complex its constructor gave it; `spawn_unit` already ran
                    // `UnitsManager_UpdateConnectors` once and merged it, exactly
                    // like the utility unit that reaches `SpawnNewUnit` in C++.
                    unit.parent_unit = None;
                    unit.orders = UnitOrder::Await;
                    unit.state = UnitOrderState::ExecutingOrder;
                    self.state.write_unit(spawned, unit);
                }

                self.state.update_map_status(spawned, true);

                // The builder is free again: the route continues with
                // `ORDER_BUILD`/`UNIT_READY` (`if (path) state = UNIT_READY`),
                // otherwise it stops in `ORDER_AWAIT`/`EXECUTING_ORDER`.
                builder.parent_unit = None;

                if builder.path.is_some() {
                    builder.orders = UnitOrder::Build;
                    builder.state = UnitOrderState::UnitReady;
                } else {
                    builder.orders = UnitOrder::Await;
                    builder.state = UnitOrderState::ExecutingOrder;
                    builder.build_list.clear();
                }

                builder.build_time = 0;
                builder.build_paused = false;
                let terrain_grid = builder.grid;
                crate::unit_order::set_sprite_frame_for_terrain(
                    self.state,
                    &mut builder,
                    terrain_grid,
                );
                self.state.write_unit(id, builder);

                // `if (GetTask()) GetTask()->AddUnit(*utility_unit)` (`unitinfo.cpp:3580`):
                // the builder's AI task learns that the connector/road/platform is
                // done, so `TaskCreateBuilding` finishes instead of building on the
                // occupied site again.
                if let Some(task_id) = self.state.ai.task_manager.unit_task(id) {
                    self.state.with_task_manager(|task_manager, world| {
                        task_manager.task_add_unit(world, task_id, spawned);
                    });
                }

                return ProductionEvent {
                    builder: id,
                    unit_type,
                    spawned: Some(spawned),
                    kind,
                };
            }

            // `UnitInfo::SpawnNewUnit` (mobile builder) — C++ order:
            //  1. the building is placed on the tape cell but remains
            //     `ORDER_IDLE`/`ORDER_STATE_BUILDING_READY` and is **not drawn**
            //     (`UnitInfoGroup::IsRelevant`) while the builder is on the site;
            //  2. the builder gets `ORDER_BUILD`/`ORDER_STATE_UNIT_READY`
            //     (`this->SetParent(&*utility_unit)` — mutual parent) and
            //     keeps standing (`ProcessOrderBuild`/`UNIT_READY` only
            //     animates) — **no automatic exit**;
            //  3. the exit is ordered by the player clicking (`ORDER_ACTIVATE` →
            //     `PositionInTape` DEINIT/LEAVE → `ActivateEngineer` →
            //     `ORDER_MOVE`, see `hud::build_builder_exit_order`) or by the AI
            //     (`TaskActivate` → `unit_order::issue_builder_exit`);
            //  4. `UnitsManager_BuildingReady` removes the tape and cones, the slab
            //     (`*SLAB`) remains as the foundation, the building unfolds
            //     (`ScaleUnit(EXPAND)`) — only after the builder leaves.
            if let Some(mut unit) = self.state.unit(spawned).cloned() {
                unit.parent_unit = Some(id);
                // `UnitsManager_SetNewOrderInt(&*utility_unit, ORDER_IDLE,
                // ORDER_STATE_BUILDING_READY)` (`unitinfo.cpp:3581`): unlike
                // `SetOrder`, `SetNewOrderInt` preserves **prior**
                // (`units_manager.cpp:1970-1971`). This matters for units
                // that `UnitsManager_DeployUnit` puts into a special order:
                // `RADAR`, turrets and mines are born in `ORDER_SENTRY`
                // (`units_manager.cpp:2412-2421`), and `RestoreOrders`
                // (`unitinfo.cpp:3783`) after completion returns exactly
                // `ORDER_SENTRY` — otherwise an ANIMATED radar (`ProcessOrderSentry`)
                // would freeze in `ORDER_AWAIT` and not cycle through 16 frames.
                crate::unit_order::set_new_order_int(
                    &mut unit,
                    UnitOrder::Idle,
                    UnitOrderState::BuildingReady,
                );
                self.state.write_unit(spawned, unit);
            }

            // `this->SetParent(&*utility_unit)`: the builder is "inside" the building until
            // leaving the site. `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3536-3538`):
            // `if (!path) build_list.Clear();` — a builder that was ordered a **Path**
            // (`GameManager_PathBuild`, `game_manager.cpp:4583-4587`) keeps the queue
            // head so that `UnitsManager_BuildNext` (`units_manager.cpp:3807`) can
            // repeat the same type on the next cell of the route. The queue is
            // cleared only when there is no path (a single building order).
            builder.parent_unit = Some(spawned);
            builder.orders = UnitOrder::Build;
            builder.state = UnitOrderState::UnitReady;
            builder.build_time = 0;

            if builder.path.is_none() {
                builder.build_list.clear();
            }
        }

        self.state.write_unit(id, builder);

        ProductionEvent {
            builder: id,
            unit_type,
            spawned: Some(spawned),
            kind,
        }
    }
}

// ---------------------------------------------------------------------------
// Free functions for GameState/AI
// ---------------------------------------------------------------------------

/// `GameManager_ProgressBuildState(team)` — the team's production turn.
///
/// C++ order 1:1: `ManageEconomy` (charging) → `SpawnNewUnits` over the lists
/// `GroundCover → MobileLandSea → Stationary → MobileAir`.
pub(crate) fn progress_build_state(state: &mut GameState, team: TeamId) -> Vec<ProductionEvent> {
    ProductionManager::new(state, team).progress()
}

/// Whether there are enough materials for the current construction turn (UI/AI check).
///
/// For a mobile builder the payment is raw material in its storage
/// (`Cargo_GetRawConsumptionRate` → `UnitInfo::UpdateProduction`), for
/// factories — the materials of **their own complex** ([`complex_raw_materials`],
/// C++ `complex->material`).
#[allow(dead_code)] // Oracle trace: C++ semantics documented; not wired into UI/AI yet.
pub(crate) fn can_afford_turn(state: &GameState, team: TeamId, unit_id: UnitId) -> bool {
    let Some(unit) = state.unit(unit_id) else {
        return false;
    };

    let cost = cost_per_turn(unit.unit_type, i32::from(unit.build_rate.max(1)));

    if unit.is_ground() || unit.is_amphibious() {
        return i32::from(unit.storage) >= cost.max(0);
    }

    unit.complex
        .is_some_and(|complex| complex_raw_materials(state, team, complex) >= cost.max(0))
}

/// `UnitsManager_BuildNext(unit)` (`units_manager.cpp:3807-3824`) — the next
/// building of a **Path** construction (`GameManager_PathBuild`).
///
/// Called for a mobile builder in `ORDER_BUILD`/`ORDER_STATE_UNIT_READY` that
/// has a path (see [`crate::unit_order`]). C++:
///
/// ```text
/// unit_type = *build_list[0];
/// turns = BuildMenu_GetTurnsToBuild(unit_type, team);
/// if (storage >= turns * Cargo_GetRawConsumptionRate(unit_type, 1) &&
///     (path->GetEndX() != grid_x || path->GetEndY() != grid_y)) {
///     remove_road = type != CNCT_4W && type != ROAD && type != BRIDGE && type != WTRPLTFM;
///     Access_DestroyUtilities(grid_x, grid_y, false, false, remove_road, remove_road);
///     state = ORDER_STATE_IN_PROGRESS;          // move to the next cell
/// } else {
///     ClearBuildListAndPath();                  // no material / route finished
/// }
/// ```
///
/// Returns `true` when the builder continues along the path (the order machine
/// then walks it and [`crate::unit_order`] starts the next site on the next
/// cell), `false` when the queue/path were cleared.
pub(crate) fn build_next(state: &mut GameState, builder_id: UnitId) -> bool {
    let Some(builder) = state.unit(builder_id).cloned() else {
        return false;
    };
    let Some(&unit_type) = builder.build_list.first() else {
        return false;
    };

    let turns = turns_to_build(state, builder.team, unit_type);
    let rate = cargo_raw_consumption_rate(builder.unit_type, 1);
    let path_end = builder.path.as_ref().map(crate::unit::UnitPath::end);
    let has_materials = i32::from(builder.storage) >= turns.saturating_mul(rate).max(0);
    let route_continues = path_end.is_some_and(|(x, y)| x != builder.grid.x || y != builder.grid.y);

    if has_materials && route_continues {
        // `remove_road`/`remove_connectors` are the same expression in the oracle:
        // a connector/road/bridge/platform is not removed under the next site.
        let remove = !matches!(
            unit_type,
            UnitType::Connector | UnitType::Road | UnitType::Bridge | UnitType::WaterPlatform
        );

        crate::access::destroy_utilities(state, builder.grid, false, false, remove, remove);

        if let Some(mut unit) = state.unit(builder_id).cloned() {
            unit.state = UnitOrderState::InProgress;
            state.write_unit(builder_id, unit);
        }

        true
    } else {
        // `UnitInfo::ClearBuildListAndPath` (`unitinfo.cpp:1681`).
        let mut unit = builder;
        unit.path = None;

        if unit.parent_unit.is_some() {
            unit.orders = UnitOrder::Build;
            unit.state = UnitOrderState::UnitReady;
        } else {
            unit.orders = UnitOrder::Await;
            unit.state = UnitOrderState::ExecutingOrder;
        }

        unit.build_list.clear();
        state.write_unit(builder_id, unit);
        false
    }
}
