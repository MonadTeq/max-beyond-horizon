//! Unit access: slots, presentations, order data and map hashes.
//! Split from `game` under HR-2.2; behaviour-neutral.

use super::*;

impl GameState {
    // -----------------------------------------------------------------------
    // Unit access
    // -----------------------------------------------------------------------

    /// Slot lookup by id via the `UnitHash` bucket (`Hash_UnitHash[...]`).
    pub(crate) fn lookup(&self, id: UnitId) -> Option<usize> {
        let size = self.unit_hash.size();
        let bucket = self
            .unit_hash
            .bucket((u32::from(id.0) % u32::from(size)) as u16)?;
        bucket.iter().copied().find_map(|slot| {
            let unit = self.units.get(slot as usize)?.as_ref()?;
            (unit.id == id).then_some(slot as usize)
        })
    }
    /// A unit by id (`Hash_UnitHash[id]`; `None` — no unit).
    #[inline]
    pub fn unit(&self, id: UnitId) -> Option<&UnitInfo> {
        self.lookup(id)
            .and_then(|slot| self.units.get(slot).and_then(Option::as_ref))
    }
    /// Mutable unit by id.
    #[inline]
    pub(crate) fn unit_mut(&mut self, id: UnitId) -> Option<&mut UnitInfo> {
        let slot = self.lookup(id)?;
        self.units.get_mut(slot).and_then(Option::as_mut)
    }
    /// Unit presentation fields (`None` — no unit).
    ///
    /// Read only by `save.rs` (V70) and the `max_app` renderer; not part of the
    /// snapshot/CRC (F5.3/B).
    #[inline]
    pub fn presentation(&self, id: UnitId) -> Option<&UnitPresentation> {
        let slot = self.lookup(id)?;
        self.presentations.get(slot).and_then(Option::as_ref)
    }
    /// Mutable unit presentation.
    #[inline]
    pub(crate) fn presentation_mut(&mut self, id: UnitId) -> Option<&mut UnitPresentation> {
        let slot = self.lookup(id)?;
        self.presentations.get_mut(slot).and_then(Option::as_mut)
    }
    /// Writes the unit presentation (the slot must exist).
    pub(crate) fn write_presentation(&mut self, id: UnitId, presentation: UnitPresentation) {
        if let Some(slot) = self.lookup(id) {
            if let Some(entry) = self.presentations.get_mut(slot) {
                *entry = Some(presentation);
            }
        }
    }
    /// Whether a unit with this id exists.
    #[inline]
    pub fn has_unit(&self, id: UnitId) -> bool {
        self.lookup(id).is_some()
    }
    /// Number of live units.
    pub fn unit_count(&self) -> usize {
        self.units.iter().filter(|slot| slot.is_some()).count()
    }
    /// The unit's order data.
    pub fn order_data(&self, id: UnitId) -> OrderData {
        self.lookup(id)
            .and_then(|slot| self.order_data.get(slot).copied())
            .unwrap_or_default()
    }
    /// Order-data write.
    pub(crate) fn set_order_data(&mut self, id: UnitId, data: OrderData) {
        if let Some(slot) = self.lookup(id) {
            if let Some(entry) = self.order_data.get_mut(slot) {
                *entry = data;
            }
        }
    }
    /// Writes the modified unit copy back (see `unit_order`).
    ///
    /// If the cell changed, `Hash_MapHash` is updated — the analog of
    /// `Hash_MapHash.Remove/Add` in `UnitInfo::Move`/`UpdateGridPosition`.
    pub(crate) fn write_unit(&mut self, id: UnitId, unit: UnitInfo) {
        // The presentation table is parallel to the `units` slots (F5.3/B): when
        // a slot is added outside spawn, we align the length and provide a default.
        if self.presentations.len() < self.units.len() {
            self.presentations.resize(self.units.len(), None);
        }
        if let Some(slot) = self.lookup(id) {
            if self.presentations.get(slot).is_some_and(Option::is_none) {
                self.presentations[slot] = Some(UnitPresentation::new());
            }
            let previous = self
                .units
                .get(slot)
                .and_then(|entry| entry.as_ref())
                .cloned();

            if let Some(previous) = &previous {
                if previous.grid != unit.grid {
                    self.map_hash.remove(
                        id,
                        previous.grid.x as u16,
                        previous.grid.y as u16,
                        previous.footprint(),
                    );
                    self.map_hash.add(
                        id,
                        unit.grid.x as u16,
                        unit.grid.y as u16,
                        unit.footprint(),
                        false,
                    );

                    // `Access_UpdateMapStatus` — scan coverage
                    // moves together with the unit (P6).
                    self.update_map_status_unit(previous, false);
                }
            }

            if let Some(entry) = self.units.get_mut(slot) {
                *entry = Some(unit.clone());
            }

            if let Some(previous) = &previous {
                if previous.grid != unit.grid {
                    self.update_map_status(id, true);

                    // The reaction check from the enemy side (see
                    // [`Self::check_movement_interception`]): a unit entering an
                    // enemy's weapon range while that enemy sees it is stopped.
                    self.check_movement_interception(id);
                }
            }
        }
    }
    /// A moving unit enters an enemy's weapon range while it is visible to that
    /// enemy: the movement is interrupted (the intercept).
    ///
    /// `UnitsManager_CheckReaction` (`units_manager.cpp:4709`) accepts exactly this
    /// situation — `shots > 0`, no delayed reaction, `Access_IsWithinAttackRange`,
    /// `Access_IsValidAttackTarget`, `UnitsManager_ShouldAttack` — but the oracle's
    /// own halt (`Access_UpdateMapStatus`, `access.cpp:827-868`) only fires when the
    /// mover *reveals* an enemy it is worth stopping for. A unit walking into a
    /// turret that the player has already scouted therefore kept its route and was
    /// shot at the destination ("the unit reaches the destination and explodes on
    /// the final point, ignoring the attack" — manual run).
    ///
    /// The port evaluates the same reaction check while the mover changes cells and
    /// queues `UnitEventEmergencyStop`; the stop goes through the oracle path
    /// (`BlockedOnPathRequest(true)` → delayed reaction list), so the enemy opens
    /// fire at the halt cell on the next order pass.
    ///
    /// Gated by the `enemy_halt` preference (the setting that enables movement
    /// halts) and by `disable_fire` (no reaction fire at all). Missiles are
    /// projectiles, not units — their route is never interrupted.
    pub(crate) fn check_movement_interception(&mut self, id: UnitId) {
        if self.disable_fire || !self.enemy_halt {
            return;
        }

        let Some(mover) = self.unit(id).cloned() else {
            return;
        };

        if mover.hits == 0
            || mover.flags & unit_flags::MISSILE_UNIT != 0
            || !mover.has_move_order()
            || !matches!(
                mover.state,
                UnitOrderState::InProgress | UnitOrderState::InTransition
            )
        {
            return;
        }

        // One stop per unit and pass: `UnitEvent_UnitEvents` is drained by
        // `UnitsManager_ProcessOrders`, so a duplicated event would stop the same
        // unit twice.
        if self.unit_events.iter().any(|event| event.unit() == id) {
            return;
        }

        for kind in [
            UnitListKind::MobileLandSea,
            UnitListKind::MobileAir,
            UnitListKind::Stationary,
        ] {
            for enemy_id in self.unit_list(kind) {
                let Some(enemy) = self.unit(*enemy_id) else {
                    continue;
                };

                if enemy.team == mover.team
                    || enemy.hits == 0
                    || enemy.shots == 0
                    || enemy.delayed_reaction != 0
                {
                    continue;
                }

                if !mover.is_visible_to_team(enemy.team)
                    || !crate::access::is_within_attack_range(
                        self,
                        enemy,
                        mover.grid,
                        enemy.base_values.get_attribute(ATTRIB_RANGE),
                    )
                    || !crate::access::is_valid_attack_target(self, enemy, &mover)
                    || !crate::combat::should_attack(self, enemy, &mover)
                {
                    continue;
                }

                self.unit_events
                    .push(crate::events::UnitEvent::EmergencyStop { unit: id });
                return;
            }
        }
    }
    /// `Hash_MapHash[Point]` — the cell's units in insertion order.
    #[inline]
    pub fn units_at(&self, grid: Point) -> &[UnitId] {
        self.units_at_opt(grid).map(Vec::as_slice).unwrap_or(&[])
    }
    /// `Hash_MapHash[Point]`: `None` if the cell is empty or off the map.
    #[inline]
    pub fn units_at_opt(&self, grid: Point) -> Option<&Vec<UnitId>> {
        if grid.x < 0
            || grid.y < 0
            || grid.x >= crate::geo::MAP_WIDTH
            || grid.y >= crate::geo::MAP_HEIGHT
        {
            return None;
        }
        self.map_hash.get(grid.x as u16, grid.y as u16)
    }
    /// `Hash_MapHash.Add` for external modules (`MoveInTransitUnitInMapHash`).
    /// The footprint is computed from flags (the C++ layout API takes flags).
    pub fn map_hash_add(&mut self, id: UnitId, grid: Point, flags: u32) {
        if grid.x >= 0 && grid.y >= 0 {
            self.map_hash.add(
                id,
                grid.x as u16,
                grid.y as u16,
                Footprint::from_flags(flags),
                false,
            );
        }
    }
    /// `Hash_MapHash.Remove` for external modules.
    pub fn map_hash_remove(&mut self, id: UnitId, grid: Point, flags: u32) {
        if grid.x >= 0 && grid.y >= 0 {
            self.map_hash.remove(
                id,
                grid.x as u16,
                grid.y as u16,
                Footprint::from_flags(flags),
            );
        }
    }
    /// `ResourceManager_GetPathsManager().RemoveRequest(unit)`.
    pub fn remove_path_request(&mut self, id: UnitId) {
        self.path_requests.retain(|request| request.unit != id);
    }
}
