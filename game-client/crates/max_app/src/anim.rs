//! Presentation animation: hover, sea bob, palettes, growth and explosions.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

/// Whether the unit hovers (`UnitInfo::Animate`: `flags & HOVERING`).
pub(crate) fn is_hovering_unit(unit: &UnitInfo) -> bool {
    unit.flags & unit_flags::HOVERING != 0
}

/// Whether the unit takes the water bob (`UnitInfo::Animate`, `unitinfo.cpp:5064`):
/// any `MOBILE_SEA_UNIT` (amphibious included) and the sea mine. The caller still
/// has to check that the unit stands on water.
pub(crate) fn is_water_bobbing_unit(unit: &UnitInfo) -> bool {
    unit.flags & unit_flags::MOBILE_SEA_UNIT != 0 || unit.unit_type == UnitType::SeaMine
}

/// The clock of the palette cycle animation — a presentation-only policy.
///
/// The oracle animates the palette from real time (`World::UpdateColorAnimations`,
/// `world.cpp:190`). A lockstep match has no shared frame clock: the two clients
/// draw a different number of frames of the same turn, so a frame-driven phase
/// paints the same water/mine differently. The policy is the single explicit
/// decision of that fork; it is set once per session type, never per frame, and
/// it never reaches the simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PaletteClockPolicy {
    /// Real frame time (a local match, SP and hot-seat): the oracle's clock.
    #[default]
    Frame,
    /// Anchored to the shared lockstep **turn** first, then advanced by real
    /// frame time (a network match): the same turn is painted with the same
    /// water/mine/beacon phase on the host and the guest, and the palette keeps
    /// animating between turns instead of freezing for a whole turn.
    Turn,
}

impl<D: Dispatcher> App<D> {
    /// Resets the visual state (positions, targets and unit routes).
    ///
    /// Called when loading a save and starting a new match: otherwise the frame could
    /// animate the "move" of units from the old match into the new one.
    pub(crate) fn reset_visual_state(&mut self) {
        self.presentation.reset();
        // The site selection mode belongs to the previous match: the ghost must not
        // move into the new one.
        self.build_site = None;
        // The engine/building sounds of the selected unit belong to the old match.
        self.unit_sfx.reset();
        self.unit_loop = None;
        self.unit_loop_restart = false;
        // The corner portrait and its playback belong to the old match:
        // `GameManager_InitGame` resets `GameManager_PlayFlic = false`
        // (`game_manager.cpp:3016`), and the next selection decodes frame 0.
        self.portrait = None;
        self.portrait_playing = false;
    }
    /// Visual unit position in cells (fractional) for the frame.
    ///
    /// If [`App::update_visual_units`] has not been called yet,
    /// the simulation cell is returned — headless frames and tests see exactly `grid`.
    ///
    /// A presentation corpse ([`CorpseVisual`]) keeps its position after the
    /// simulation removed the unit, so the frame can finish its walk to the death
    /// point and draw it there.
    pub fn visual_position(&self, id: UnitId) -> Option<(f32, f32)> {
        if let Some(unit) = self.state_ref().unit(id) {
            return Some(
                self.presentation
                    .visual_units
                    .get(&id)
                    .copied()
                    .unwrap_or_else(|| visual_target(unit)),
            );
        }

        self.presentation.corpse_visuals.get(&id)?;
        self.presentation.visual_units.get(&id).copied()
    }
    /// Presentation corpses of the frame ([`CorpseVisual`]) — the dead units whose
    /// sprite still walks to the pixel where the simulation killed them.
    ///
    /// Read-only frame state: the renderer draws them
    /// (`render::App::draw_presentation_corpses`) and the frame tests assert that an
    /// intercepted unit stops on the cell where the attack started. Not part of the
    /// snapshot/CRC.
    pub fn presentation_corpses(&self) -> &std::collections::BTreeMap<UnitId, CorpseVisual> {
        &self.presentation.corpse_visuals
    }
    /// Whether the local turn close is waiting for the closing team's movement
    /// (`max_core::universe::GameUniverse::turn_close_pending`).
    ///
    /// Read-only: while this is `true` the local clock keeps ticking
    /// (`local.rs::local_clock`, the `LocalPhase::Advancing` branch). The movement
    /// itself is paced by the simulation-wide budget
    /// (`max_core::MOVEMENT_CELLS_PER_SECOND`), so the frame keeps drawing every
    /// routed unit on the simulation position.
    pub fn turn_close_pending(&self) -> bool {
        self.universe.turn_close_pending()
    }
    /// Frame-side vision of the local player's team ([`vision::VisionView`]).
    ///
    /// The **live** scan coverage of the **visual** anchors of the frame (no
    /// explored memory — the original's fog also closes on `Access_OnCellHidden`);
    /// `VisionView::follow_visual() == false` means the values are a copy of the
    /// simulation (`dt = 0`, QA/headless, `GameManager_AllVisible`).
    pub fn vision(&self) -> &vision::VisionView {
        &self.presentation.vision
    }
    /// Whether a unit is drawn by the frame (`DrawMap_RenderUnits` /
    /// `DrawMap_RenderMiniMapUnitList`: `IsVisibleToTeam(GameManager_PlayerTeam)`).
    ///
    /// Delegates to [`vision::presented_visible`]: stealth stays gated by the
    /// simulation flag, and while the frame follows the visual anchors a foreign
    /// unit also has to be inside the **current** scan of an own unit at its visual
    /// cell — the radar of a moving unit reveals the enemy when the sprite arrives
    /// and hides it again when the scan leaves (`Access_UpdateMapStatus`,
    /// `access.cpp:762`; `Access_OnCellHidden`, `access.cpp:576`).
    pub fn presented_visible(&self, unit: &UnitInfo) -> bool {
        vision::presented_visible(self.state_ref(), &self.presentation.vision, unit)
    }
    /// Body angle for the frame: the direction of the current visual segment.
    ///
    /// A routed unit is drawn on the simulation position, so its angle is the
    /// simulation `UnitInfo::angle` (the hull may already have made its one-step
    /// boundary turn toward the next segment, `GroundPath::UpdateUnitAngle`). The
    /// queue is only the fallback of a position write the simulation did not walk
    /// (save/load, transport/state synchronization); then the sprite turns at the
    /// turn cell and does not run ahead of the simulation.
    ///
    /// The value is for drawing only: not part of the snapshot/CRC and does not
    /// change the simulation.
    ///
    /// A presentation corpse ([`CorpseVisual`]) keeps the angle of the segment its
    /// sprite still walks — its `UnitInfo` is no longer in the state.
    pub fn visual_angle(&self, id: UnitId) -> Option<u8> {
        let unit = match self.state_ref().unit(id) {
            Some(unit) => unit,
            None => &self.presentation.corpse_visuals.get(&id)?.unit,
        };

        // A projectile keeps the launch angle for the whole flight: C++
        // `AirPath::AirPath` (`airpath.cpp:52-59`) takes `m_angle = unit->angle` and
        // `AirPath::Execute` compares it with `Paths_UpdateAngle`, which returns
        // `false` while the angles match — the sprite never turns. That angle is the
        // 16-direction firing angle of `UnitsManager_GetFiringAngle`, not the
        // 8-direction route step, so the visual segment of a missile must not
        // override it (otherwise the projectile is drawn with a wrong frame).
        if unit.flags & unit_flags::MISSILE_UNIT != 0 {
            return Some(unit.angle);
        }

        Some(
            match self
                .presentation
                .visual_paths
                .get(&id)
                .and_then(|queue| queue.front())
            {
                Some(step) => step.angle,
                None => unit.angle,
            },
        )
    }
    /// Movement points shown in the corner panel's `Speed` row — synchronized with
    /// the **visual** movement.
    ///
    /// C++ decrements `UnitInfo::speed` in `Paths_CalculateStep` as the sprite walks
    /// a cell, so the number in `GameManager_UpdateInfoDisplay` falls together with
    /// the sprite. The port simulation paces the route itself (the movement budget,
    /// pixels per window) and the frame draws the sprite on the simulation pixel, so
    /// the panel reads the simulation value. The fallback frame route
    /// ([`VisualStep::speed`]) still adds the points of the cells the sprite has not
    /// walked yet. Frame-only, not part of the CRC.
    pub fn displayed_speed(&self, id: UnitId) -> Option<u16> {
        let unit = self.state_ref().unit(id)?;
        let pending: u32 = self
            .presentation
            .visual_paths
            .get(&id)
            .map(|queue| queue.iter().map(|step| u32::from(step.speed)).sum())
            .unwrap_or(0);
        let shown = u32::from(unit.speed) + pending;
        let max = u32::from(unit.speed).max(u32::from(
            unit.base_values
                .get_attribute(max_core::unit_values::ATTRIB_SPEED)
                .clamp(0, u16::MAX as i32) as u16,
        ));

        Some(shown.min(max) as u16)
    }
    /// Builder working cycle frame number for drawing (`0..3`).
    ///
    /// `0` — frame `+16` (`DrawSpriteFrame(image_index + 16)` in C++
    /// `StartBuilding`); then `+24`, `+32` — the `UnitsManager_ProcessOrderBuild` cycle
    /// (`+8`, and if `image_index + 8 >= 40` — `-16`). The value is advanced by
    /// [`App::update_unit_animations`] by real `dt`; `dt = 0` leaves
    /// `0`, so QA frames are deterministic.
    pub fn build_animation_step(&self, id: UnitId) -> u8 {
        self.presentation
            .frame_anims
            .get(&id)
            .map(|anim| anim.builder_step)
            .unwrap_or(0)
    }
    /// Unit frame clock for drawing ([`render::FrameAnimation`]).
    ///
    /// Contains the builder cycle, the `ProcessOrderSentry` tick
    /// (ANIMATED buildings), the `SpinningTurretAdvanceAnimation` tick
    /// (`SPINNING_TURRET` radars) and the `COMMANDO`/`INFANTRY` walk block of
    /// `UnitInfo::Move`. There are no factory/mine frames: C++ does not
    /// advance them by time — buildings have two state frames, a powered-on factory blinks
    /// with palette cycles. The value is advanced by [`App::update_unit_animations`]
    /// by real `dt`; `dt = 0` — all counters zero, i.e. the static
    /// C++ frame (the goldens do not drift).
    ///
    /// The `busted` flag is not a clock: it selects the revealed `angle + 200`
    /// pose of an infiltrator that is spotted by the local team while standing
    /// (`DrawBustedCommando`, `unitinfo.cpp:5013`). Like the counters, it is
    /// derived per frame and never enters the simulation.
    pub fn unit_animation(&self, id: UnitId) -> crate::render::FrameAnimation {
        let observer = self.player_team();
        let busted = self
            .state_ref()
            .unit(id)
            .is_some_and(|unit| crate::render::busted_animation_active(unit, observer));

        self.presentation
            .frame_anims
            .get(&id)
            .map(|anim| crate::render::FrameAnimation {
                builder_step: anim.builder_step,
                sentry_step: anim.sentry_step,
                turret_step: anim.turret_step,
                walk_step: anim.walk_step,
                busted,
            })
            .unwrap_or(crate::render::FrameAnimation {
                busted,
                ..crate::render::FrameAnimation::default()
            })
    }
    /// Flight-bob offset of a unit for drawing, in map pixels.
    ///
    /// A port of `UnitInfo::ShakeAir` (`unitinfo.cpp:4636-4678`, see
    /// [`render::shake_air_offset`]): a hovering aircraft swings up to two pixels
    /// along the rotating direction. The shadow is shifted three times as far by
    /// the renderer (`shadow_offset -= 2 * offset` on top of
    /// `OffsetDrawZones(offset)`). `(0, 0)` for a grounded unit and for `dt = 0`
    /// frames — the goldens do not drift. Frame only, not part of the snapshot/CRC.
    pub fn hover_offset(&self, id: UnitId) -> (i32, i32) {
        self.presentation
            .hover_anims
            .get(&id)
            .map(|anim| crate::render::shake_air_offset(anim.step))
            .unwrap_or((0, 0))
    }
    /// Water-bob offset of a unit for drawing, in map pixels.
    ///
    /// A port of `UnitInfo::ShakeWater` (`unitinfo.cpp:4592-4634`, see
    /// [`render::shake_water_offset`]): a sea unit on water rocks one pixel along
    /// the rotating direction and returns 32 ticks later. The shadow is shifted
    /// twice as far by the renderer (`shadow_offset -= offset` on top of
    /// `OffsetDrawZones(offset)`). `(0, 0)` off the water, for a land unit and for
    /// `dt = 0` frames — the goldens do not drift. Frame only, not part of the
    /// snapshot/CRC.
    pub fn sea_bob_offset(&self, id: UnitId) -> (i32, i32) {
        self.presentation
            .water_bob_anims
            .get(&id)
            .map(|anim| crate::render::shake_water_offset(anim.step))
            .unwrap_or((0, 0))
    }
    /// Snapshot of the system palette with palette cycles (`None` — no changes).
    ///
    /// `Some` only after the [`App::color_cycles`] clock has stepped at least
    /// once (i.e. at `dt > 0`). Unit drawing takes this snapshot, otherwise —
    /// `Assets::system_palette`. The palette is frame-only: not part of the snapshot/CRC.
    pub fn animated_palette(&self) -> Option<&max_render::palette::Palette> {
        self.presentation.cycle_palette.as_ref()
    }
    /// The palette the terrain is drawn with: the `.WRL` palette with the cycle
    /// ranges rotated once the clock has stepped, else `None` (the static atlas
    /// palette — the golden path).
    ///
    /// The original blits 8-bit tiles and rotates system-palette slots 96–127;
    /// the RGBA port has to apply that snapshot explicitly. Water is exactly
    /// those slots, so without this the water surface stands still.
    pub fn terrain_palette(&self) -> Option<max_render::terrain::PaletteRgba> {
        if self.presentation.color_cycles.is_static() {
            return None;
        }

        self.assets().map(|assets| {
            max_render::palette::rotate_palette_rgba(
                assets.terrain.palette(),
                &self.presentation.color_cycles,
            )
        })
    }
    /// Palette cycle clock (for tests/diagnostics).
    pub fn color_cycles(&self) -> &max_render::palette::ColorCycles {
        &self.presentation.color_cycles
    }
    /// Advances the palette cycles by real `dt` and updates the palette snapshot.
    ///
    /// A port of `World::UpdateColorAnimations` (`world.cpp:190`): each cycle
    /// rotates its slot range when `time_limit` ms have accumulated. `dt <= 0`
    /// (QA/headless) resets the clock — the palette is original again, golden frames
    /// are deterministic.
    ///
    /// In a lockstep match the clock is **re-anchored to the shared turn counter**
    /// ([`PaletteClockPolicy::Turn`]) and then keeps running on the local frame
    /// time between turns: see [`Self::sync_palette_to_turn`]. The anchor removes
    /// the cumulative drift of the two clients; the local advance keeps the water
    /// and the mine alive instead of freezing them for a whole turn. The sprite
    /// frame clocks are **not** part of this branch: they always run on the local
    /// frame time ([`App::update_unit_animations`]), so a turn-anchored palette
    /// never freezes a unit, a building or an explosion frame.
    pub(crate) fn update_color_cycles(&mut self, dt: f32) {
        match self.presentation.palette_clock {
            PaletteClockPolicy::Turn => {
                self.sync_palette_to_turn(dt);
                return;
            }
            PaletteClockPolicy::Frame => {}
        }

        // Clamp to 0.5 s: a real frame is ~16 ms, while a big jump (window pause)
        // must not rotate the palette by hundreds of steps.
        let dt = dt.clamp(0.0, 0.5);

        if !(dt > 0.0) {
            self.presentation.color_cycles.reset();
            self.presentation.cycle_palette = None;
            return;
        }

        if !self.presentation.color_cycles.advance(dt) {
            return;
        }

        let palette = self.assets.as_ref().map(|assets| {
            max_render::palette::rotate_palette(
                &assets.system_palette,
                &self.presentation.color_cycles,
            )
        });

        self.presentation.cycle_palette = palette;
    }
    /// Anchors the palette cycle clock to the current lockstep turn and keeps it
    /// running on the local frame time between turns.
    ///
    /// The **first** frame of a turn puts every cycle at the turn's step signature
    /// ([`max_render::palette::turn_steps`]), so both clients start the turn from the
    /// same phase and the cumulative drift of the former frame-clock palette is
    /// gone. Within the turn the clock then advances by `dt` at the oracle rates
    /// (`World::UpdateColorAnimations`), exactly like a local match: a palette that
    /// is frozen for the whole turn reads as "all animations stopped" (the mine
    /// beacons, the drill indicator and the factory lights are palette cycles).
    ///
    /// The sprite frame clocks are separate: [`App::update_unit_animations`] always
    /// runs on the local frame time, and this function never touches them.
    fn sync_palette_to_turn(&mut self, dt: f32) {
        let turn = self.state_ref().turn_counter();

        if self.presentation.palette_turn != Some(turn) {
            self.presentation.palette_turn = Some(turn);
            let steps = max_render::palette::turn_steps(turn);
            self.presentation.color_cycles =
                max_render::palette::ColorCycles::from_step_counts(&steps);
            self.rebuild_cycle_palette();
            return;
        }

        // The same turn: the oracle's real-time palette animation, clamped like the
        // local branch so a window pause cannot rotate the palette by hundreds of
        // steps at once.
        let dt = dt.clamp(0.0, 0.5);

        if !(dt > 0.0) || !self.presentation.color_cycles.advance(dt) {
            return;
        }

        self.rebuild_cycle_palette();
    }
    /// Rebuilds the rotated system-palette snapshot from the current cycle clock.
    fn rebuild_cycle_palette(&mut self) {
        self.presentation.cycle_palette = self.assets.as_ref().map(|assets| {
            max_render::palette::rotate_palette(
                &assets.system_palette,
                &self.presentation.color_cycles,
            )
        });
    }
    /// Sets the palette clock policy of this session — the one explicit point of
    /// the local/network presentation fork.
    ///
    /// Called once by the session entry: a network match sets
    /// [`PaletteClockPolicy::Turn`] (`net::landing::run_client_session`), a local
    /// match keeps the default [`PaletteClockPolicy::Frame`]. The policy is
    /// presentation-only; it never enters the snapshot or the CRC.
    pub fn set_palette_clock(&mut self, policy: PaletteClockPolicy) {
        self.presentation.palette_clock = policy;
    }

    /// The palette clock policy of this session.
    pub fn palette_clock(&self) -> PaletteClockPolicy {
        self.presentation.palette_clock
    }
    /// Visual unit scale (`1.0` — full size).
    /// `2^-scaler_adjust`: `1/16 … 1` as `UnitsManager_ProcessOrderAwaitScaling` runs.
    /// In the interactive mode the transition is smoothed by real `dt`
    /// ([`GROWTH_ANIM_SECONDS`]); `dt = 0` and units without `scaler_adjust` — `1.0`.
    pub fn unit_growth_scale(&self, id: UnitId) -> f32 {
        self.presentation.growth_anims.get(&id).map_or(1.0, |anim| {
            let progress = (anim.elapsed / GROWTH_ANIM_SECONDS).clamp(0.0, 1.0);
            anim.start + (1.0 - anim.start) * progress
        })
    }
    /// Camera scale for drawing a unit taking the "growth" into account.
    ///
    /// `UnitInfo::RenderSprite` does not change `Gfx_ZoomLevel`: it divides the frame
    /// size by `2^scaler_adjust`. In the port the same is expressed by a reduced
    /// sprite `zoom` (1:1 — `64`), the shadow/turret are scaled by the same code.
    pub fn unit_render_zoom(&self, id: UnitId, zoom: u32) -> u32 {
        let scale = self.unit_growth_scale(id);
        if scale >= 1.0 {
            return zoom.max(1);
        }
        ((zoom as f32) * scale).round().max(1.0) as u32
    }
    /// Visual frame animation clock: builder, `ANIMATED` buildings and "growth".
    ///
    /// Like [`App::update_visual_units`], this is **frame only**: `frame_anims`/
    /// `growth_anims` are not part of the snapshot/CRC and do not affect the simulation.
    /// `dt <= 0` (QA/headless) resets them: builder — pose `+16`, building —
    /// the static C++ frame, any "growing" construction — full size,
    /// so the golden frames are deterministic.
    /// Construction marker blink clock (`DrawMap_BuildMMarkDelayCounter`,
    /// `drawmap.cpp:47`): the `BLDMRK1..5` frame changes every three map
    /// redraws. The port counts by visual time: `dt = 0` (QA/headless) —
    /// frame 0, deterministically.
    pub(crate) fn update_build_marker(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);

        if !(dt > 0.0) {
            self.build_marker_step = 0;
            self.build_marker_elapsed = 0.0;
            return;
        }

        self.build_marker_elapsed += dt;

        while self.build_marker_elapsed >= BUILD_MARKER_FRAME_SECONDS {
            self.build_marker_elapsed -= BUILD_MARKER_FRAME_SECONDS;
            self.build_marker_step = (self.build_marker_step + 1) % BUILD_MARKER_FRAMES as u8;
        }
    }
    /// Selection indicator color (`GameManager_MarkerColor`,
    /// `game_manager.cpp:1189-1192`): `0xFF ^= 0xFF` every
    /// [`render::UNIT_SELECTOR_BLINK_SECONDS`] = 210 ms (`TIMER_FPS_TO_MS(24) * 5`).
    /// `dt = 0` (QA/headless) returns `0xFF` — the goldens are deterministic.
    pub(crate) fn update_marker_color(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);

        if !(dt > 0.0) {
            self.marker_color_index = 0xFF;
            self.marker_color_elapsed = 0.0;
            return;
        }

        self.marker_color_elapsed += dt;

        while self.marker_color_elapsed >= crate::render::UNIT_SELECTOR_BLINK_SECONDS {
            self.marker_color_elapsed -= crate::render::UNIT_SELECTOR_BLINK_SECONDS;
            self.marker_color_index ^= 0xFF;
        }
    }
    /// Drawn pixel offset of an explosion effect (`UnitsManager_StartExplosion`,
    /// `units_manager.cpp:3991-3994`): `frame pixel - simulation pixel` of the dead
    /// unit whose blast this is. `None` when the effect is unknown to the frame (or
    /// is not an explosion).
    ///
    /// The renderer adds it to the effect's pixel anchor, so the blast is drawn on
    /// the corpse (`App::update_visual_units`). Read-only frame state — for the
    /// renderer and the frame tests.
    pub fn explosion_draw_offset(&self, id: UnitId) -> Option<(i32, i32)> {
        self.presentation.effect_offsets.get(&id).copied()
    }
}
