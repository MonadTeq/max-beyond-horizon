//! Two match-start phases between the Players screen and the match itself.
//!
//! # C++ chain
//!
//! `menu_custom_game_menu` (`menu.cpp:2115`) after `ChoosePlayerMenu` calls
//! `GameManager_GameLoop(GAME_STATE_6_GAME_SETUP)` → `GameManager_GameSetup` →
//! `GameManager_InitGame` (`game_manager.cpp:3056`). There, **before** generating
//! resources and landing, for each human team in descending
//! index order (`for (i = PLAYER_TEAM_MAX - 1; i >= PLAYER_TEAM_RED; --i)`)
//! it runs `GameManager_PlayerMissionSetup(team)`:
//!
//! 1. `GameManager_CargoSelection(team)` — `CargoMenu`, mobilization: purchase of
//!    starting units for `start_gold` (if the budget is not zero);
//! 2. `GameManager_SelectSite(team)` — choosing a landing point on the map
//!    (`GAME_STATE_7_SITE_SELECT`, `Enter`/click — confirm, `Esc` — cancel);
//! 3. landing proximity check (`GameManager_HandleProximityOverlaps`).
//!
//! Then the computer teams choose their points themselves (`Ai_SelectStartingPosition`)
//! and buy their roster (`AiPlayer::RollTeamMissionSupplies`), after which
//! `GameManager_PopulateMapWithResources` generates resources and
//! `GameManager_ProcessTeamMissionSupplyUnits` lands the armies.
//!
//! # What this module does
//!
//! It keeps the phase queue for humans (mobilization → landing point for each
//! team), accumulates the results in [`LocalSetup`] and hands the ready settings to
//! [`crate::App::start_local_game`]. AI teams do not go through the phases: their points
//! are chosen by `App::new_game_on_surface` (`Ai_SelectStartingPosition`), the roster —
//! by the standard loading (see the simplifications in [`crate::mobilize`]).
//!
//! # Differences from C++
//!
//! * Mobilization is minimal (purchase list + credits), see [`crate::mobilize`].
//! * `Esc`/`Cancel` returns to the `Players` screen (in C++ cancelling a phase interrupts
//!   the start and returns to the main menu) — this way the settings are not lost.
//! * `GameManager_HandleProximityOverlaps` and the close-landing warnings
//!   are not ported.

use std::path::Path;

use max_core::map::SurfaceMap;
use max_core::team::{TeamId, TeamKind};

use crate::landing::{LandingAction, LandingScreen};
use crate::local::LocalSetup;
use crate::mobilize::{CargoAction, Mobilization};
use crate::setup::{GameSetupForm, SetupScreen};
use crate::ui::{InputEvent, Key, PreGameInput};

/// Phase of one team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreGameStep {
    /// `CargoMenu` — purchase of starting units.
    Mobilize(TeamId),
    /// `GameManager_SelectSite` — landing point.
    Landing(TeamId),
}

/// Current phase screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreGameStage {
    /// Team mobilization is in progress.
    Mobilize(Mobilization),
    /// Landing point selection is in progress.
    Landing(LandingScreen),
    /// All phases are completed — the match can start.
    Finished,
}

/// Start phase queue and accumulated results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreGameFlow {
    /// Match settings (phase results are written here as well).
    pub setup: LocalSetup,
    /// Settings form — so that `Cancel` returns to `Players`.
    pub form: GameSetupForm,
    /// Remaining steps (the first one is current).
    pub pending: Vec<PreGameStep>,
    /// Current screen.
    pub stage: PreGameStage,
    /// Planet surface (one for all point-selection phases).
    pub surface: Option<SurfaceMap>,
    /// Real `.WRL` tiles for rendering the landing screen.
    pub terrain: Option<max_render::terrain::TerrainAtlas>,
    /// Status line between screens.
    pub status: String,
    /// A valid map click waits for the proximity ring expansion before the point
    /// is committed (`GameManager_DrawProximityZones` runs before the site select
    /// returns).
    pub landing_confirm_pending: bool,
}

/// Start phase plan for humans: slot descending order (as in C++), for each —
/// mobilization (if there are credits), then the landing point.
pub fn phase_plan(setup: &LocalSetup) -> Vec<PreGameStep> {
    let mut pending = Vec::new();

    for team in setup.human_teams().into_iter().rev() {
        if Mobilization::needed(setup.start_gold) {
            pending.push(PreGameStep::Mobilize(team));
        }
        pending.push(PreGameStep::Landing(team));
    }

    pending
}

impl PreGameFlow {
    /// Creates the phase queue: humans in slot descending order (as in C++), for
    /// each — mobilization (if there are credits), then the landing point.
    pub fn start(form: GameSetupForm, setup: LocalSetup, world_dir: &Path) -> Self {
        let parts = LandingScreen::load_parts(setup.world, world_dir);
        let surface = parts.as_ref().map(|(surface, _)| surface.clone());
        let terrain = parts.map(|(_, terrain)| terrain);
        let pending = phase_plan(&setup);

        let mut flow = Self {
            setup,
            form,
            pending,
            stage: PreGameStage::Finished,
            surface,
            terrain,
            status: String::new(),
            landing_confirm_pending: false,
        };

        flow.advance();
        flow
    }

    /// Moves to the next step of the queue (or to [`PreGameStage::Finished`]).
    fn advance(&mut self) {
        while let Some(step) = self.pending.first().copied() {
            match step {
                PreGameStep::Mobilize(team) => {
                    let clan = self.setup.team_clans[usize::from(team.0) % 4];

                    self.pending.remove(0);
                    self.stage = PreGameStage::Mobilize(Mobilization::new(
                        team,
                        clan,
                        self.setup.start_gold,
                    ));
                    self.status = format!(
                        "{}: buy units, then Done",
                        crate::hotseat::team_display_name(team)
                    );
                    return;
                }
                PreGameStep::Landing(team) => {
                    self.pending.remove(0);

                    match self.surface.clone() {
                        Some(surface) => {
                            self.stage = PreGameStage::Landing(LandingScreen::new_with_terrain(
                                team,
                                self.setup.world,
                                surface,
                                self.terrain.clone(),
                            ));
                            self.status = format!(
                                "{}: select landing site",
                                crate::hotseat::team_display_name(team)
                            );
                            return;
                        }
                        None => {
                            // No planet data — the point remains the default one
                            // (`START_POSITIONS` + FindValidStartingPosition during
                            // generation). The phase is skipped honestly.
                            self.status = "No planet data: default landing site used".to_string();
                        }
                    }
                }
            }
        }

        self.stage = PreGameStage::Finished;
    }

    /// All phases are completed.
    pub fn finished(&self) -> bool {
        matches!(self.stage, PreGameStage::Finished)
    }

    /// Short machine-readable name of the current screen (`mobilize`, `landing`,
    /// `finished`) — the network start-phase handshake logs it once per stage, so
    /// the two-window playtest can press `Enter` at the right moment.
    ///
    /// It is also the screen identity of one input frame: the network start-phase
    /// sink drops the rest of a frame's queued events as soon as this name changes,
    /// so an event meant for one screen cannot activate the screen that replaced it
    /// (a duplicate press would otherwise confirm the landing site before it was
    /// ever drawn).
    pub fn stage_label(&self) -> &'static str {
        match self.stage {
            PreGameStage::Mobilize(_) => "mobilize",
            PreGameStage::Landing(_) => "landing",
            PreGameStage::Finished => "finished",
        }
    }

    /// Who is passing the phase now.
    pub fn current_team(&self) -> Option<TeamId> {
        match &self.stage {
            PreGameStage::Mobilize(mobilization) => Some(mobilization.team),
            PreGameStage::Landing(landing) => Some(landing.team),
            PreGameStage::Finished => None,
        }
    }

    /// Completes mobilization: credits, loading and purchased upgrades go into
    /// the match settings (`CargoMenu::CommitUpgradeChanges`).
    pub fn commit_mobilization(&mut self) {
        if let PreGameStage::Mobilize(mobilization) = &self.stage {
            let index = usize::from(mobilization.team.0) % 4;

            self.setup.team_gold[index] = Some(mobilization.credits);
            self.setup.team_loadouts[index] = Some(mobilization.loadout());
            self.setup.team_upgrades[index] = Some(mobilization.changed_upgrades());
            self.setup.team_gold_spent[index] = Some(mobilization.gold_spent_on_upgrades());
        }

        self.advance();
    }

    /// Completes point selection: the cell goes into the match settings.
    pub fn commit_landing(&mut self) {
        self.landing_confirm_pending = false;

        if let PreGameStage::Landing(landing) = &self.stage {
            let index = usize::from(landing.team.0) % 4;

            self.setup.start_positions[index] = Some(landing.cursor);
        }

        self.advance();
    }

    /// Advances the proximity ring expansion of the current landing screen.
    ///
    /// A valid click is confirmed only after its expansion ends, like the
    /// blocking `GameManager_DrawProximityZones` of the oracle. `dt = 0` leaves
    /// the frame untouched (the settled radii). `true` — the landing phase
    /// completed and the queue moved on.
    pub fn advance_landing_animation(&mut self, dt: f32) -> bool {
        let complete = match &mut self.stage {
            PreGameStage::Landing(landing) => {
                landing.advance_ring_expansion(dt);
                self.landing_confirm_pending
                    && landing.site_selected
                    && !landing.ring_expansion_running()
            }
            _ => false,
        };

        if !complete {
            return false;
        }

        self.commit_landing();

        true
    }

    /// Cancels the whole chain: returns the form to the `Players` screen.
    pub fn cancel(&mut self) {
        self.form.screen = SetupScreen::Players;
        self.form.status.clear();
    }

    /// Confirms the default screens without a UI — the headless driver of the
    /// start phases (network host/guest without a window, QA runs).
    ///
    /// The default `CargoMenu` loadout and the default landing point are exactly
    /// what a match without the start phases used, so a headless run keeps its
    /// world. One function for every driver: the `SessionFrame` default of the
    /// start-phase frame calls it.
    pub fn auto_confirm(&mut self) {
        while !self.finished() {
            match &mut self.stage {
                PreGameStage::Mobilize(_) => self.commit_mobilization(),
                PreGameStage::Landing(landing) => {
                    landing.confirm();
                    self.commit_landing();
                }
                PreGameStage::Finished => break,
            }
        }
    }
}

/// What one start-phase input did — the shared result of [`apply_input`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreGameOutcome {
    /// The input is not an action of this screen (a move, a wheel, a wrong key).
    None,
    /// A screen was confirmed and the flow moved to its next step.
    Confirmed,
    /// `Esc`/`Cancel` — the local driver returns to the `Players` form.
    Back,
    /// The `CargoMenu` `?` button — the local driver opens the help window.
    Help,
}

/// The one mapping of a start-phase input event (`CargoMenu` / landing point).
///
/// `press_armed` is the GNW press/release split ([`crate::press`]): a tracked
/// press runs the action on the release over the same control; without one a
/// click is the complete action. The local screen (`Screen::handle_pregame`) and
/// the network start-phase frame call this one function, so the two drivers
/// cannot accept different keys or commit on different events.
pub fn apply_input(flow: &mut PreGameFlow, event: InputEvent, press_armed: bool) -> PreGameOutcome {
    let action = match &mut flow.stage {
        PreGameStage::Mobilize(_) => match event {
            InputEvent::MouseMove(..)
            | InputEvent::MouseDoubleClick(..)
            | InputEvent::RightClick(..)
            | InputEvent::MouseWheel(..) => PreGameInput::None,
            InputEvent::MouseClick(x, y) if !press_armed => PreGameInput::MobilizeClick(x, y),
            InputEvent::MouseRelease(x, y) if press_armed => PreGameInput::MobilizeClick(x, y),
            InputEvent::MouseClick(..) | InputEvent::MouseRelease(..) => PreGameInput::None,
            InputEvent::Key(key) => PreGameInput::MobilizeKey(key),
        },
        PreGameStage::Landing(_) => match event {
            InputEvent::MouseMove(..)
            | InputEvent::MouseDoubleClick(..)
            | InputEvent::RightClick(..)
            | InputEvent::MouseWheel(..) => PreGameInput::None,
            InputEvent::Key(Key::Escape) => PreGameInput::Cancel,
            InputEvent::Key(Key::Enter) => PreGameInput::LandingConfirm,
            InputEvent::Key(Key::Left) => PreGameInput::LandingStep(-1, 0),
            InputEvent::Key(Key::Right) => PreGameInput::LandingStep(1, 0),
            InputEvent::Key(Key::Up) => PreGameInput::LandingStep(0, -1),
            InputEvent::Key(Key::Down) => PreGameInput::LandingStep(0, 1),
            InputEvent::Key(_) => PreGameInput::None,
            InputEvent::MouseClick(x, y) if !press_armed => PreGameInput::LandingClick(x, y),
            InputEvent::MouseRelease(x, y) if press_armed => PreGameInput::LandingClick(x, y),
            InputEvent::MouseClick(..) | InputEvent::MouseRelease(..) => PreGameInput::None,
        },
        PreGameStage::Finished => PreGameInput::None,
    };

    match action {
        PreGameInput::None => PreGameOutcome::None,
        PreGameInput::Cancel => PreGameOutcome::Back,
        PreGameInput::MobilizeClick(x, y) => {
            let action = match &mut flow.stage {
                PreGameStage::Mobilize(mobilization) => mobilization.handle_click(x, y),
                _ => CargoAction::None,
            };

            match action {
                CargoAction::Done => {
                    flow.commit_mobilization();
                    PreGameOutcome::Confirmed
                }
                CargoAction::Cancel => PreGameOutcome::Back,
                CargoAction::Help => PreGameOutcome::Help,
                CargoAction::None => PreGameOutcome::None,
            }
        }
        PreGameInput::MobilizeKey(key) => {
            let action = match &mut flow.stage {
                PreGameStage::Mobilize(mobilization) => mobilization.handle_key(key),
                _ => CargoAction::None,
            };

            match action {
                CargoAction::Done => {
                    flow.commit_mobilization();
                    PreGameOutcome::Confirmed
                }
                CargoAction::Cancel => PreGameOutcome::Back,
                CargoAction::Help => PreGameOutcome::Help,
                CargoAction::None => PreGameOutcome::None,
            }
        }
        PreGameInput::LandingConfirm => {
            flow.landing_confirm_pending = false;
            let ok = match &mut flow.stage {
                PreGameStage::Landing(landing) => landing.confirm() == LandingAction::Confirm,
                _ => false,
            };

            if ok {
                flow.commit_landing();
                PreGameOutcome::Confirmed
            } else {
                PreGameOutcome::None
            }
        }
        PreGameInput::LandingStep(dx, dy) => {
            flow.landing_confirm_pending = false;

            if let PreGameStage::Landing(landing) = &mut flow.stage {
                landing.step(dx, dy);
            }

            PreGameOutcome::None
        }
        PreGameInput::LandingClick(x, y) => {
            let action = match &mut flow.stage {
                PreGameStage::Landing(landing) => landing.click(x, y),
                _ => LandingAction::None,
            };

            match action {
                LandingAction::Confirm => {
                    flow.landing_confirm_pending = false;
                    flow.commit_landing();
                    PreGameOutcome::Confirmed
                }
                LandingAction::Expanding => {
                    flow.landing_confirm_pending = true;
                    PreGameOutcome::None
                }
                LandingAction::Cancel => PreGameOutcome::Back,
                LandingAction::None => {
                    flow.landing_confirm_pending = false;
                    PreGameOutcome::None
                }
            }
        }
    }
}

/// Draws the current start-phase stage — the one draw path of
/// `Screen::render` and of the network start-phase frame.
///
/// A missing asset set keeps the frame as it is on the mobilization screen and
/// paints the dark fallback on a landing/finished screen, exactly like the
/// screen arm it replaces.
pub fn draw_stage(
    buffer: &mut max_render::buffer::RgbaBuffer,
    stage: &PreGameStage,
    assets: Option<&crate::assets::Assets>,
    status: &str,
    mouse: Option<(i32, i32)>,
) {
    draw_stage_with_cursor(buffer, stage, assets, status, mouse, true);
}

/// The same draw path with an explicit software-cursor switch.
///
/// `frame_cursor = false` is the interactive window: the SDL hardware cursor
/// is the only mouse pointer, so no second (in-frame) cursor may be painted.
/// `frame_cursor = true` is a headless capture (QA/golden): there is no window
/// and the frame carries the cursor (`Cursor_RenderToBuffer`).
pub fn draw_stage_with_cursor(
    buffer: &mut max_render::buffer::RgbaBuffer,
    stage: &PreGameStage,
    assets: Option<&crate::assets::Assets>,
    status: &str,
    mouse: Option<(i32, i32)>,
    frame_cursor: bool,
) {
    let dark = max_render::buffer::Rgba::rgb(12, 14, 18);

    match stage {
        PreGameStage::Mobilize(mobilization) => {
            if let Some(assets) = assets {
                mobilization.draw(buffer, assets, status, mouse);
            }
        }
        PreGameStage::Landing(landing) => {
            let Some(assets) = assets else {
                buffer.fill(dark);
                return;
            };
            let Some(menu) = assets.menu.as_ref() else {
                buffer.fill(dark);
                return;
            };
            let cursors = if frame_cursor {
                assets.cursors.as_ref()
            } else {
                None
            };

            landing.draw(buffer, menu, cursors, assets.chrome.as_ref(), status, mouse);
        }
        PreGameStage::Finished => buffer.fill(dark),
    }
}

/// How many humans pass the phases (for logs/tests).
pub fn phase_team_order(setup: &LocalSetup) -> Vec<TeamId> {
    setup
        .team_types
        .iter()
        .enumerate()
        .filter(|(_, kind)| **kind == TeamKind::Player)
        .map(|(index, _)| TeamId(index as u8))
        .rev()
        .collect()
}

#[cfg(test)]
#[path = "pregame_tests.rs"]
mod tests;
