//! Frame-only presentation state of the application.
//!
//! The fields here belong to the presentation layer: the frame clocks of [`App`]
//! write them, the renderer reads them, and the simulation never sees them. They
//! are excluded from `snapshot_bytes` and the CRC, so advancing them cannot change
//! the state digest. The type deliberately has no access to the universe or to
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
pub struct PresentationState {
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
    }
}
