//! Order refresh for the active team and the start of its turn.
//! Split from `game` under HR-2.2; behaviour-neutral.

use super::*;

impl GameState {
    /// `Access_AreTaskEventsPending` (`access.cpp:2269-2306`) — the predicate of the
    /// turn-close drain
    /// (`while (Access_AreTaskEventsPending()) GameManager_ProgressTurn();`,
    /// `game_manager.cpp:488-490`, `:549-558`).
    ///
    /// # Scope: the closing team only (owner decision 2026-12-04)
    ///
    /// The oracle walks every team's lists because its `UnitsManager_ProcessOrders`
    /// runs for every unit in `GAME_STATE_8_IN_GAME`; the Turn Based invariant is
    /// nonetheless that a team's orders belong to **its own** turn: they were given
    /// and executed while that team's turn was active and are completed by the drain
    /// of that team's own turn close. A foreign team's unit must therefore be
    /// **frozen** until its own turn starts: it neither holds this boundary nor is
    /// processed by it (see [`Self::order_pass_frozen`]). Reading the oracle's
    /// predicate globally (`68427f6e`) let a foreign route/site work spill into the
    /// closing team's turn — the owner's live defect "a GREEN unit walks during RED's
    /// turn".
    ///
    /// The **movement** part of the oracle predicate is ported here verbatim, for the
    /// closing team:
    ///
    /// ```c
    /// ((*it).GetOrder() == ORDER_MOVE && (*it).GetOrderState() != ORDER_STATE_EXECUTING_ORDER) ||
    /// ((*it).GetOrder() == ORDER_MOVE_TO_UNIT && (*it).GetOrderState() != ORDER_STATE_EXECUTING_ORDER) ||
    /// ((*it).GetOrder() == ORDER_MOVE_TO_ATTACK && (*it).GetOrderState() != ORDER_STATE_EXECUTING_ORDER)
    /// ```
    ///
    /// i.e. **every movement order that has not stopped yet** — not only the route
    /// being walked ([`UnitInfo::route_pending`]: a path plus
    /// `IN_PROGRESS`/`IN_TRANSITION`). A move order that was just given is in
    /// `ORDER_STATE_INIT` and has **no path yet** (the oracle's human map click,
    /// `GameManager_SetUnitOrder`, `game_manager.cpp:4152-4194`; the port's
    /// `ORDER_MOVE`/`INIT` packet 08 for a group leader / an aircraft,
    /// `hud::build_group_move_order`/`build_air_move_order`), and the path request
    /// states (`NEW_ORDER`, `MOVE_GETTING_PATH`, `ISSUING_PATH`) are pending too.
    ///
    /// Without those states the turn closed **before** the unit started: the order
    /// was then executed on a following tick, i.e. during the next team's turn
    /// (manual defect "units with an assigned route do not walk it at the end of the
    /// turn"). This predicate keeps the turn open for them, so the drain
    /// ([`Self::begin_end_turn_movement`]) runs the ordinary order pass
    /// ([`Self::process_orders`] → `UnitsManager_ProcessOrderMove` →
    /// `GroundPath::Execute`) and the unit walks its route with the remaining
    /// `speed` — exactly the rules of a move during the player's own turn.
    ///
    /// The drain is bounded: `GroundPath::Execute` stops at `speed == 0`
    /// (`Paths_CalculateStep` false → `ORDER_STATE_EXECUTING_ORDER`, the rest of the
    /// route kept) and at a blocked step (`BlockedOnPathRequest`), and the
    /// synchronous pathfinding resolves a request on the next tick, so the predicate
    /// turns false within the route length.
    ///
    /// The oracle's tape/scaling/activation clauses (`ORDER_AWAIT_TAPE_POSITIONING`,
    /// `ORDER_AWAIT_SCALING`, `ORDER_ACTIVATE`, `ORDER_AWAIT_DISABLE|STEAL`) are kept
    /// for the closing team: a constructor still preparing its construction site or a
    /// building still scaling finishes that work inside its own turn close instead of
    /// leaving it to the next team. They are **not** read from foreign teams any more:
    /// that work is frozen by [`Self::order_pass_frozen`] and resumes in the foreign
    /// team's own turn.
    ///
    /// Deviation from the oracle: the generic `ORDER_STATE_INIT` clause stays out.
    /// The movement clauses below already cover an `INIT` move order
    /// (`state != EXECUTING_ORDER`), and the scripted driver issues `Sentry`/`INIT`
    /// (its stale-attack release) — the oracle's generic `INIT` clause would hold such
    /// a turn forever (manual defect of the scripted slot). The closing team's own
    /// "would fire next pass" case is kept as the port's addition (`1a17d71d`): a
    /// volley must not be split by the turn boundary, so the close waits for every
    /// round of the closing team's own attack.
    pub(crate) fn task_events_pending(&self, team: TeamId) -> bool {
        for kind in UnitListKind::ALL {
            for id in self.unit_list(kind) {
                let Some(unit) = self.unit(*id) else { continue };

                // The closing team's own orders only (`owner decision 2026-12-04`:
                // a foreign team is frozen until its turn).
                if unit.team != team {
                    continue;
                }

                // `access.cpp:2273-2280` — the order/state pairs the oracle counts as
                // a pending task event.
                if matches!(
                    unit.orders,
                    UnitOrder::Fire
                        | UnitOrder::Explode
                        | UnitOrder::Activate
                        | UnitOrder::AwaitTapePositioning
                        | UnitOrder::AwaitDisableUnit
                        | UnitOrder::AwaitStealUnit
                        | UnitOrder::AwaitScaling
                ) || unit.state == UnitOrderState::Destroy
                    || (unit.has_move_order() && unit.state != UnitOrderState::ExecutingOrder)
                {
                    return true;
                }

                // A unit whose next order pass would fire again
                // (`UnitsManager_PursueEnemy`, `units_manager.cpp:3516`).
                if self.unit_attack_ready_to_fire(unit) {
                    return true;
                }

                // The port's builder route (`ORDER_BUILD` + a path,
                // `UnitInfo::route_pending`, `ORDER_STATE_IN_PROGRESS`): the closing
                // team's own walked route holds its close (the oracle lists no
                // `ORDER_BUILD` route clause).
                if unit.route_pending() {
                    return true;
                }
            }
        }

        // `access.cpp:2308-2313`: `UnitsManager_DelayedAttackTargets[team]` — the
        // closing team's scheduled reactions are still pending.
        if self
            .delayed_attack_targets
            .get(team.0 as usize)
            .is_some_and(|targets| !targets.is_empty())
        {
            return true;
        }

        // `UnitsManager_Units[team]` (`units_manager.cpp:3526`): the unit picked for
        // the delayed reaction has not been converted to `ORDER_FIRE` yet (a weapon
        // that just came into range, or a tick with `OrdersPending`). Waiting here
        // keeps the shot in the closing team's own turn.
        if !self.disable_fire && self.units_active[team.0 as usize].is_some() {
            return true;
        }

        false
    }
    /// The team whose orders the current tick may execute, or `None` when every
    /// team acts.
    ///
    /// * Turn Based — **local and network**: the closing team while its turn close
    ///   drains, otherwise the active team ([`Self::closing_turn`] /
    ///   [`Self::active_turn_team`]). A network round advances the active team
    ///   through [`Self::start_next_team`], so a peer's orders execute during that
    ///   peer's own turn only — the `GameManager_TeamTurnTurnBased` law of
    ///   `game_manager.cpp:458-482`.
    /// * every other mode (`SimultaneousMoves`, the real-time `Unknown` mode): all
    ///   teams act — the oracle processes every unit list and
    ///   `GameManager_IsActiveTurn` is true for all of them
    ///   (`game_manager.cpp:8296-8297`).
    pub(crate) fn order_pass_team(&self) -> Option<TeamId> {
        if self.play_mode != PlayMode::TurnBased {
            return None;
        }

        Some(
            self.closing_turn
                .as_ref()
                .map_or(self.active_turn_team, |closing| closing.team),
        )
    }
    /// Whether `unit`'s order pass is frozen this tick — the Turn Based law that only
    /// the acting team's orders execute (owner decision 2026-12-04).
    ///
    /// A foreign team's unit waits for its own turn. Two engine-driven combat states
    /// are **not** player orders and stay live: a reaction shot (`ORDER_FIRE`, issued
    /// by `UnitsManager_CheckReaction`/`CheckDelayedReactions`, `units_manager.cpp:4709`,
    /// `:4888`) and the death blast (`ORDER_EXPLODE`/`ORDER_STATE_DESTROY`,
    /// `UnitsManager_StartExplosion`). Without them a sentry could not answer a mover
    /// and a dying unit's animation would freeze on the map until its own turn.
    ///
    /// **Projectiles and their effects** (`MISSILE_UNIT`: the particle list) are the
    /// third such state: they are spawned by the engine (`combat::prepare_fire`,
    /// `unitinfo.cpp:4788-4803`), carry `ORDER_MOVE`, and must always fly — the oracle
    /// has no per-team freeze at all (`UnitsManager_ProcessOrders` walks every list,
    /// `units_manager.cpp:1860-1878`), so a fired projectile lands in the same turn,
    /// whoever's turn it is. Freezing one is not a cosmetic stall: its presence keeps
    /// the global particle gate of `UnitsManager_PursueEnemy`
    /// (`units_manager.cpp:3566-3569`, `unit_order.rs`'s `pursue_enemy`) closed for
    /// **every** attacker, including the closing team's own, while
    /// [`Self::task_events_pending`] waits for exactly that shot through
    /// [`Self::unit_attack_ready_to_fire`] — the turn close then never converges
    /// (owner's "on turn 24 the turns stopped passing"; `QA-SOAK-CLOSE-HANG`).
    pub(crate) fn order_pass_frozen(&self, unit: &UnitInfo) -> bool {
        let Some(acting) = self.order_pass_team() else {
            return false;
        };

        if unit.team == acting
            || unit.orders == UnitOrder::Fire
            || unit.orders == UnitOrder::Explode
            || unit.state == UnitOrderState::Destroy
        {
            return false;
        }

        unit.flags & unit_flags::MISSILE_UNIT == 0
    }
    /// `true` when the next order pass would turn `unit`'s attack order into a shot.
    ///
    /// The same conditions as the firing branch of `UnitsManager_PursueEnemy`
    /// (`units_manager.cpp:3516-3568`): the order is `ORDER_MOVE_TO_ATTACK` in
    /// `ORDER_STATE_EXECUTING_ORDER`, the target is alive and visible (an immobile
    /// target is pursued without visibility), the unit has rounds and ammo, and the
    /// attack position is inside `ATTRIB_RANGE`. A unit waiting on its delayed
    /// reaction (`MoveFinished`) is not counted: the reaction clears before the next
    /// turn, not inside this drain.
    ///
    /// "Immobile" is the **base** `ATTRIB_SPEED` (`GetBaseValues()->GetAttribute`,
    /// `units_manager.cpp:3530`) — the same test as [`super::unit_order`]'s
    /// `pursue_enemy`, not the current `speed` field, which drops to 0 once the unit
    /// has spent its movement budget this tick. Reading the current value here made a
    /// mobile enemy that left the radar look "pursued blind" and held the turn close
    /// waiting for a shot that `pursue_enemy` never fires (owner defect 2026-12-07 b/2).
    pub(crate) fn unit_attack_ready_to_fire(&self, unit: &UnitInfo) -> bool {
        if self.disable_fire
            || unit.hits == 0
            || unit.orders != UnitOrder::MoveToAttack
            || unit.state != UnitOrderState::ExecutingOrder
            || unit.shots == 0
            || unit.ammo == 0
            || unit.delayed_reaction != 0
        {
            return false;
        }

        let Some(enemy) = unit.enemy_unit.and_then(|enemy| self.unit(enemy)) else {
            return false;
        };

        if enemy.hits == 0
            || enemy.team == unit.team
            || enemy.orders == UnitOrder::Idle
            || (!enemy.is_visible_to_team(unit.team)
                && enemy
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_SPEED)
                    != 0)
        {
            return false;
        }

        let range = unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_RANGE);
        let position = crate::access::get_attack_position(self, unit, enemy);

        crate::access::is_within_attack_range(self, unit, position, range)
    }
    /// `GameManager_RefreshOrders` (`game_manager.cpp:838-891`), the economy part —
    /// run when a team **ends its turn**, before the `06` packet.
    ///
    /// C++ order (for every complex of the team):
    /// 1. `Access_UpdateResourcesTotal(complex)` — the complex stocks are recomputed
    ///    from its buildings: `Cargo_GetNetProduction + Cargo_GetInventory`
    ///    (`access.cpp:912`), i.e. **the mining of the turn is credited here**;
    /// 2. `GameManager_OptimizeProduction(team, complex, is_player, true)` — the
    ///    shortage is determined **after** the income and resolved by re-allocating
    ///    production / pausing constructions (`production_manager.cpp:830-901`).
    ///
    /// The port runs it in [`crate::events`]' `06` application, so every peer
    /// computes it deterministically at the same lockstep point.
    ///
    /// # The shortage gate (`check_production`)
    ///
    /// `check_production` is the oracle's second argument of
    /// `GameManager_RefreshOrders(team, check_production)`:
    ///
    /// ```cpp
    /// if (!GameManager_OptimizeProduction(team, it->Get(), is_player, true) && !check_production) {
    ///     return false;                       // the turn is NOT transferred
    /// }
    /// ```
    ///
    /// `true` — the close is forced: the turn passes even with a deficit (the turn
    /// timer's `GameManager_RequestMenuExit`, `game_manager.cpp:5393-5413`, and the
    /// AI `> 120` retry, `aiplayer.cpp:2845-2848`). `false` — an ordinary End Turn:
    /// the first complex with a negative balance stops the loop and the method
    /// returns `false`, so the caller must not close the turn.
    ///
    /// The deficit is judged on the credited stocks **before** the optimizer runs
    /// ([`Complex::has_deficit`]): an optimizer that clears the balance by itself
    /// still interrupts, exactly as in the oracle. The optimizer still runs for the
    /// failing complex, so its factories are stopped and its WARN
    /// ([`crate::power::IndustryOutcome::message`]) is composed; the message is
    /// appended to [`Self::push_industry_message`] for the top map line
    /// (`DrawResourceMessage`, `production_manager.cpp:792-804`).
    ///
    /// Returns `true` when the turn may be transferred.
    pub(crate) fn refresh_orders(&mut self, team: TeamId, check_production: bool) -> bool {
        if self.teams.get(team.0 as usize).is_none() {
            return true;
        }

        // Every team's turn close repairs construction residue: a builder re-tasked by
        // any driver (the reference AI included) leaves its tape behind when the next
        // order does not clear the site. The cleanup runs beyond the load path so no
        // empty frame survives the turn that abandoned it (owner repro 2026-12-19).
        crate::production::clear_orphaned_construction_sites(self, team);

        let complexes: Vec<crate::team::ComplexId> = self
            .team_units
            .get(team.0 as usize)
            .map(|units| {
                units
                    .complexes
                    .iter()
                    .map(|complex| complex.complex_id())
                    .collect()
            })
            .unwrap_or_default();

        // `Access_UpdateResourcesTotal(complex)` for each complex.
        self.update_complex_resources(team);

        let is_player = self
            .teams
            .get(team.0 as usize)
            .is_some_and(|info| info.team_type == TeamKind::Player);

        for complex in complexes {
            // `GameManager_OptimizeProduction`, the `mode` branch: the shortage is
            // decided **before** the optimizer touches the complex
            // (`game_manager.cpp:2558-2560`) — see [`crate::power::complex_has_deficit`]
            // for the balance the check reads.
            let shortage = crate::power::complex_has_deficit(self, team, complex);

            let outcome =
                crate::power::optimize_complex(self, team, complex, None, None, is_player);

            // `ComposeIndustryMessage`/`DrawResourceMessage`
            // (`production_manager.cpp:897-899`): the adjustments the optimizer made
            // are the notice over the map — "Adjustments made:\nMore X needed, Y
            // turned off."
            if let Some(message) = outcome.message.clone() {
                self.push_industry_message(message);
            }

            // `if (!GameManager_OptimizeProduction(...) && !check_production) return false;`
            // — the failing complex is still optimized (its factories stop), then the
            // close is refused; `Access_RenewAttackOrders`, `finished_turn` and the
            // packet 06 are all skipped, exactly as in the oracle.
            if shortage && !check_production {
                return false;
            }
        }

        // `Access_RenewAttackOrders` (`game_manager.cpp:865-866` after the complex
        // loop): a move/attack order that stopped in `EXECUTING_ORDER` while the unit
        // still has movement points is re-entered in `ORDER_STATE_INIT`, so the turn
        // close finishes the approach and the remaining rounds of the attack in the
        // team's **own** turn instead of leaving them to the next turn
        // (`access.cpp:1174-1193`). The drain of the close then walks the remaining
        // `speed`: without the renewal a route stopped at `speed == 0` was never
        // resumed (`process_order_move` handles `EXECUTING_ORDER` without a path
        // continuation), so an approach longer than one turn's movement stalled.
        self.renew_attack_orders(team);

        true
    }
    /// `Access_RenewAttackOrders` (`access.cpp:1174-1193`) - the end-of-turn renewal
    /// of a stopped move/attack order.
    ///
    /// Oracle:
    ///
    /// ```c
    /// if (unit->HasMoveOrder() && unit->GetOrderState() == ORDER_STATE_EXECUTING_ORDER) {
    ///     if (unit->team == team && unit->speed > 0 && unit->engine == 2)
    ///         UnitsManager_SetNewOrder(unit, unit->GetOrder(), ORDER_STATE_INIT);
    /// }
    /// ```
    ///
    /// A group member is handled through `Access_GroupAttackOrder(unit, 0)`
    /// (`access.cpp:1181-1183`, `:1218-1289`) for the group's first unit. The
    /// renewal is what keeps an attack volley and a multi-turn approach inside their
    /// own turn: the turn-close drain re-enters the order, the unit walks the rest of
    /// the approach and `UnitsManager_PursueEnemy` fires every remaining round at the
    /// target (`unit_attack_ready_to_fire` holds the close between the rounds).
    pub(crate) fn renew_attack_orders(&mut self, team: TeamId) {
        for kind in [UnitListKind::MobileLandSea, UnitListKind::MobileAir] {
            let ids = self.lists[kind.index()].clone();
            for id in ids {
                let Some(unit) = self.unit(id).cloned() else {
                    continue;
                };
                if unit.team != team {
                    continue;
                }

                // `(*it).GetFirstFromUnitList()`: the group's leader gets the group
                // order; the other members are expanded from it.
                if let Some(members) = self.group_members(id) {
                    if members.first() == Some(&id) {
                        crate::access::group_attack_order(self, id, false);
                    }
                    continue;
                }

                if unit.has_move_order()
                    && unit.state == UnitOrderState::ExecutingOrder
                    && unit.speed > 0
                    && unit.engine == 2
                {
                    let order = unit.orders;
                    self.set_order(id, order, UnitOrderState::Init);
                }
            }
        }
    }
    /// Full start of a team's turn — C++ `GameManager_ManageEconomy` followed by
    /// `GameManager_ProgressBuildState` (`game_manager.cpp:2058`, `:8183`).
    ///
    /// The order is the oracle's and it is what makes the resource timing correct:
    /// 1. `ManageEconomy` — `OptimizeComplexes` (income credits + shortage), then
    ///    `UpdateProductions` (`UnitInfo::UpdateProduction`: the mobile builder pays
    ///    raw material, the complex stock is distributed over the storages,
    ///    speed/shots are reset), then resupply and research progress;
    /// 2. `ProgressBuildState` — `ResearchMenu_NewTurn`, then `SpawnNewUnits`
    ///    (the factory pays from the **already credited and distributed** complex
    ///    material and advances/complete the construction), then the complexes are
    ///    recomputed and optimized once more.
    ///
    /// The previous port ran `progress_build_state` for every team at the round
    /// close — i.e. **before** the next `manage_economy` — so a factory was charged
    /// and judged shortage-stricken on the previous turn's storages, before this
    /// turn's mining income had been credited (manual defect "resources are not
    /// spent/credited at the end of the turn").
    pub(crate) fn start_team_turn(&mut self, team: TeamId) {
        self.manage_economy(team);

        // `ResearchMenu_NewTurn(team)` is the first step of `ProgressBuildState`.
        let research = self.advance_research(team);
        self.research_events.extend(research);

        let events = crate::production::progress_build_state(self, team);
        self.production_events.extend(events);
    }
}
