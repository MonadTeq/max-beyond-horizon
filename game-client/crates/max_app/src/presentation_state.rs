//! Frame-only presentation state of the application.
//!
//! The fields here belong to the presentation layer: the frame clocks of [`App`]
//! write them, the renderer reads them, and the simulation never sees them. They
//! are excluded from `snapshot_bytes` and the CRC, so advancing them cannot change
//! the state digest. That includes the palette cycle clock and the clock policy of
//! this session. The type deliberately has no access to the universe or to
//! `GameState`: it is plain per-frame data, reset by [`App::adopt_universe`] on
//! every world install and advanced only by the frame.
//!
//! The name is module-scoped: this is the per-frame match presentation state, not
//! the window-level focus/occlusion state of
//! [`max_render::presentation::PresentationState`].

use super::*;

/// Frame-only state of the match presentation.
///
/// Nothing here is part of the snapshot/CRC, and the type cannot reach the
/// simulation: the fields are written by [`App::update_visual_units`] and its
/// frame clocks and read by the renderer. [`App::reset_visual_state`] drops the
/// frame state of the previous match on every install path.
#[derive(Debug, Default)]
pub(crate) struct PresentationState {
    /// Visual unit positions in cells (fractional) — drawing only.
    ///
    /// A routed unit is drawn on its simulation position (the simulation itself
    /// walks `x/y` 4-5 pixels per movement-budget window); this map still carries
    /// the fallback position of a unit whose position changed without a walked
    /// route (save/load, transport/state synchronization). These values are not part
    /// of the CRC/snapshot.
    pub(crate) visual_units: std::collections::HashMap<UnitId, (f32, f32)>,
    /// Last known frame target of a unit in cells (fractional): the simulation cell
    /// of a ground/sea unit, the **pixel** position (`unit->x/y / 64`) of an
    /// aircraft — from its changes the fallback visual route is built. UI state, not
    /// part of the snapshot.
    pub(crate) visual_goals: std::collections::HashMap<UnitId, (f32, f32)>,
    /// Queue of route cells the frame still has to pass — the fallback for a
    /// position write the simulation did not walk. A routed unit is drawn on the
    /// simulation position and never uses this queue. Each point stores the movement
    /// direction toward it (`VisualStep.angle`), so that the sprite turns at the turn
    /// cell, not earlier.
    pub(crate) visual_paths:
        std::collections::HashMap<UnitId, std::collections::VecDeque<VisualStep>>,
    /// Simulation speed of a unit at the previous frame (`UnitInfo::speed`), used by
    /// the fallback route: the difference against the current value is the movement
    /// points the simulation spent since the last frame. Frame-only, not part of the
    /// snapshot/CRC.
    pub(crate) visual_speeds: std::collections::HashMap<UnitId, u16>,
    /// Presentation corpses ([`CorpseVisual`]) — the fallback for a unit removed
    /// while its **frame** route (a save/load/transport jump) was still walking.
    ///
    /// A unit killed while it walks a route is already drawn on the simulation pixel
    /// (the simulation paces the movement and the frame follows it), so the ordinary
    /// combat death needs no record. The walk is finished from here only when the
    /// frame is behind for an un-walked position write. Frame only, not part of the
    /// snapshot/CRC.
    pub(crate) corpse_visuals: std::collections::BTreeMap<UnitId, CorpseVisual>,
    /// Frame-side offset in **pixels** of an explosion effect against the pixel the
    /// simulation stored for it (`UnitsManager_StartExplosion`,
    /// `units_manager.cpp:3991-3994`).
    ///
    /// The oracle deploys the blast on the dying unit's cell and then aligns it with
    /// the unit's `x/y` — the pixel the sprite is drawn at. For a routed unit the
    /// sprite is the simulation pixel, so the offset is zero. The fallback route
    /// (save/load/transport) may still lag the cell, so the blast is drawn at the
    /// corpse instead of jumping ahead. The offset (`frame pixel - simulation pixel`)
    /// follows the walking corpse for the whole animation, so corpse and blast end on
    /// the death pixel together. Frame-only, not part of the snapshot/CRC.
    pub(crate) effect_offsets: std::collections::HashMap<UnitId, (i32, i32)>,
    /// The unit a blast belongs to, remembered by the frame (`effect_offsets`).
    ///
    /// `unit_order::progress_explosion` clears `UnitInfo::parent_unit` half-way
    /// through the animation; the frame keeps the link so the blast stays on the
    /// corpse (which may still be walking to the death pixel) instead of freezing
    /// in mid-air. Frame-only, not part of the snapshot/CRC.
    pub(crate) effect_parents: std::collections::HashMap<UnitId, UnitId>,
    /// The team whose turn closed on the previous frame (`max_core::ClosingTurn`).
    ///
    /// Routed units are drawn on the simulation position in every phase (the
    /// simulation paces them by the movement budget), so the frame keeps the closing
    /// team for one more frame only because the tick that enters the **last** cell
    /// (the halt of an intercept) also ends the closing state: the last cell of the
    /// closing team is drawn on the simulation position as well. Frame only, not part
    /// of the snapshot/CRC.
    pub(crate) closing_visual_team: Option<TeamId>,
    /// Frame-side vision of the local player's team — the live scan coverage
    /// computed from the **visual** anchors, so the radar (the minimap fog and the
    /// unit dots) moves on arrival, not earlier
    /// (`Access_UpdateMapStatus` is called from `UnitInfo::Move` when the sprite
    /// crosses into the cell, `unitinfo.cpp:1787-1816`). The fog closes when the
    /// last scanner leaves (`Access_OnCellHidden`, `access.cpp:576`) — there is no
    /// explored memory. Frame-only: it is not part of the snapshot/CRC, and
    /// `dt = 0` copies the simulation exactly.
    pub(crate) vision: vision::VisionView,
    /// Visual frame clock of units (`FrameAnimation`).
    ///
    /// Three mechanisms: the builder cycle (`ProcessOrderBuild`), the animation of
    /// `ANIMATED` buildings (`ProcessOrderSentry`, e.g. RADAR) and the
    /// `SPINNING_TURRET` radar (`SpinningTurretAdvanceAnimation`, AWAC/SCANNER).
    /// Factory and mine
    /// frames are **not advanced** by time (DOS capture §7.2): they have state
    /// frames, and the visible blinking comes from palette cycles
    /// [`App::color_cycles`]. They are not part of the snapshot/CRC: the simulation does not store
    /// a "frame number" — it stores only `moved`/`image_index`, which C++
    /// uses as a counter. `dt = 0` (QA/headless) — the static C++ frame,
    /// deterministically.
    pub(crate) frame_anims: std::collections::HashMap<UnitId, FrameAnim>,
    /// Flight-bob clock of the hovering air units (`UnitInfo::ShakeAir`).
    ///
    /// `UnitInfo::Animate` shifts the sprite of a `HOVERING` unit by one pixel
    /// every second order tick and the shadow by twice that amount
    /// (`unitinfo.cpp:4636-4678`). The port keeps the C++ 64-step counter from
    /// real `dt`; frame-only, not part of the snapshot/CRC, and `dt = 0`
    /// (QA/headless) leaves the sprite at rest.
    pub(crate) hover_anims: std::collections::HashMap<UnitId, HoverAnim>,
    /// Water-bob clock of the sea units standing on water (`UnitInfo::ShakeWater`).
    ///
    /// `UnitInfo::Animate` shifts the sprite of a `MOBILE_SEA_UNIT`/`SEAMINE` unit
    /// on water by one pixel every 32nd order tick and pulls it back on the next
    /// 32nd (`unitinfo.cpp:4592-4634`). The port keeps the C++ `moved` counter from
    /// real `dt`; frame-only, not part of the snapshot/CRC, and `dt = 0`
    /// (QA/headless) leaves the sprite at rest.
    pub(crate) water_bob_anims: std::collections::HashMap<UnitId, WaterBobAnim>,
    /// "Growth" of a just-placed unit (`UnitsManager_ScaleUnit`).
    ///
    /// `scaler_adjust` — a **simulation** field (`UnitInfo::RenderSprite`:
    /// scale `2^-scaler`); here — only the visual transition to the full
    /// size by real `dt`. `dt = 0` (QA/headless) — full size.
    pub(crate) growth_anims: std::collections::HashMap<UnitId, GrowthAnim>,
    /// Opening/closing animation of the left panel cover halves
    /// ([`panel_anim::PanelAnimation`], `MenuLandingSequence`). Started by the
    /// interactive driver ([`App::open_panel`]/[`App::close_panel`]) and advanced
    /// by the real frame time ([`App::advance_panel_animation`]). Frame-only: not
    /// part of the snapshot/CRC, and `dt = 0` leaves it frozen.
    pub(crate) panel_anim: panel_anim::PanelAnimation,
    /// Arrival zoom of the match start ([`landing_anim::LandingAnimation`],
    /// `GameManager_GameSetup`): started by [`App::begin_match_landing_sequence`],
    /// advanced by [`App::advance_landing_animation`]. Frame-only, not in the CRC.
    pub(crate) landing_anim: landing_anim::LandingAnimation,
    /// Palette cycle clock (`World::InitColorCycles` +
    /// `World::UpdateColorAnimations`): 11 DAC slot ranges that
    /// rotate at 2/6/8/9/10 fps. It is they that make the building beacons blink
    /// and the drill indicator — the sprite frames are not advanced
    /// (`origins/max-original-dasm/formats/unit-animation.md` §7.3). They are not part of the
    /// snapshot/CRC; `dt = 0` (QA/headless) leaves the palette original.
    pub(crate) color_cycles: max_render::palette::ColorCycles,
    /// The clock the palette animation follows ([`PaletteClockPolicy`]): `Frame`
    /// for a local match (the oracle's real time), `Turn` anchored to the
    /// lockstep turn for a network match. Set once per session type, never per
    /// frame; presentation-only, not in the snapshot/CRC.
    pub(crate) palette_clock: anim::PaletteClockPolicy,
    /// The lockstep turn the palette clock was last anchored to
    /// ([`App::sync_palette_to_turn`]).
    ///
    /// `None` — the palette has not been anchored yet (a local match or the first
    /// network frame). `Some(turn)` — the palette starts that turn at
    /// [`max_render::palette::turn_steps`] and advances locally between turns.
    pub(crate) palette_turn: Option<i32>,
    /// Snapshot of the system palette with rotated ranges (frame cache).
    ///
    /// `None` — the cycles have not stepped yet (or `dt = 0`): the unchanged
    /// `Assets::system_palette` is drawn.
    pub(crate) cycle_palette: Option<max_render::palette::Palette>,
}

impl PresentationState {
    /// Drops the frame state of the previous match.
    ///
    /// Called by [`App::reset_visual_state`] on every install path: otherwise the
    /// frame could animate the move of units from the old match into the new one.
    pub(crate) fn reset(&mut self) {
        self.visual_units.clear();
        self.visual_goals.clear();
        self.visual_paths.clear();
        self.visual_speeds.clear();
        self.corpse_visuals.clear();
        self.effect_offsets.clear();
        self.effect_parents.clear();
        self.closing_visual_team = None;
        // The frame-side vision belongs to the previous match: the next frame
        // reseeds it from the new simulation (`App::update_visual_units`).
        self.vision.reset();
        self.frame_anims.clear();
        self.hover_anims.clear();
        self.water_bob_anims.clear();
        self.growth_anims.clear();
        // The panel cover halves of the previous match: a new match starts with an
        // uncovered panel and runs `OpenPanel` from its own first frame.
        self.panel_anim.reset();
        // The arrival zoom of the previous match (the same `GameSetup` sequence).
        self.landing_anim.reset();
        // The palette of a new match starts at its own turn 0: the next locked
        // frame re-anchors the cycle clock instead of continuing the old match.
        self.palette_turn = None;
    }
}
