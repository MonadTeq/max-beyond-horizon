//! SDL/UI Stage C1 — the single session step: `poll input → order → tick → render`.
//!
//! Every session runs this one skeleton:
//!
//! * the local match — [`crate::App::local_update`] (the SDL screen polls the
//!   input before and draws after, so the step runs with the headless frame);
//! * the lockstep driver — `net::App::run_game_loop`, for the guest and for the
//!   host alike, with the frame supplied by the session ([`SessionFrame`]);
//! * a headless host — the same driver with the headless frame.
//!
//! What the loops used to decide with an `online: bool` is a capability of the
//! dispatcher, read through [`SessionLocal`] (SDL/UI Stage C2):
//!
//! * order stage — [`SessionLocal::session_orders`]: a local match applies the
//!   order through `apply_now`; a lockstep match submits it to the facade
//!   (`net::flush_hud_orders` → `submit`) for the transport;
//! * clock stage — [`SessionLocal::session_tick`]: the local phase machine or one
//!   `App::tick` of the lockstep driver.
//!
//! The step never touches the simulation directly: it only orders the phases.
//!
//! [`SessionFrame`]: crate::session::SessionFrame

use max_core::universe::Dispatcher;

use crate::local::{LocalUpdate, SessionLocal};
use crate::App;

/// What one [`session_step`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepOutcome {
    /// The frame ran to the end; the session continues. The payload is the
    /// local-match report (`LocalUpdate::default` for a lockstep session).
    Continue(LocalUpdate),
    /// The frame asked to leave the session (the window closed, Esc to the menu).
    Leave,
}

/// Input and drawing of a session frame — phases 1 and 4 of [`session_step`].
///
/// The step owns the order of the phases; a frame owns the event source (an SDL
/// window, a QA script, nothing for a headless host) and the drawing.
pub trait SessionFrame<D: Dispatcher> {
    /// Phase 1 — polls this frame's input and passes it to the session input
    /// ([`crate::ui::handle_session_input`]). `false` — the session leaves.
    fn poll_input(&mut self, app: &mut App<D>, dt: f32) -> bool;

    /// Phase 4 — draws the current state. `false` — the frame is gone (the window
    /// was closed), the session leaves.
    fn render(&mut self, app: &mut App<D>) -> bool;

    /// Whether [`Self::render`] really draws and presents this frame.
    ///
    /// The frame probe (`MAX_NET_PROFILE=1`) times the drawing phase only when
    /// the frame owns it. A window sink draws, so the default answers `true`;
    /// [`HeadlessFrame`] answers `false`: a local match polls the input and draws
    /// in the menu loop around the step, so timing the no-op hook would report a
    /// near-zero `render` sample per simulation step next to the real frame.
    fn draws_frame(&self) -> bool {
        true
    }

    /// How many fixed simulation steps this frame carries (phase 3).
    ///
    /// The lockstep driver runs exactly one step per frame (the 60 Hz frame is
    /// the simulation clock). A local match plans a whole number of fixed
    /// 60 Hz steps per drawn frame ([`crate::presentation::FixedStepClock`]), so
    /// its frame carries the planned count and the one skeleton owns the fixed
    /// step loop for every session.
    fn steps_per_frame(&self) -> u32 {
        1
    }

    /// Presentation-only frame while the lockstep driver waits at a barrier.
    ///
    /// The driver is blocked between two steps; a windowed client must keep
    /// painting (and its panel-open animation running) instead of freezing on the
    /// last frame. The default renders the current state, enough for a frame
    /// without an animation; the UI frame advances the presentation clock and
    /// pumps the window queue. `false` — the window is gone.
    fn wait_frame(&mut self, app: &mut App<D>) -> bool {
        self.render(app)
    }

    /// One frame of the desync popup: the lockstep driver has stopped between
    /// turns and only this modal may receive input (`DesyncMenu::Run`).
    ///
    /// The default polls the frame input and redraws, so a windowed sink needs no
    /// override; a headless frame never has a player to ask.
    fn desync_frame(&mut self, app: &mut App<D>) -> bool {
        self.poll_input(app, 1.0 / 60.0) && self.render(app)
    }

    /// One frame of a match start phase (mobilization / landing site).
    ///
    /// The default confirms the default screens and returns: a headless run, a
    /// frame counter and the window-only sink have no start-phase UI and must not
    /// block the match on a screen nobody can see. The UI session frame overrides
    /// it with the real `CargoMenu`/landing screens and their input.
    fn mission_setup_frame(
        &mut self,
        _app: &mut App<D>,
        flow: &mut crate::pregame::PreGameFlow,
    ) -> bool {
        flow.auto_confirm();
        true
    }

    /// One frame of a network start phase after the local screens are confirmed
    /// while the peers' packet 12 is still missing. `false` — the window is gone.
    fn mission_setup_wait_frame(
        &mut self,
        _app: &mut App<D>,
        _flow: &crate::pregame::PreGameFlow,
    ) -> bool {
        true
    }

    /// The match is over: shows the victory/defeat screen and lets the player
    /// close it. `false` — the window is gone.
    fn session_over(&mut self, _app: &mut App<D>) -> bool {
        true
    }

    /// First-connection status (retry/fallback `data_hash`). `false` — close.
    fn join_status(&mut self, _message: &str) -> bool {
        true
    }
}

/// The frame of a session without a window.
///
/// Used by the headless host/guest (`run_game_loop` without a sink) and by a
/// caller that polls the input and draws outside the step: a local match has one
/// event queue for the menu screens and the session, so `run_ui` polls before
/// [`crate::App::local_update`] and draws after it.
pub struct HeadlessFrame;

impl<D: Dispatcher> SessionFrame<D> for HeadlessFrame {
    fn poll_input(&mut self, _app: &mut App<D>, _dt: f32) -> bool {
        true
    }

    fn render(&mut self, _app: &mut App<D>) -> bool {
        true
    }

    /// The local menu loop draws its own frame after the step.
    fn draws_frame(&self) -> bool {
        false
    }
}

/// The frame of the local menu loop: the loop polls the one event queue of the
/// menus and the session before the step and draws after it, so the frame only
/// carries the planned fixed steps of this drawn frame.
///
/// The shared [`session_step`] owns the fixed step loop for every session: the
/// lockstep driver's window sink carries one step, the local frame carries the
/// [`crate::presentation::FixedStepClock`] plan of the frame (0 — paused or a
/// step was dropped, up to [`crate::presentation::MAX_STEPS_PER_FRAME`]).
pub struct LocalMenuFrame {
    /// The fixed 60 Hz steps planned for this drawn frame.
    pub steps: u32,
}

impl<D: Dispatcher> SessionFrame<D> for LocalMenuFrame {
    fn poll_input(&mut self, _app: &mut App<D>, _dt: f32) -> bool {
        true
    }

    fn render(&mut self, _app: &mut App<D>) -> bool {
        true
    }

    /// The menu loop takes the input and draws outside the step.
    fn draws_frame(&self) -> bool {
        false
    }

    fn steps_per_frame(&self) -> u32 {
        self.steps
    }
}

/// A session without a frame (a headless host or guest): every phase is the
/// permissive no-op, exactly like [`HeadlessFrame`].
///
/// One frame contract for every driver: the network loop passes
/// `Option<&mut dyn SessionFrame<D>>` to [`session_step`] and to the
/// start-phase/result hooks, so there is no separate sink trait between the
/// window and the headless run.
impl<D: Dispatcher> SessionFrame<D> for Option<&mut dyn SessionFrame<D>> {
    fn poll_input(&mut self, app: &mut App<D>, dt: f32) -> bool {
        match self {
            Some(frame) => frame.poll_input(app, dt),
            None => true,
        }
    }

    fn render(&mut self, app: &mut App<D>) -> bool {
        match self {
            Some(frame) => frame.render(app),
            None => true,
        }
    }

    fn draws_frame(&self) -> bool {
        self.as_ref().is_some_and(|frame| frame.draws_frame())
    }

    fn steps_per_frame(&self) -> u32 {
        self.as_ref().map_or(1, |frame| frame.steps_per_frame())
    }

    fn wait_frame(&mut self, app: &mut App<D>) -> bool {
        match self {
            Some(frame) => frame.wait_frame(app),
            None => true,
        }
    }

    fn mission_setup_frame(
        &mut self,
        app: &mut App<D>,
        flow: &mut crate::pregame::PreGameFlow,
    ) -> bool {
        match self {
            Some(frame) => frame.mission_setup_frame(app, flow),
            None => {
                flow.auto_confirm();
                true
            }
        }
    }

    fn mission_setup_wait_frame(
        &mut self,
        app: &mut App<D>,
        flow: &crate::pregame::PreGameFlow,
    ) -> bool {
        match self {
            Some(frame) => frame.mission_setup_wait_frame(app, flow),
            None => true,
        }
    }

    fn session_over(&mut self, app: &mut App<D>) -> bool {
        match self {
            Some(frame) => frame.session_over(app),
            None => true,
        }
    }

    fn join_status(&mut self, message: &str) -> bool {
        match self {
            Some(frame) => frame.join_status(message),
            None => true,
        }
    }
}

/// The one session step: `poll input → order → tick → render` (SDL/UI Stage C1).
///
/// Dispatcher-generic: a local match and a lockstep match (guest or host) execute
/// exactly this function. The immediate/queued difference is resolved by the
/// dispatcher capability inside [`SessionLocal::session_orders`] — never by a flag
/// passed to the step.
pub fn session_step<D, F>(app: &mut App<D>, dt: f32, frame: &mut F) -> StepOutcome
where
    D: Dispatcher,
    App<D>: SessionLocal,
    F: SessionFrame<D> + ?Sized,
{
    // 1. Poll input: the session handlers build orders through the command channel.
    if !frame.poll_input(app, dt) {
        return StepOutcome::Leave;
    }

    // 2. Order: the dispatcher capability decides between `apply_now` (local) and
    //    `hud.pending` → `flush_hud_orders` → `submit` (lockstep).
    app.session_orders();

    // 3. Tick: the clock of this session. The frame owns the number of fixed
    //    steps (one for the lockstep driver, the planned 60 Hz steps for a local
    //    match); the skeleton owns the loop and merges the per-step report.
    let update = {
        let steps = frame.steps_per_frame();
        let mut merged = LocalUpdate::default();

        if steps > 0 {
            let _tick = crate::net::perf::phase(crate::net::perf::Phase::Tick);

            for _ in 0..steps {
                let step = app.session_tick(dt);

                merged.ticked |= step.ticked;
                merged.turn_closed |= step.turn_closed;
                merged.ai_started |= step.ai_started;
                merged.finished |= step.finished;
            }
        }

        merged
    };

    // 4. Render: the frame draws the state the tick just produced.
    let drawn = if frame.draws_frame() {
        let _render = crate::net::perf::phase(crate::net::perf::Phase::Render);
        frame.render(app)
    } else {
        frame.render(app)
    };

    if !drawn {
        return StepOutcome::Leave;
    }

    StepOutcome::Continue(update)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame that owns its drawing (a window sink).
    struct DrawingFrame;

    impl SessionFrame<max_core::universe::LocalDispatcher> for DrawingFrame {
        fn poll_input(
            &mut self,
            _app: &mut App<max_core::universe::LocalDispatcher>,
            _dt: f32,
        ) -> bool {
            true
        }

        fn render(&mut self, _app: &mut App<max_core::universe::LocalDispatcher>) -> bool {
            true
        }
    }

    /// The probe's render phase belongs to the frame that draws, not to the
    /// local menu loop's no-op hook (the loop times its own drawing).
    #[test]
    fn the_headless_frame_does_not_own_the_drawing_phase() {
        type Local = max_core::universe::LocalDispatcher;

        let headless: &dyn SessionFrame<Local> = &HeadlessFrame;
        let drawing: &dyn SessionFrame<Local> = &DrawingFrame;

        assert!(!headless.draws_frame());
        assert!(drawing.draws_frame());
    }

    /// The frame owns the fixed-step plan; every window/headless frame keeps the
    /// lockstep one-step-per-frame contract.
    #[test]
    fn the_frame_owns_the_fixed_step_plan() {
        type Local = max_core::universe::LocalDispatcher;

        let headless: &dyn SessionFrame<Local> = &HeadlessFrame;
        let drawing: &dyn SessionFrame<Local> = &DrawingFrame;
        assert_eq!(headless.steps_per_frame(), 1);
        assert_eq!(drawing.steps_per_frame(), 1);

        let zero: &dyn SessionFrame<Local> = &LocalMenuFrame { steps: 0 };
        let three: &dyn SessionFrame<Local> = &LocalMenuFrame { steps: 3 };
        assert_eq!(zero.steps_per_frame(), 0);
        assert_eq!(three.steps_per_frame(), 3);
    }
}
