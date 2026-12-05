//! Closing-turn movement and the per-tick movement budget.
//! Split from `game` under HR-2.2; behaviour-neutral.

use super::*;

/// Whether the movement budget paces this unit's order pass — the port of the
/// movement part of the oracle's `Access_AreTaskEventsPending` (`access.cpp:2269`):
/// a route is installed and the order is in `ORDER_STATE_IN_PROGRESS`/
/// `ORDER_STATE_IN_TRANSITION` ([`UnitInfo::route_pending`]).
///
/// Projectiles (`MISSILE_UNIT`) and effect units are excluded: the oracle flies a
/// projectile by `max_velocity` pixel steps without spending a turn's movement
/// allowance, and a projectile carries no route sprite whose position the player
/// could compare with the simulation cell. An explosion effect never has a pending
/// route at all. A halted, firing or exploding unit keeps its normal per-tick pass.
pub(crate) fn paced_movement(unit: &UnitInfo) -> bool {
    unit.route_pending() && unit.flags & unit_flags::MISSILE_UNIT == 0
}

impl GameState {
    // -----------------------------------------------------------------------
    // End of turn (DESIGN §5.3, `game_manager.cpp:2042-2087`)
    // -----------------------------------------------------------------------

    /// Opening of the end-of-turn route drain — `GameManager_TeamTurnTurnBased` /
    /// `GameManager_TeamTurnConcurrent` "waiting for units to finish moving":
    ///
    /// ```c
    /// while (Access_AreTaskEventsPending()) {
    ///     GameManager_ProgressTurn();     // one ProcessTick(false)
    /// }
    /// ```
    ///
    /// (`game_manager.cpp:488-490` after `UpdateGui` of the team, and `:549-558`
    /// for the concurrent round close). The team's `06` has already run and the
    /// phase is `GAME_STATE_9_END_TURN`; every following [`Self::tick`] is the
    /// oracle's `GameManager_ProgressTurn` (`game_manager.cpp:2586`) — a full
    /// `GameManager_ProcessTick(false)`: `UnitsManager_ProcessOrders` with the
    /// movement, `UnitsManager_AssessAttacks` (reaction fire) and the
    /// `UnitEvent_UnitEvents` (the emergency stops queued by
    /// `Access_UpdateMapStatus`).
    ///
    /// The movement of the closing team is **not** walked here: as in the oracle it
    /// stays in the tick loop, paced by the simulation-wide movement budget
    /// ([`Self::grant_movement_budget`]), so the simulation walks the route at the
    /// speed the frame draws it — the intercept, the shot and the death then happen
    /// on the cell the player sees.
    ///
    /// The pending set is the oracle's movement predicate, not only the routes being
    /// walked: a move order that was just issued (`ORDER_STATE_INIT`, no path yet —
    /// the map click of the oracle and the port's `ORDER_MOVE`/`INIT` group/air
    /// packet) is requested and walked inside the drain too
    /// ([`Self::task_events_pending`]), so the unit moves **at the turn end** and
    /// not during the next team's turn.
    ///
    /// Returns `true` while a movement order is still pending: the caller has to keep
    /// ticking before the turn may close ([`Self::closing_turn_pending`]).
    pub(crate) fn begin_end_turn_movement(&mut self, team: TeamId, timer_zero: bool) -> bool {
        self.closing_turn = Some(ClosingTurn {
            team,
            passes: 0,
            timer_zero,
        });

        self.task_events_pending(team)
    }
    /// Whether a turn close is in progress ([`ClosingTurn`]).
    pub(crate) fn closing_turn_active(&self) -> bool {
        self.closing_turn.is_some()
    }
    /// Whether the closing team still has a route to walk — the port of the
    /// oracle's `while (Access_AreTaskEventsPending())` predicate
    /// ([`Self::task_events_pending`]). `false` when no turn is closing.
    pub(crate) fn closing_turn_pending(&self) -> bool {
        self.closing_turn
            .as_ref()
            .is_some_and(|closing| self.task_events_pending(closing.team))
    }
    /// The team whose turn is closing, if any.
    pub(crate) fn closing_turn_team(&self) -> Option<TeamId> {
        self.closing_turn.as_ref().map(|closing| closing.team)
    }
    /// `GameManager_TurnTimerValue == 0` for the turn that is closing
    /// ([`ClosingTurn::timer_zero`]).
    ///
    /// `GroundPath::Execute` reads it at a blocked cell: with the turn clock still
    /// running the unit asks for a new path and keeps walking
    /// (`Paths_RequestPath` → `ORDER_STATE_NEW_ORDER`, `groundpath.cpp:419-423`);
    /// with the clock at zero the order stops and the route is dropped
    /// (`UnitInfo::BlockedOnPathRequest`, `:417-418`). The rule applies to the
    /// whole simulation (every unit's order pass), exactly like the oracle's
    /// global `GameManager_GameState`/`GameManager_TurnTimerValue` pair, hence a
    /// state query rather than a parameter of the order pass.
    pub(crate) fn turn_timer_zero(&self) -> bool {
        self.closing_turn
            .as_ref()
            .is_some_and(|closing| closing.timer_zero)
    }
    /// Ends the closing state (the drain is over).
    pub(crate) fn end_closing_turn(&mut self) -> Option<TeamId> {
        self.closing_turn.take().map(|closing| closing.team)
    }
    /// Passes the closing drain has run (diagnostics and tests).
    pub(crate) fn closing_turn_passes(&self) -> u32 {
        self.closing_turn
            .as_ref()
            .map(|closing| closing.passes)
            .unwrap_or(0)
    }
    /// Credit one routed unit gains per tick, in [`DRAIN_UNITS_PER_PIXEL`] units.
    ///
    /// `fast_movement` ("Double Unit Steps") doubles it, as C++
    /// `GameManager_FastMovement` doubles the movement velocity
    /// (`unitinfo.cpp:1742`).
    pub(crate) fn movement_units_per_tick(&self) -> i64 {
        if self.fast_movement {
            DRAIN_UNITS_PER_TICK * 2
        } else {
            DRAIN_UNITS_PER_TICK
        }
    }
    /// Largest number of whole pixels one order pass may advance.
    ///
    /// One tick's budget rounded up: `ceil(64 / 15) = 4`…`5` pixels at the normal
    /// pace, `9` with `fast_movement`. A banked credit (a cell boundary or a blocked
    /// pass) never makes the sprite jump farther than this in one frame.
    pub(crate) fn movement_pixel_cap(&self) -> i64 {
        (self.movement_units_per_tick() + DRAIN_UNITS_PER_PIXEL - 1) / DRAIN_UNITS_PER_PIXEL
    }
    /// End cell of the route the unit is walking (the credit key).
    pub(crate) fn route_end(unit: &UnitInfo) -> (i16, i16) {
        unit.path
            .as_ref()
            .map(UnitPath::end)
            .unwrap_or((unit.grid.x, unit.grid.y))
    }
    /// Whole pixels the order pass of `id` may advance this tick.
    ///
    /// The credit is granted per tick by [`Self::grant_movement_budget`]; a route
    /// that starts **during** a pass (a path request completed, a fresh order) gets
    /// one tick's allowance here, so the first pixel of the route moves on the same
    /// pass — as the oracle's `ExecuteMove` → `Move` does.
    pub(crate) fn movement_pixels(&mut self, id: UnitId) -> i64 {
        let units = self.movement_units_per_tick();
        let cap = self.movement_pixel_cap();
        let end = self.unit(id).map(Self::route_end).unwrap_or((0, 0));

        let entry = self.movement_budget.entry(id).or_insert(MovementCredit {
            credit: units,
            end,
            air: None,
        });

        if entry.end != end {
            entry.credit = units;
            entry.end = end;
            entry.air = None;
        }

        (entry.credit / DRAIN_UNITS_PER_PIXEL).min(cap)
    }
    /// Charges the movement budget of `id` by the `pixels` its order pass advanced.
    ///
    /// A blocked pass advances nothing and costs nothing: the oracle's
    /// `UnitInfo::RegisterMovementWait` retry keeps one attempt per tick, as before.
    /// The credit may go slightly negative on an air step whose rounded pixel
    /// position advanced one pixel more than the axis charge of the same pass; the
    /// next grant covers it, so the pace self-corrects.
    pub(crate) fn spend_movement(&mut self, id: UnitId, pixels: i64) {
        if pixels <= 0 {
            return;
        }

        if let Some(entry) = self.movement_budget.get_mut(&id) {
            entry.credit -= pixels * DRAIN_UNITS_PER_PIXEL;
        }
    }
    /// Sub-step phase of the air segment `path` for `id`, started from the unit's
    /// current pixel ([`AirCredit::new`]) when the segment is new.
    pub(crate) fn air_credit(
        &mut self,
        id: UnitId,
        path: &crate::unit::AirPath,
        unit: &UnitInfo,
    ) -> Option<&mut AirCredit> {
        let entry = self.movement_budget.get_mut(&id)?;

        match entry.air {
            Some(phase) if phase.matches(path) => {}
            _ => entry.air = Some(AirCredit::new(path, unit)),
        }

        entry.air.as_mut()
    }
    /// Grants this tick's movement budget to every routed unit — called before
    /// [`Self::process_orders`].
    ///
    /// The budget is granted to **all** units walking a route, of every team and in
    /// every phase, not only to the closing team: the simulation itself walks the
    /// pixels at [`MOVEMENT_CELLS_PER_SECOND`], so the frame can draw every unit on
    /// its simulation pixel and a shot always lands where the sprite is.
    ///
    /// The credit banks at most [`DRAIN_CREDIT_CAP`] (two ticks), and the pass moves
    /// at most [`Self::movement_pixel_cap`] pixels, so a unit blocked by another one
    /// does not sprint when the blocker leaves. A new route (a different end cell)
    /// starts with a fresh credit: the movement must not inherit the debt of the
    /// previous route.
    pub(crate) fn grant_movement_budget(&mut self) {
        let units = self.movement_units_per_tick();

        if let Some(closing) = self.closing_turn.as_mut() {
            closing.passes = closing.passes.saturating_add(1);
        }

        let mut moving: Vec<(UnitId, (i16, i16))> = Vec::new();
        for kind in UnitListKind::ALL {
            for id in self.unit_list(kind) {
                let Some(unit) = self.unit(*id) else { continue };

                if !paced_movement(unit) {
                    continue;
                }

                // A frozen foreign route banks no credit: it stands still until its
                // own turn ([`Self::order_pass_frozen`]).
                if self.order_pass_frozen(unit) {
                    continue;
                }

                moving.push((*id, Self::route_end(unit)));
            }
        }

        // Units that stopped walking (out of speed, halted, destroyed) drop out —
        // the next route starts with a fresh credit.
        self.movement_budget
            .retain(|id, _| moving.iter().any(|(moving_id, _)| moving_id == id));

        for (id, end) in moving {
            // A fresh entry starts from zero so this tick's grant is the first
            // allowance; an existing route banks it (capped).
            let entry = self.movement_budget.entry(id).or_insert(MovementCredit {
                credit: 0,
                end,
                air: None,
            });

            if entry.end != end {
                entry.credit = units;
                entry.end = end;
                entry.air = None;
            } else {
                entry.credit = (entry.credit + units).min(DRAIN_CREDIT_CAP.max(units));
            }
        }
    }
}
