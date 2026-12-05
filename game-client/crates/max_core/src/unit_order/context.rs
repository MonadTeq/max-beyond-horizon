//! Order processing context shared by the processors.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Order processing context
// ---------------------------------------------------------------------------

/// Working copy of the unit and game state access during order processing.
pub struct OrderContext<'a> {
    /// The game (for inter-unit effects).
    pub(crate) world: &'a mut GameState,
    /// Id of the unit being processed.
    pub id: UnitId,
    /// Working copy of the unit.
    pub unit: UnitInfo,
    /// Order data (`move_to`/`fire_on`).
    pub data: OrderData,
}

impl<'a> OrderContext<'a> {
    /// `UnitsManager_SetNewOrderInt` for the current unit.
    pub fn set_new_order(&mut self, order: UnitOrder, state: UnitOrderState) -> bool {
        let delete_path = set_new_order_int(&mut self.unit, order, state);

        if delete_path {
            self.world.remove_path_request(self.id);
        }

        delete_path
    }
    /// Writes the working copy to the state without finishing the context (needed before
    /// calls to combat functions that work with `GameState`).
    pub fn sync_to_world(&mut self) {
        if self.world.has_unit(self.id) {
            self.world.write_unit(self.id, self.unit.clone());
            self.world.set_order_data(self.id, self.data);
        }
    }
    /// Re-reads the working copy from the state (after combat functions).
    pub fn sync_from_world(&mut self) {
        if let Some(unit) = self.world.unit(self.id) {
            self.unit = unit.clone();
        }
        self.data = self.world.order_data(self.id);
    }
    /// `UnitsManager_ScaleUnit` for the current unit.
    pub fn scale(&mut self, state: UnitOrderState) -> bool {
        self.set_new_order(UnitOrder::AwaitScaling, state)
    }
    /// `UnitInfo::Land` (`unitinfo.cpp:3829`) including the presentation part.
    ///
    /// C++ `Land()` shifts `shadow_offset` by `+8` on every animation step
    /// (`unitinfo.cpp:3848-3849`) and on the final step clears `HOVERING` and calls
    /// `Redraw()` (`:1452-1459`), which sets the offset from the flag — `(-64, -64)`
    /// for a hovering aircraft, `(0, 0)` otherwise. The offset lives in
    /// [`max_types::unit::UnitPresentation`] (the C++ `UnitInfo` field, V70), so the
    /// update goes through the presentation table, not [`UnitInfo`].
    pub(crate) fn land(&mut self) -> bool {
        let result = land(&mut self.unit);
        let flags = self.unit.flags;

        if let Some(presentation) = self.world.presentation_mut(self.id) {
            if result {
                // `Redraw()` on the final step.
                presentation.shadow_offset = air_shadow_offset(flags);
            } else {
                presentation.shadow_offset.x += 8;
                presentation.shadow_offset.y += 8;
            }
        }

        result
    }
    /// `UnitInfo::Take` (`unitinfo.cpp:3862`) including the presentation part.
    ///
    /// C++ `Take()` shifts `shadow_offset` by `-16` per animation step
    /// (`unitinfo.cpp:3879-3880`): four steps accumulate `-64`, the final step only
    /// sets `HOVERING` (no `Redraw`), which is exactly the `Redraw()` value of a
    /// hovering aircraft.
    pub(crate) fn take(&mut self) -> bool {
        let result = take(&mut self.unit);

        if !result {
            if let Some(presentation) = self.world.presentation_mut(self.id) {
                presentation.shadow_offset.x -= 16;
                presentation.shadow_offset.y -= 16;
            }
        }

        result
    }
    /// `RestoreOrders` of the current unit.
    pub fn restore_orders(&mut self) {
        restore_orders(&mut self.unit);
    }
    /// `BlockedOnPathRequest` of the current unit (+ delayed reaction).
    pub fn blocked_on_path_request(&mut self, mode: bool) {
        self.world.remove_path_request(self.id);
        blocked_on_path_request(&mut self.unit, mode, self.world.disable_fire);
        self.world.add_to_delayed_reaction_list(self.id);
    }
    /// `MoveFinished` of the current unit (+ delayed reaction and target evaluation).
    pub fn move_finished(&mut self, mode: bool) {
        move_finished(&mut self.unit, mode, self.world.disable_fire);

        // `Ai_CheckMines(this)` (`ai.cpp:365`) — the minelayer reports to teams.
        if matches!(
            self.unit.unit_type,
            UnitType::MineLayer | UnitType::SeaMineLayer
        ) {
            crate::ai::ai_check_mines(self.world, self.id);
        }

        if mode && !self.world.disable_fire {
            self.unit.delayed_reaction = 1;
            self.world.add_to_delayed_reaction_list(self.id);

            if self.unit.ammo > 0 {
                // `Ai_EvaluateAttackTargets` (`ai.cpp:361`).
                self.world.ai_evaluate_attack_targets(self.id);
            }
        }
    }
    /// `UnitsManager_EndAttack` for the current unit.
    pub fn end_attack(&mut self) {
        self.world.end_attack(self.id);
        self.unit.live_attack = 0;
    }
    /// `UnitsManager_PinAttackTargets` for the current unit.
    pub fn pin_attack_targets(&mut self) {
        self.sync_to_world();
        self.world.pin_attack_targets(self.id);
        self.unit.live_attack = self
            .world
            .unit(self.id)
            .map(|unit| unit.live_attack)
            .unwrap_or(0);
    }
    /// Copy of another unit (`Hash_UnitHash[id]`).
    pub fn other(&self, id: UnitId) -> Option<UnitInfo> {
        self.world.unit(id).cloned()
    }
    /// Parent of the current unit.
    pub fn parent(&self) -> Option<UnitInfo> {
        self.unit.parent_unit.and_then(|id| self.other(id))
    }
    /// `UnitsManager_ScaleUnit` of another unit.
    pub fn scale_other(&mut self, id: UnitId, state: UnitOrderState) {
        self.world.scale_unit(id, state);
    }
    /// Writes the working copy back into the game.
    pub fn commit(self) {
        if self.world.has_unit(self.id) {
            self.world.write_unit(self.id, self.unit);
            self.world.set_order_data(self.id, self.data);
        }
    }
}
