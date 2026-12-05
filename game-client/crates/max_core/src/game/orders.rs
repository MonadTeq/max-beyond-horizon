//! Order assignment, attacks and the order pass.
//! Split from `game` under HR-2.2; behaviour-neutral.

use super::*;

impl GameState {
    // -----------------------------------------------------------------------
    // Orders: inter-unit operations (C++ `UnitsManager_SetNewOrderInt` etc.)
    // -----------------------------------------------------------------------

    /// `UnitsManager_SetNewOrderInt` for an arbitrary unit
    /// (`units_manager.cpp:1945`); returns `true` if a path request was removed.
    ///
    /// A new order does **not** cancel construction: in C++ the builder cannot be moved
    /// by a click from an unfinished site (`CURSOR_UNIT_NO_GO`,
    /// `game_manager.cpp:5927-5931`), and cancellation goes only through an explicit `stop`
    /// (`ORDER_BUILD`/`BUILD_CANCEL` → `UnitInfo::CancelBuilding`).
    pub(crate) fn set_order(
        &mut self,
        id: UnitId,
        order: UnitOrder,
        state: UnitOrderState,
    ) -> bool {
        let Some(mut unit) = self.unit(id).cloned() else {
            return false;
        };
        // `UnitsManager_NewOrderWhileScaling` (`units_manager.cpp:2529`): if
        // the order changes during `EXPAND`, C++ immediately calls
        // `UnitsManager_UpdateConnectors`, without waiting for the animation to end.
        let connectors_due =
            unit.orders == UnitOrder::AwaitScaling && unit.state == UnitOrderState::Expand;
        let delete_path = unit_order::set_new_order_int(&mut unit, order, state);
        if delete_path {
            self.remove_path_request(id);
        }
        self.write_unit(id, unit);
        if connectors_due {
            crate::complex::update_connectors(self, id);
        }
        delete_path
    }
    /// `UnitsManager_ScaleUnit` (`units_manager.cpp:1847`).
    pub fn scale_unit(&mut self, id: UnitId, state: UnitOrderState) -> bool {
        let Some(mut unit) = self.unit(id).cloned() else {
            return false;
        };
        let result = unit_order::scale_unit(&mut unit, state);
        self.write_unit(id, unit);
        result
    }
    /// `UnitsManager_EndAttack` (`units_manager.cpp:2568`).
    pub fn end_attack(&mut self, id: UnitId) {
        let Some(unit) = self.unit(id) else {
            return;
        };
        let attack = unit.live_attack;
        if attack == 0 {
            return;
        }
        if let Some(position) = self
            .live_attacks
            .iter()
            .position(|entry| entry.id == attack)
        {
            let targets = self.live_attacks.remove(position).targets;
            for target in targets {
                if let Some(target_unit) = self.unit_mut(target) {
                    // C++ `--pin_count` without saturation; a possible "minus" is
                    // the exact oracle behavior (DESIGN §6.3).
                    target_unit.pin_count = target_unit.pin_count.wrapping_sub(1);
                }
            }
        }
        if let Some(unit) = self.unit_mut(id) {
            unit.live_attack = 0;
        }
    }
    /// `UnitsManager_PinAttackTargets` (`units_manager.cpp:2542`).
    ///
    /// Target pinning — `Access_GetAreaAttackTargets` for an area attack,
    /// otherwise `Access_GetAttackTarget` by `fire_on`. Each target gets
    /// `pin_count += 1`; it cannot leave the cell/map until `EndAttack`.
    pub fn pin_attack_targets(&mut self, id: UnitId) {
        self.end_attack(id);
        self.live_attack_counter = self.live_attack_counter.wrapping_add(1);
        let attack = self.live_attack_counter;
        if let Some(unit) = self.unit_mut(id) {
            unit.live_attack = attack;
        }

        let Some(unit) = self.unit(id).cloned() else {
            return;
        };
        let fire_on = self.order_data(id).fire_on;
        let targets = if unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_ATTACK_RADIUS)
            != 0
        {
            let targets: Vec<UnitId> = crate::combat::get_area_attack_targets(self, &unit, fire_on)
                .into_iter()
                .map(|(target, _)| target)
                .collect();
            targets
        } else {
            crate::access::get_attack_target(self, &unit, fire_on, false)
                .into_iter()
                .collect()
        };

        for target in &targets {
            if let Some(target_unit) = self.unit_mut(*target) {
                target_unit.pin_count = target_unit.pin_count.wrapping_add(1);
            }
        }

        self.live_attacks.push(LiveAttack {
            id: attack,
            targets,
        });
    }
    /// `UnitsManager_AddToDelayedReactionList` (`units_manager.cpp:3435`).
    pub fn add_to_delayed_reaction_list(&mut self, id: UnitId) {
        // The `disable_fire` setting disables reaction fire entirely.
        if self.disable_fire {
            return;
        }

        let Some(unit) = self.unit(id) else {
            return;
        };
        let team = unit.team;
        if let Some(targets) = self.delayed_attack_targets.get_mut(team.0 as usize) {
            if !targets.contains(&id) {
                targets.push(id);
            }
        }
        self.delayed_reactions_pending = true;
    }
    /// `UnitsManager_ClearDelayedReactions` (`units_manager.cpp:3456`) —
    /// flag reset, `delayed_reaction` of live units and all target lists.
    pub fn clear_delayed_reactions(&mut self) {
        self.delayed_reactions_pending = false;

        for kind in [
            UnitListKind::MobileLandSea,
            UnitListKind::MobileAir,
            UnitListKind::Stationary,
        ] {
            let ids = self.lists[kind.index()].clone();
            for id in ids {
                let Some(unit) = self.unit(id) else { continue };
                if unit.delayed_reaction != 0 && unit.hits > 0 {
                    let mut unit = unit.clone();
                    unit.delayed_reaction = 0;
                    self.write_unit(id, unit);
                }
            }
        }

        for targets in &mut self.delayed_attack_targets {
            targets.clear();
        }
    }
    // -----------------------------------------------------------------------
    // Walk over the five lists (DESIGN §5.2, `units_manager.cpp:1860`)
    // -----------------------------------------------------------------------

    /// `UnitsManager_ProcessOrders` (`units_manager.cpp:1860`) — one pass over
    /// the five lists in fixed order.
    pub(crate) fn process_orders(&mut self) {
        tracy_zone!("process_orders");

        self.bob_effect_quota = 5;

        // `Ai_ClearTasksPendingFlags` (`ai.cpp:273`).
        crate::ai::ai_clear_tasks_pending_flags(self);

        // `for team: UnitsManager_Units[team] = nullptr`.
        self.units_active = [None; TEAM_SLOTS];

        self.orders_pending = false;
        self.combat_effects_active = false;

        for kind in UnitListKind::ALL {
            self.process_unit_orders(kind);
        }

        // In C++ this is `Remote_ProcessNetPackets()`; in max_core the command queue
        // is applied at the start of the tick (see `tick`), hence pass.

        if !self.orders_pending {
            self.process_pending_attacks();
        }

        // `UnitsManager_PendingAirGroupLeader` → `Access_ProcessNewGroupOrder`:
        // the leader stays in the field until the group path is allowed (C++).
        if let Some(leader) = self.pending_air_group_leader {
            if crate::access::process_new_group_order(self, leader) {
                self.pending_air_group_leader = None;
            }
        }

        // `UnitEvent_UnitEvents`: Process() each, then Clear().
        let events = std::mem::take(&mut self.unit_events);
        for event in &events {
            crate::events::process_unit_event(self, event);
        }
        self.unit_events.clear();

        self.reset_bob_state = self.bob_effect_quota > 0;
    }
    /// `UnitsManager_ProcessUnitOrders` — a walk over one list.
    ///
    /// C++ iterates `SmartList` from `Begin()` to a fixed `End()`;
    /// here — a snapshot of the list ids at the start of the walk. Units removed during
    /// the walk are skipped (as in C++: the `SmartList` iterator after
    /// `Remove` of the current node is not continued), ones added to the start/end
    /// of the list are not visited in this pass.
    ///
    /// In Turn Based a foreign team's unit is **frozen** ([`Self::order_pass_frozen`]):
    /// its orders wait for its own turn. The engine-driven combat states (a reaction
    /// shot, a death blast) are the only foreign work executed here.
    pub fn process_unit_orders(&mut self, kind: UnitListKind) {
        let ids = self.lists[kind.index()].clone();
        for id in ids {
            let Some(unit) = self.unit(id) else { continue };
            if self.order_pass_frozen(unit) {
                continue;
            }
            unit_order::process_order(self, id);
        }
    }
    /// The head of `UnitsManager_PendingAttacks` (`units_manager.cpp:1884-1930`).
    pub(crate) fn process_pending_attacks(&mut self) {
        if self.pending_attacks.is_empty() {
            // `UnitsManager_AssessAttacks()` — checking delayed reactions.
            crate::combat::assess_attacks(self);
            return;
        }

        let id = self.pending_attacks[0];
        let Some(unit) = self.unit(id).cloned() else {
            self.pending_attacks.remove(0);
            return;
        };

        if unit.hits == 0 || unit.state == UnitOrderState::Destroy {
            // The attacker dies — `DestroyUnit` ends its attack.
            self.pending_attacks.remove(0);
        } else if unit.orders != UnitOrder::Fire {
            // The hit animation only pauses fire; any other
            // order cancels the attack.
            if unit.orders != UnitOrder::Explode || unit.prior_orders != UnitOrder::Fire {
                self.end_attack(id);
                self.pending_attacks.remove(0);
            }
        } else if unit.shots > 0 {
            if let Some(unit) = self.unit_mut(id) {
                unit.state = UnitOrderState::AttackBeginning;
            }
            self.pending_attacks.remove(0);
        } else {
            self.end_attack(id);
            let mut unit = unit;
            unit_order::restore_orders(&mut unit);
            if unit.orders == UnitOrder::Fire {
                // Failure: the deferred order was fire.
                unit.orders = UnitOrder::Await;
                unit.state = UnitOrderState::ExecutingOrder;
            }
            self.write_unit(id, unit);
            self.pending_attacks.remove(0);
        }
    }
}
