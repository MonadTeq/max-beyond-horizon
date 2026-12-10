//! Visual units: interpolation and per-frame animation update.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// Visual frame clock: builder cycle, `ANIMATED` buildings and the
    /// `SPINNING_TURRET` radar.
    ///
    /// Frame only — nothing here enters the snapshot/CRC. `dt <= 0` (QA/headless)
    /// clears the clocks, so the goldens keep the static C++ frames.
    pub(crate) fn update_unit_animations(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);

        if !(dt > 0.0) {
            self.presentation.frame_anims.clear();
            self.presentation.hover_anims.clear();
            self.presentation.water_bob_anims.clear();
            self.presentation.growth_anims.clear();
            return;
        }

        let ids = self.state_ref().unit_ids_in_order();
        // C++ `settings["effects"]` (`settings.cpp:128`): with effects
        // disabled `UnitsManager_ProcessOrderBuild`/`ProcessOrderSentry`/
        // `SpinningTurretAdvanceAnimation` (`units_manager.cpp:2857/3030/3263`)
        // do not advance frames, so our frame clock does not run either — the
        // frame stays static.
        let effects = self.preferences.effects;
        let state = self.universe.snapshot();

        self.presentation
            .frame_anims
            .retain(|id, _| state.unit(*id).is_some());

        for id in &ids {
            let Some(unit) = state.unit(*id) else {
                continue;
            };

            let builder = crate::render::builder_animation_active(unit);
            let sentry = effects && crate::render::sentry_animation_active(unit);
            // `UnitInfo::SpinningTurretAdvanceAnimation` from
            // `UnitsManager_ProcessOrder` (`units_manager.cpp:3263-3266`):
            // the rotating radar of `AWAC`/`SCANNER`, every tick of any order
            // except `ORDER_DISABLE`, only with effects enabled.
            let turret = effects && crate::render::spinning_turret_animation_active(unit);
            // `UnitInfo::Move` (`unitinfo.cpp:1826-1833`): the walk block of
            // `COMMANDO`/`INFANTRY` advances once per order tick while the unit
            // walks a route. The frame draws the sprite on the simulation pixel,
            // so the clock is the only missing part of the oracle's walk.
            let walk = crate::render::walk_animation_active(unit);

            if !(builder || sentry || turret || walk) {
                self.presentation.frame_anims.remove(id);
                continue;
            }

            let anim = self.presentation.frame_anims.entry(*id).or_default();

            if builder {
                anim.builder_elapsed += dt;

                while anim.builder_elapsed >= BUILDER_ANIM_FRAME_SECONDS {
                    anim.builder_elapsed -= BUILDER_ANIM_FRAME_SECONDS;
                    anim.builder_step =
                        (anim.builder_step + 1) % crate::render::BUILDER_WORK_FRAME_STEPS;
                }
            } else {
                anim.builder_elapsed = 0.0;
                anim.builder_step = 0;
            }

            if sentry {
                anim.sentry_elapsed += dt;

                while anim.sentry_elapsed >= SENTRY_ANIM_FRAME_SECONDS {
                    anim.sentry_elapsed -= SENTRY_ANIM_FRAME_SECONDS;
                    anim.sentry_step = anim.sentry_step.wrapping_add(1);
                }
            } else {
                anim.sentry_elapsed = 0.0;
                anim.sentry_step = 0;
            }

            if turret {
                anim.turret_elapsed += dt;

                while anim.turret_elapsed >= SPINNING_TURRET_ANIM_FRAME_SECONDS {
                    anim.turret_elapsed -= SPINNING_TURRET_ANIM_FRAME_SECONDS;
                    anim.turret_step = anim.turret_step.wrapping_add(1);
                }
            } else {
                anim.turret_elapsed = 0.0;
                anim.turret_step = 0;
            }

            if walk {
                anim.walk_elapsed += dt;

                while anim.walk_elapsed >= ORDER_TICK_SECONDS {
                    anim.walk_elapsed -= ORDER_TICK_SECONDS;
                    anim.walk_step = (anim.walk_step + 1) % crate::render::INFANTRY_WALK_BLOCKS;
                }
            } else {
                anim.walk_elapsed = 0.0;
                anim.walk_step = 0;
            }
        }

        // Flight bob of hovering air units — `UnitInfo::ShakeAir`. C++
        // calls it from `UnitInfo::Animate` once per order tick and only with
        // `settings["effects"]` enabled (`unitinfo.cpp:5056-5062`), so the clock
        // follows [`ORDER_TICK_SECONDS`] of real frame time.
        if effects {
            self.presentation
                .hover_anims
                .retain(|id, _| state.unit(*id).is_some_and(is_hovering_unit));

            for id in &ids {
                let Some(unit) = state.unit(*id) else {
                    continue;
                };

                if !is_hovering_unit(unit) {
                    continue;
                }

                let anim = self.presentation.hover_anims.entry(*id).or_default();

                anim.elapsed += dt;

                while anim.elapsed >= ORDER_TICK_SECONDS {
                    anim.elapsed -= ORDER_TICK_SECONDS;
                    anim.step = (anim.step + 1) & 0x3F;
                }
            }
        } else {
            self.presentation.hover_anims.clear();
        }

        // Water bob of sea units — `UnitInfo::ShakeWater`. C++ calls it from
        // `UnitInfo::Animate` for `MOBILE_SEA_UNIT`/`SEAMINE` standing on water,
        // once per order tick and only with `settings["effects"]` enabled
        // (`unitinfo.cpp:5056-5067`). The clock counts real frame time at the same
        // [`ORDER_TICK_SECONDS`] pace.
        if effects {
            self.presentation.water_bob_anims.retain(|id, _| {
                state.unit(*id).is_some_and(|unit| {
                    is_water_bobbing_unit(unit)
                        && state.modified_surface_type(unit.grid, false)
                            == max_core::access::SURFACE_TYPE_WATER
                })
            });

            for id in &ids {
                let Some(unit) = state.unit(*id) else {
                    continue;
                };

                if !is_water_bobbing_unit(unit)
                    || state.modified_surface_type(unit.grid, false)
                        != max_core::access::SURFACE_TYPE_WATER
                {
                    continue;
                }

                let anim = self.presentation.water_bob_anims.entry(*id).or_default();

                anim.elapsed += dt;

                while anim.elapsed >= ORDER_TICK_SECONDS {
                    anim.elapsed -= ORDER_TICK_SECONDS;
                    anim.step = anim.step.wrapping_add(1);
                }
            }
        } else {
            self.presentation.water_bob_anims.clear();
        }

        // "Growth": start from the simulation `scaler_adjust` (C++ 2^-n).
        // A field borrow of the facade keeps `growth_anims` disjoint.
        let universe = &self.universe;
        for id in &ids {
            let Some(unit) = universe.snapshot().unit(*id) else {
                continue;
            };

            if unit.scaler_adjust == 0 {
                continue;
            }

            self.presentation
                .growth_anims
                .entry(*id)
                .or_insert(GrowthAnim {
                    start: crate::render::scaler_scale(unit.scaler_adjust),
                    elapsed: 0.0,
                });
        }

        for anim in self.presentation.growth_anims.values_mut() {
            anim.elapsed = (anim.elapsed + dt).min(GROWTH_ANIM_SECONDS);
        }

        // Ready animations live until the unit is removed: otherwise a unit with a not yet
        // reset `scaler_adjust` (in QA the simulation does not tick between frames)
        // would start "growing" anew on every frame.
        self.presentation
            .growth_anims
            .retain(|id, _| universe.snapshot().unit(*id).is_some());
    }
    /// Pulls the visual positions toward the simulation ones.
    ///
    /// The simulation itself walks every routed unit a cell at the original visual
    /// speed ([`max_core::MOVEMENT_CELLS_PER_SECOND`], the per-tick movement budget
    /// in `max_core::game`), so the frame draws such a unit **on the simulation
    /// position**: a shot, an intercept or a death happens on the cell the player
    /// sees. The old interpolation below is the fallback for a position change the
    /// simulation did **not** walk — a save/load or a transport/state
    /// synchronization — where the route is unknown
    /// ([`VISUAL_TELEPORT_CELLS`]).
    ///
    /// `dt <= 0` — snapshot without interpolation: headless/QA frames remain
    /// deterministic and match the references. The same rule applies to the
    /// visual animation clock: the builder shows the working pose `+16`, and
    /// a "growing" unit — full size.
    ///
    /// **The routes.** A unit with a pending route ([`UnitInfo::route_pending`])
    /// is drawn at its simulation cell/pixel every frame, of every team and in
    /// every phase — not only while a team turn closes. A position change without
    /// such a route — save/load, transport/state synchronization — is a snap
    /// (`VISUAL_TELEPORT_CELLS`), because its route is unknown.
    ///
    /// **Death.** A unit killed while walking is already on the simulation pixel
    /// (its sprite followed the state), so the blast is drawn there too. The
    /// presentation record [`CorpseVisual`] and the effect offsets remain only
    /// for the fallback: a save/load/transport position write that leaves the
    /// sprite mid-route.
    ///
    /// P4: the map is updated in place (`retain` + `insert`), not rebuilt
    /// every frame. This removes the `HashMap` allocation of `ids.len()`
    /// cells per 60 Hz frame; the values/traversal order are not used
    /// by the simulation or the CRC (visual positions are frame-only).
    pub fn update_visual_units(&mut self, dt: f32) {
        tracy_zone!("update_visual_units");

        // The site ghost belongs to a live `SELECT_SITE` builder: C++ keeps it as
        // `GameManager_TempTape` with the builder as its parent and removes it in
        // `UnitsManager_DestroyUnit` (`units_manager.cpp:2289-2293`) when that
        // parent dies. The port draws the ghost as UI state (no world unit), so the
        // frame drops the mode when the builder is gone or its order changed.
        self.prune_build_site();

        // The portrait goes by the same frames as the map: `dt = 0` (QA) does not move it.
        self.update_portrait(dt);
        // The builder frame-by-frame animation and "growth" — also by real dt.
        self.update_unit_animations(dt);
        // Construction marker blinking (`DrawMap_RenderBuildMarker`).
        self.update_build_marker(dt);
        // Selection indicator blinking (`GameManager_MarkerColor`).
        self.update_marker_color(dt);
        // Palette cycles (building beacons, drill indicator) — frame only too.
        self.update_color_cycles(dt);
        // `SLFDOPN1..6` frames of the self-destruct dialog (`TIMER_FPS_TO_MS(48)`).
        self.advance_self_destruct(dt);

        // The team whose turn is closing (`max_core::ClosingTurn`): its units are
        // drawn on the simulation position, like every routed unit (see the branch
        // in the loop below). The team is remembered for one more frame: the tick
        // that enters the closing unit's last cell (an intercept's halt) also ends
        // the closing state, and that cell must be drawn on the simulation position
        // too.
        let active_closing = self.universe.closing_turn_team();
        let closing_team = active_closing.or(self.presentation.closing_visual_team.take());
        self.presentation.closing_visual_team = active_closing;

        let ids = self.state_ref().unit_ids_in_order();
        let dt = dt.clamp(0.0, 0.1);
        // `fast_movement` ("Double Unit Steps"): C++ doubles the
        // movement speed (`UnitInfo::Move`: `velocity += FastMovement ? 2 : 1`,
        // `unitinfo.cpp:1742`; `Paths_CalculateStep`: `max_velocity` 16 instead of
        // 8, `paths.cpp:297`). The simulation doubles the per-tick movement budget
        // (`max_core::game`), and the fallback frame route scales its budget to the
        // same pace.
        let speed_scale = if self.preferences.fast_movement {
            2.0
        } else {
            1.0
        };

        // Separate field borrows: `retain` reads the state.
        let state = self.universe.snapshot();
        let visual = &mut self.presentation.visual_units;
        let goals = &mut self.presentation.visual_goals;
        let paths = &mut self.presentation.visual_paths;
        let speeds = &mut self.presentation.visual_speeds;
        // Visual anchors of this frame (the cell the sprite stands in) — the input
        // of the frame-side vision (`App::vision`).
        let mut anchors: std::collections::BTreeMap<UnitId, (i16, i16)> =
            std::collections::BTreeMap::new();

        // A presentation corpse ([`CorpseVisual`]) outlives the unit in the state:
        // the frame keeps its sprite until the walk to the death pixel is over
        // (see the ghost pass below). A record whose route is exhausted lives one
        // more call, so the arrival frame is drawn with the corpse exactly on the
        // death pixel; the next frame drops the record and with it the sprite.
        {
            let corpses = &self.presentation.corpse_visuals;

            visual.retain(|id, _| state.unit(*id).is_some() || corpses.contains_key(id));
            goals.retain(|id, _| state.unit(*id).is_some() || corpses.contains_key(id));
            paths.retain(|id, _| state.unit(*id).is_some() || corpses.contains_key(id));
            speeds.retain(|id, _| state.unit(*id).is_some() || corpses.contains_key(id));
            self.presentation
                .corpse_visuals
                .retain(|id, _| paths.get(id).is_some_and(|queue| !queue.is_empty()));
        }

        // `dt = 0` (headless/QA): the snapshot — the frame reads exactly the simulation
        // cell. The route queue is reset, so the goldens do not drift.
        if dt <= 0.0 {
            for id in ids {
                let Some(unit) = state.unit(id) else {
                    continue;
                };
                let target = visual_target(unit);
                visual.insert(id, target);
                goals.insert(id, target);
                paths.remove(&id);
                speeds.insert(id, unit.speed);
            }
            // A pure snapshot has no presentation corpses (and no walk to finish).
            self.presentation.corpse_visuals.clear();
            // No frame time: the vision is the simulation one (the radar, the fog
            // and the golden frames read exactly the scan of the tick).
            self.presentation.vision.reset_from_sim(state);
            return;
        }

        let budget = VISUAL_CELLS_PER_SECOND * speed_scale * dt;

        for &id in &ids {
            let Some(unit) = state.unit(id) else {
                continue;
            };
            let target = visual_target(unit);
            let current = visual.entry(id).or_insert(target);
            let goal = goals.entry(id).or_insert(target);
            let queue = paths.entry(id).or_default();
            let last_speed = speeds.entry(id).or_insert(unit.speed);

            // A routed unit is drawn on the simulation pixel itself: the
            // simulation walks the route by the movement budget
            // (`max_core::MOVEMENT_CELLS_PER_SECOND`, 4-5 pixels per pass), so
            // there is nothing to interpolate. No frame-side route report, no snap,
            // no corpse walk: a shot, an intercept or a death of such a unit happens
            // on the pixel the player sees. The closing team keeps the same rule for
            // its last pixel.
            //
            // The tick that **ends** the route (arrival, intercept halt) clears the
            // path, so the unit is no longer `route_pending`: the last walked pixel
            // must be drawn at the simulation position too, not interpolated as a
            // save/load teleport. A small goal change is always a walked step.
            //
            // Projectiles keep the frame route: their pixel flight is much faster
            // than the budget, and they carry no route sprite (see
            // [`draws_on_simulation_position`]).
            let walked_step = {
                let dx = target.0 - goal.0;
                let dy = target.1 - goal.1;

                dx.abs().max(dy.abs()) <= 1.0 + 1e-3 && unit.flags & unit_flags::MISSILE_UNIT == 0
            };

            if closing_team == Some(unit.team) || draws_on_simulation_position(unit) || walked_step
            {
                *current = target;
                *goal = target;
                queue.clear();
                *last_speed = unit.speed;
                // The frame's vision anchor: the cell the sprite's **pixel** stands
                // in (`grid_x = x >> 6`); the visual position is pixel / 64, so the
                // floor is that cell even mid-transition.
                anchors.insert(id, (target.0.floor() as i16, target.1.floor() as i16));
                continue;
            }

            // The **fallback** route: a position write the simulation did not walk
            // (save/load, transport/state synchronization, a projectile's pixel
            // flight). We append the actual route cells so that the frame walks them,
            // not cutting the path in a straight line; a big jump — a teleport/sync.
            if *goal != target {
                let dx = target.0 - goal.0;
                let dy = target.1 - goal.1;
                let distance = dx.abs().max(dy.abs());
                // Movement points the simulation spent on these cells since the
                // previous frame (`Paths_CalculateStep` decrements `speed`), split
                // evenly between the visual steps: the panel's `Speed` value drops
                // when the sprite enters the cell, exactly like the C++ pixel walk.
                let spent = last_speed.saturating_sub(unit.speed);

                if distance > VISUAL_TELEPORT_CELLS as f32 {
                    // A jump this large is not a route: it is a save/load or a
                    // transport/state synchronization. The route is unknown, so the
                    // sprite is set to the target without animation.
                    queue.clear();
                    *current = target;
                } else {
                    // Whole-cell route steps are split so the sprite walks the cells;
                    // an aircraft's sub-cell pixel step is one waypoint.
                    let divisor = distance.ceil().max(1.0) as u16;
                    let per_step = spent / divisor;
                    let remainder = spent % divisor;
                    let mut previous = *goal;

                    for step in 1..=divisor {
                        let fraction = f32::from(step) / f32::from(divisor);
                        let x = goal.0 + dx * fraction;
                        let y = goal.1 + dy * fraction;
                        let step_dx = x - previous.0;
                        let step_dy = y - previous.1;
                        // The segment direction — from the actual displacement,
                        // not from the current `unit.angle`: by the frame moment
                        // the simulation may have already turned toward the next step
                        // (`GroundPath::UpdateUnitAngle`) or gone further.
                        // `f32::signum` returns 1.0 for +0.0, so the sign is taken
                        // by comparison: an axial segment must not turn diagonal.
                        let sign_x = if step_dx > 0.0 {
                            1
                        } else if step_dx < 0.0 {
                            -1
                        } else {
                            0
                        };
                        let sign_y = if step_dy > 0.0 {
                            1
                        } else if step_dy < 0.0 {
                            -1
                        } else {
                            0
                        };

                        // The air route is a single straight segment: the oracle
                        // turns the aircraft to `m_angle` once
                        // (`UnitsManager_GetTargetAngle` of the segment,
                        // `airpath.cpp:56-58`) and keeps that angle for the whole
                        // flight (`Paths_UpdateAngle` then always matches).
                        // `paths_get_angle` of the frame displacement is the
                        // 8-direction **sign** angle: for a segment with a slope
                        // between 1:2 and 1:4 it says "diagonal" while the oracle
                        // says "axial", so the plane looked 45° sideways, and the
                        // halved last pixel step could flip the sign — the angle
                        // jumped on a straight line. The air waypoint therefore
                        // takes the angle of the segment it belongs to, not the
                        // sign of the sub-cell step. On the arrival tick the path
                        // is already cleared by `Paths_FinishMove`; the previous
                        // waypoint of the same segment (or the final `unit.angle`,
                        // which the oracle never turned away from the segment) is
                        // then the right value.
                        let air_angle = if unit.is_air()
                            && unit.flags & unit_flags::MISSILE_UNIT == 0
                        {
                            match unit.path.as_ref() {
                                Some(max_core::unit::UnitPath::Air(path)) => {
                                    Some(path.angle.max(0) as u8)
                                }
                                // A taxiing aircraft on a ground route moves cell
                                // by cell like a ground unit — the sign-based
                                // step angle applies.
                                Some(_) => None,
                                None => queue.back().map(|step| step.angle).or(Some(unit.angle)),
                            }
                        } else {
                            None
                        };

                        let angle = if let Some(air_angle) = air_angle {
                            air_angle
                        } else if sign_x == 0 && sign_y == 0 {
                            unit.angle
                        } else {
                            max_core::unit_order::paths_get_angle(sign_x, sign_y) as u8
                        };

                        queue.push_back(VisualStep {
                            x,
                            y,
                            angle,
                            speed: per_step + if step == divisor { remainder } else { 0 },
                        });
                        previous = (x, y);
                    }
                }

                *goal = target;
            }

            // Speed may also change without a cell move (a blocked step, the turn
            // refill) — keep the reference in sync so the next delta is correct.
            *last_speed = unit.speed;

            // A dead unit stops on the pixel where the simulation killed it — the
            // halt cell of the intercept, i.e. the point where the anti-aircraft
            // opened fire — and **not** in mid-air behind that cell.
            //
            // Oracle: the sprite is drawn at `UnitInfo::x/y`, and an emergency stop
            // (`UnitInfo::StopMovement`, `unitinfo.cpp:3222` → `BlockedOnPathRequest`,
            // `:3628`) only clears the path — it never rewrites `x/y`.
            //
            // A unit killed while it walks a route needs none of this: the simulation
            // paces the route and the frame draws the sprite on the simulation pixel,
            // so the queue is empty on the death frame. The record is the fallback for
            // a sprite still walking an un-walked position write (save/load,
            // transport/state synchronization): the corpse keeps that route to the
            // death pixel and stays drawable after
            // `unit_order::progress_explosion` removes the unit in the middle of its
            // blast.
            //
            // Projectiles (`MISSILE_UNIT`) and effects (`EXPLODING`) are excluded:
            // both have `hits == 0` for their whole life by `SC_ATTRI`, not because
            // they were just killed. A "corpse" of a flying rocket walked its visual
            // cell queue as a second sprite (the live one already follows the pixel
            // line) and kept gliding cell-by-cell after the impact — the missile
            // animation regression. The oracle destroys them instantly at
            // `Paths_FinishMove`/`ProgressExplosion` without any walk.
            let dead = unit.hits == 0
                && unit.flags & (unit_flags::MISSILE_UNIT | unit_flags::EXPLODING) == 0;

            if dead && !queue.is_empty() {
                // The corpse of a unit the simulation has just killed (or killed
                // earlier: it stays dead and stops getting cells).
                self.presentation.corpse_visuals.insert(
                    id,
                    CorpseVisual {
                        unit: unit.clone(),
                        death: target,
                    },
                );
            }

            // We pass no more than `budget` cells per frame; the remaining budget
            // is carried over to the next route points — the speed is constant.
            advance_visual_route(current, queue, budget);

            // The anchor of the frame's vision: the cell the sprite's pixel stands in
            // (`grid_x = x >> 6`, as in `Access_UpdateMapStatus`).
            anchors.insert(id, (current.0.floor() as i16, current.1.floor() as i16));
        }

        // Presentation corpses whose unit the simulation already removed: the walk
        // to the death pixel continues here. This is the fallback of an un-walked
        // position write (save/load, transport/state synchronization): the sprite
        // still walks a frame route and would vanish in mid-air when the hull is
        // deleted in the middle of its blast. A killed routed unit needs no record —
        // its sprite already stands on the simulation death pixel.
        let ghost_ids: Vec<UnitId> = self
            .presentation
            .corpse_visuals
            .keys()
            .copied()
            .filter(|id| state.unit(*id).is_none())
            .collect();

        for id in ghost_ids {
            let Some(death) = self
                .presentation
                .corpse_visuals
                .get(&id)
                .map(|corpse| corpse.death)
            else {
                continue;
            };
            let current = visual.entry(id).or_insert(death);
            let queue = paths.entry(id).or_default();

            advance_visual_route(current, queue, budget);
        }

        // Frame-side anchor of the explosion effects — the port of the
        // `OffsetDrawZones(unit->x - explosion->x, unit->y - explosion->y)` call of
        // `UnitsManager_StartExplosion` (`units_manager.cpp:3991-3994`): the blast is
        // drawn at the **dying unit's pixel**, i.e. at the sprite the original draws.
        //
        // The oracle's `unit->x/y` and its sprite are the same point; the port draws
        // a routed unit on the simulation pixel too, so the offset is zero. Only the
        // fallback route of an un-walked position write may lag; then the frame keeps
        // the blast on the sprite: the stored offset is
        // `frame pixel - simulation pixel` of the dead unit, so the blast lands on the
        // cell the player sees.
        //
        // While the effect still references its parent the offset follows the corpse.
        // `unit_order::progress_explosion` releases the parent in the middle of the
        // animation; the frame remembers the link (`effect_parents`) so the blast keeps
        // riding the corpse for the rest of its walk and ends on the death pixel.
        self.presentation
            .effect_offsets
            .retain(|id, _| state.unit(*id).is_some());
        self.presentation
            .effect_parents
            .retain(|id, _| state.unit(*id).is_some());
        for id in &ids {
            let Some(unit) = state.unit(*id) else {
                continue;
            };

            if unit.flags & unit_flags::EXPLODING == 0 {
                continue;
            }

            let parent_id = unit
                .parent_unit
                .or_else(|| self.presentation.effect_parents.get(id).copied());
            let Some(parent_id) = parent_id else {
                continue;
            };
            self.presentation.effect_parents.insert(*id, parent_id);
            // A presentation corpse keeps its owner known after the simulation
            // removed it, so the blast stays on the walking corpse all the way to
            // the death pixel.
            let parent = state.unit(parent_id).or_else(|| {
                self.presentation
                    .corpse_visuals
                    .get(&parent_id)
                    .map(|corpse| &corpse.unit)
            });
            let Some(parent) = parent else {
                continue;
            };
            let Some(&(visual_x, visual_y)) = visual.get(&parent_id) else {
                continue;
            };

            let (frame_x, frame_y) = frame_pixel_anchor(parent, (visual_x, visual_y));
            self.presentation.effect_offsets.insert(
                *id,
                (
                    (frame_x - f32::from(parent.x)).round() as i32,
                    (frame_y - f32::from(parent.y)).round() as i32,
                ),
            );
        }

        // Rebuild the player's scan from the visual anchors: the radar and the
        // minimap fog move together with the sprite, not with the simulation cell
        // (`Access_UpdateMapStatus` is called on the cell crossing in
        // `UnitInfo::Move`, `unitinfo.cpp:1787-1816`).
        self.presentation.vision.rebuild(state, &anchors);
    }
}
