//! The HUD bridges into the application session (`App<D>`).
//!
//! Split from `hud` under HR-2.2; behaviour-neutral.

use super::*;

/// Hard cap of one network **computer** team's turn, seconds.
///
/// Owner decision 2026-12-10: the AI of a network party always gets a 20 s
/// budget and must pass the turn at its expiry, even when the human Turn Time is
/// `No Limit`. The value is a fixed match rule of the port, not a party setting.
pub const NETWORK_AI_TURN_SECONDS: u32 = 20;

/// Countdown of the network turn timer — `GameManager_TurnTimerValue` of
/// `GameManager_SyncTurnTimer` (`game_manager.cpp:5033-5061`).
///
/// The oracle starts the clock at the beginning of every **team turn**:
/// `GameManager_UpdateGui` runs at each `start_team` and calls
/// `GameManager_UpdateTurnTimer(true, ini_timer_setting)` (`:2490-2492`) with
/// `settings["timer"]` for a human team and `max(settings["endturn"], 45)` for a
/// computer team (`:2416-2476`). The port keeps the human value from the party
/// settings and gives every computer team [`NETWORK_AI_TURN_SECONDS`]; the team
/// turn start calls [`App::restart_network_turn_timer`]. At zero the countdown
/// raises `GameManager_RequestMenuExit`, which closes the local human turn
/// (`:5048-5051`). The port runs the clock on the fixed session frames
/// (`SESSION_FRAME_DT`), so the value does not depend on the render rate.
/// Presentation only — it never enters the snapshot/CRC.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NetworkTurnTimer {
    /// Seconds of the current team turn: the party `timer` for a human team,
    /// [`NETWORK_AI_TURN_SECONDS`] for a computer team; `0` — no limit.
    limit: u32,
    /// The party Turn Time (`settings["timer"]`) — the human team budget.
    party_limit: u32,
    /// Whole seconds left — the integer `GameManager_TurnTimerValue` prints.
    left: u32,
    /// Sub-second remainder of the frame clock.
    accum: f32,
    /// The round the countdown belongs to (`GameState::turn_counter`).
    turn: i32,
}

impl NetworkTurnTimer {
    /// A clock for a turn of `seconds` (`0` — no limit).
    pub fn new(seconds: i32) -> Self {
        let limit = seconds.clamp(0, 3599) as u32;

        Self {
            limit,
            party_limit: limit,
            left: limit,
            accum: 0.0,
            turn: i32::MIN,
        }
    }

    /// The party Turn Time of this match (`settings["timer"]`, seconds).
    pub const fn party_limit(self) -> u32 {
        self.party_limit
    }

    /// Restarts the countdown for a new **team turn**.
    ///
    /// A human team gets the party Turn Time; a computer team gets the fixed
    /// [`NETWORK_AI_TURN_SECONDS`] budget, independent of the party setting (a
    /// `No Limit` human timer does not extend the AI turn).
    pub fn restart(&mut self, computer: bool) {
        self.limit = if computer {
            NETWORK_AI_TURN_SECONDS
        } else {
            self.party_limit
        };
        self.left = self.limit;
        self.accum = 0.0;
    }

    /// Remaining whole seconds, as `GameManager_DrawTurnTimer` shows them.
    pub const fn remaining(self) -> u32 {
        self.left
    }

    /// One session frame: restarts at a new round and counts down; returns `true`
    /// on the single frame the countdown reaches zero (the local turn must close).
    pub fn advance(&mut self, dt: f32, turn: i32) -> bool {
        if self.limit == 0 {
            self.left = 0;
            self.accum = 0.0;
            self.turn = turn;

            return false;
        }

        if turn != self.turn {
            self.turn = turn;
            self.left = self.limit;
            self.accum = 0.0;

            return false;
        }

        if self.left == 0 {
            return false;
        }

        self.accum += dt.max(0.0);
        if self.accum < 1.0 {
            return false;
        }

        let whole = (self.accum.floor() as u32).min(self.left);

        self.accum -= whole as f32;
        self.left -= whole;

        self.left == 0
    }
}

// Selection, orders and End Turn read/mutate only the facade and the UI state,
// never the transport policy — so they live in the dispatcher-agnostic `App<D>`
// surface (`game-universe-stage-c.md` §2). The generic `App::select_next_unit`
// calls `select_unit`, and the network driver sends the same queued orders.
impl<D: Dispatcher> App<D> {
    /// HUD state (selection, log, preview).
    pub fn hud(&self) -> &HudState {
        &self.hud
    }

    /// Editable HUD state.
    pub fn hud_mut(&mut self) -> &mut HudState {
        &mut self.hud
    }

    /// Whether `Shift` is pressed — C++ `GameManager_IsShiftKeyPressed` (cursor
    /// `CURSOR_WAY`, route by points).
    pub fn shift_pressed(&self) -> bool {
        self.hud.shift_pressed
    }

    /// Sets the `Shift` state (SDL modifier layer/QA).
    pub fn set_shift_pressed(&mut self, pressed: bool) {
        self.hud.shift_pressed = pressed;
    }

    /// Local player team (`player_team` of the match).
    pub fn player_team(&self) -> TeamId {
        self.state_ref().player_team()
    }

    /// The selected unit, if it still exists.
    pub fn selected_unit(&self) -> Option<&UnitInfo> {
        self.hud.selected.and_then(|id| self.state_ref().unit(id))
    }

    /// Selects a unit (a stale id is ignored on read).
    pub fn select_unit(&mut self, id: Option<UnitId>) {
        self.hud.select(id);
        // `WINDOW_CORNER_FLIC` portrait: the new unit immediately gets frame 0 of its FLC
        // (`GameManager_MenuUnitSelect` → `MenuCreateFlic`).
        self.refresh_portrait();
    }

    /// Takes the accumulated HUD orders for sending to the session.
    pub fn take_outgoing_orders(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.hud.pending)
    }

    /// Flushes the HUD command queue locally (demo mode without the network).
    ///
    /// This is the **command channel** with immediate application: every command
    /// already sits in [`hud::HudState::pending`] (built by the HUD, the menus or
    /// the build site), and the demo has no session driver to `submit` it, so it
    /// goes through the facade's immediate entry
    /// ([`GameUniverse::apply_now`]) — exactly like a packet from the network.
    /// Returns the number of applied commands.
    ///
    /// SDL/UI Stage B (B3): the immediate application is byte-equivalent to
    /// `submit` + the next `tick` for every command kind the UI puts here
    /// (`tests/channel_equivalence.rs`); `06` is not flushed through this method —
    /// the turn close uses `end_local_turn` (B1).
    pub fn flush_orders(&mut self) -> usize {
        let pending = std::mem::take(&mut self.hud.pending);
        let mut applied = 0;

        for command in pending {
            if self.apply_immediate(command) == max_core::events::ApplyOutcome::Applied {
                applied += 1;
            }
        }

        applied
    }

    /// End Turn of a demo (non-local, non-network) match.
    ///
    /// SDL/UI Stage B, B1 (owner decision 1): the demo path closes the turn through
    /// the facade's local-machine entry [`GameUniverse::end_local_turn`] — the same
    /// atomic operation a local match uses (immediate `06`, `enter_end_turn`, one
    /// run of the team-turn machine). It is **not** `submit(06)`: a queued `06` is
    /// applied inside the next `tick` and enters `EndTurn` again, which would shift
    /// the snapshot by a tick and close the wrong phase (stage-B §5 gate).
    ///
    /// The dispatcher gate inside the facade keeps a network match out of the
    /// machine (`Dispatcher::advances_turns`); a network match closes its turn
    /// through the barrier FSM, not through this method.
    ///
    /// `true` — the machine finished the match (`check_end_game_conditions` inside
    /// `finish_turn`); the log line reports it.
    ///
    /// The turn close waits for walking units (`max_core::ClosingTurn`): the
    /// movement budget paces them on every tick, and the machine runs on the tick that
    /// ends the walk, so the log line says that the turn is waiting for them.
    ///
    /// A complex with a negative balance **interrupts** the close
    /// (`game_manager.cpp:854-856`): the factories stop, the WARN is shown, the turn
    /// stays open and the next End Turn passes once the balance is covered.
    pub fn end_turn(&mut self) -> bool {
        let team = self.state_ref().player_team();

        // `GameManager_TurnTimerValue == 0`: this demo entry has no local turn clock
        // (no `LocalGame`), so the value is zero, as in a match with the turn limit
        // off (`settings["timer"] == 0`). The simulation reads it only at a blocked
        // route cell (`GroundPath::Execute`, `groundpath.cpp:415-423`).
        let timer_zero = self
            .local()
            .is_none_or(|local| local.setup.timer == 0 || local.timer_left <= 0.0);

        let over = match self.universe.end_local_turn_with(team, timer_zero, false) {
            max_core::universe::LocalTurnClose::Closed { over } => over,
            max_core::universe::LocalTurnClose::Interrupted { message } => {
                if let Some(message) = message {
                    self.hud.push_log(message.replace('\n', " "));
                    self.hud
                        .set_notice(message, crate::hud::NoticeKind::ProductionShortage);
                }
                self.hud
                    .push_log("End Turn: shortage — the turn is not passed".to_string());

                return false;
            }
        };
        let line = if over {
            "End Turn: game over".to_string()
        } else if self.universe.turn_close_pending() {
            "End Turn: waiting for units to finish moving".to_string()
        } else {
            format!("End Turn: turn {} begins", self.state_ref().turn_counter())
        };

        self.hud.push_log(line);
        over
    }
}

// The turn timer value is read by the panel for every application type; the local
// match is the only one that counts it (`App::local`, dispatcher-agnostic field).
impl<D: Dispatcher> App<D> {
    /// Remaining turn timer in seconds — `GameManager_TurnTimerValue`.
    ///
    /// C++ stores it as an integer number of seconds and decreases it by 1 per second
    /// (`GameManager_SyncTurnTimer`, `game_manager.cpp:5033`); the panel shows
    /// `"%2.2i:%2.2i"` of this value (`GameManager_DrawTurnTimer`). In the port
    /// the local match counts `f32` seconds ([`crate::local::LocalGame`]),
    /// so `ceil` is taken here — exactly the number C++ would show in
    /// the current second (`180.0 → «03:00»`, `179.4 → «03:00»`, `178.9 → «02:59»`).
    ///
    /// A lockstep match counts the same clock from the lobby's `settings["timer"]`
    /// ([`NetworkTurnTimer`], `GameManager_SyncTurnTimer`); a demo without a match
    /// clock keeps `00:00` in `COLOR_RED` (`GameManager_DrawTurnTimer(0)`).
    pub fn turn_timer_seconds(&self) -> u32 {
        if let Some(local) = self.local() {
            let seconds = local.timer_left.ceil();

            return seconds.clamp(0.0, 3599.0) as u32;
        }

        if let Some(timer) = self.net_turn_timer {
            return timer.remaining();
        }

        self.hud().panels.timer_seconds
    }

    /// The lobby team names of this match (`team_names[i]`), for the game-over
    /// table. Empty before a lobby supplies them.
    pub fn match_team_names(&self) -> &[String; crate::local::LOCAL_TEAM_COUNT] {
        &self.match_team_names
    }

    /// Installs the lobby team names (start of a network match; presentation only).
    pub fn set_match_team_names(&mut self, names: [String; crate::local::LOCAL_TEAM_COUNT]) {
        self.match_team_names = names;
    }

    /// Starts the match turn timer (`settings["timer"]`, seconds; `0` — no limit).
    ///
    /// The value is the **party** Turn Time: the lobby block (`ini_timer` of
    /// packet 30/37) or the `Turn Time` row of the `Options` screen, which writes
    /// the same block back to the live lobby. It is not a compiled-in default.
    pub fn set_network_turn_timer(&mut self, seconds: i32) {
        self.net_turn_timer = Some(NetworkTurnTimer::new(seconds));
    }

    /// The party Turn Time of the running match, seconds (`0` — no limit).
    ///
    /// A match without a lobby clock (`net_turn_timer` is `None`, e.g. a unit
    /// fixture) reports `0`: no limit, never an invented default.
    pub fn network_turn_timer_party_limit(&self) -> u32 {
        self.net_turn_timer.map_or(0, |timer| timer.party_limit())
    }

    /// Restarts the network countdown for a new team turn — the oracle's
    /// `GameManager_UpdateTurnTimer(true, ini_timer_setting)` at each
    /// `GameManager_UpdateGui` (`game_manager.cpp:2490-2492`).
    ///
    /// `computer` selects the team's budget: a computer team always gets
    /// [`NETWORK_AI_TURN_SECONDS`]; a human team gets the party Turn Time.
    pub fn restart_network_turn_timer(&mut self, computer: bool) {
        if let Some(timer) = self.net_turn_timer.as_mut() {
            timer.restart(computer);
        }
    }

    /// One frame of the network turn timer; `true` when the countdown expired and
    /// the local turn must close (`GameManager_RequestMenuExit`).
    pub fn advance_network_turn_timer(&mut self, dt: f32) -> bool {
        let turn = self.state_ref().turn_counter();

        self.net_turn_timer
            .as_mut()
            .is_some_and(|timer| timer.advance(dt, turn))
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
