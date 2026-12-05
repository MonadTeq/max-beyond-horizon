//! Unit selection: follow, auto-select and the valid-next-unit search.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// A port of `UnitInfo::FollowUnit` (`unitinfo.cpp:3597`).
    ///
    /// With `follow_unit` the camera centers on the selected unit as soon as it
    /// leaves the map window. The visibility conditions — literally C++:
    /// turn-based, or the unit's team turn, or it has already finished the turn; the unit
    /// is visible to the local team.
    ///
    /// Returns `true` if the camera moved.
    pub fn follow_selected_unit(&mut self) -> bool {
        if !self.preferences.follow_unit {
            return false;
        }

        let Some(id) = self.hud.selected else {
            return false;
        };
        let player = self.state_ref().player_team();
        let Some(unit) = self.state_ref().unit(id) else {
            return false;
        };

        if !unit.is_visible_to_team(player) {
            return false;
        }

        let finished_turn = self.state_ref().teams()[player.0 as usize].finished_turn;
        let allowed = self.state_ref().play_mode() == max_core::enums::PlayMode::TurnBased
            || unit.team == player
            || finished_turn;

        if !allowed {
            return false;
        }

        let grid = unit.grid;

        if self.map_viewport().is_tile_visible(grid.x, grid.y) {
            return false;
        }

        self.viewport.center_on_grid(grid.x, grid.y);
        // `UnitInfo::FollowUnit` (`unitinfo.cpp:3602`) goes through
        // `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, …)`, which closes the
        // command popup (`game_manager.cpp:1769`).
        self.deinit_popup_buttons();

        true
    }
    /// Snapshot of the selected unit's order before the tick — to distinguish
    /// "the order has just completed" from "the unit stands and waits".
    pub(crate) fn selected_order_snapshot(&self) -> Option<OrderSnapshot> {
        let id = self.hud.selected?;
        let unit = self.state_ref().unit(id)?;

        Some(OrderSnapshot {
            id,
            orders: unit.orders,
            state: unit.state,
            has_path: unit.path.is_some(),
            speed: unit.speed,
        })
    }
    /// Reacts to the completion of the selected unit's order, like
    /// `UnitsManager_PerformAction`/`UnitInfo::MoveFinished`
    /// (`unitinfo.cpp:3654` → `GameManager_AutoSelectNext`, `game_manager.cpp:1779`).
    ///
    /// * the move order (`ORDER_MOVE`/`MOVE_TO_UNIT`/`MOVE_TO_ATTACK`) was in
    ///   progress and completed (`AWAIT` without a path) or the unit was destroyed;
    /// * if `auto_select` is off or the unit is still "interactive"
    ///   (`GameManager_IsInteractable`) — the selection remains;
    /// * otherwise the next unit of the team is selected (`GameManager_SelectNextUnit`).
    pub fn auto_select_after_tick(&mut self, before: Option<OrderSnapshot>) {
        if !self.preferences.auto_select {
            return;
        }

        let Some(before) = before else {
            return;
        };

        // The player managed to select another unit — do not override it.
        if self.hud.selected != Some(before.id) {
            return;
        }

        let moved_order = matches!(
            before.orders,
            UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack
        );

        if !moved_order {
            return;
        }

        let was_moving = before.has_path
            || matches!(
                before.state,
                UnitOrderState::InProgress
                    | UnitOrderState::InTransition
                    | UnitOrderState::Init
                    | UnitOrderState::MoveInit
                    | UnitOrderState::IssuingPath
                    | UnitOrderState::ExecutingOrder
            );

        if !was_moving {
            return;
        }

        let finished = match self.state_ref().unit(before.id) {
            // The unit was destroyed on this tick (`CheckIfDestroyed` in C++ calls
            // `GameManager_AutoSelectNext` for the selected one).
            None => true,
            Some(unit) => {
                unit.hits == 0
                    || (matches!(unit.orders, UnitOrder::Await | UnitOrder::Idle)
                        && unit.path.is_none())
            }
        };

        if !finished {
            return;
        }

        if let Some(unit) = self.state_ref().unit(before.id) {
            if unit.hits > 0 && self.is_interactable(unit) {
                return;
            }
        }

        self.select_next_unit();
    }
    /// After `BuildMenu` (`UnitsManager_Popup_OnClick_Build` →
    /// `GameManager_AutoSelectNext`) — auto-select the next unit if
    /// the current one is no longer interactive.
    pub fn auto_select_after_order(&mut self) {
        if !self.preferences.auto_select {
            return;
        }

        let Some(id) = self.hud.selected else {
            return;
        };

        if let Some(unit) = self.state_ref().unit(id) {
            if unit.hits > 0 && self.is_interactable(unit) {
                return;
            }
        }

        self.select_next_unit();
    }
    /// `GameManager_IsInteractable` (`game_manager.cpp:3230`): the unit can still
    /// act, so auto-selection does not skip it.
    ///
    /// An exact port of `Access_FindReachableSpot` is absent in max_core; "there is
    /// something to shoot at" is estimated as `shots > 0` and an enemy within `RANGE`
    /// (the squared distance, as in [`max_core::access::is_within_attack_range`]).
    pub(crate) fn is_interactable(&self, unit: &max_core::unit::UnitInfo) -> bool {
        if matches!(
            unit.orders,
            UnitOrder::Sentry
                | UnitOrder::Idle
                | UnitOrder::Disable
                | UnitOrder::Explode
                | UnitOrder::AwaitScaling
        ) || matches!(
            unit.state,
            UnitOrderState::Destroy | UnitOrderState::ReadyToExecuteOrder
        ) {
            return false;
        }

        if matches!(unit.orders, UnitOrder::Build | UnitOrder::Clear) {
            return unit.state == UnitOrderState::SelectSite;
        }

        if unit.speed > 0 {
            return true;
        }

        if unit.shots > 0 {
            let range = unit
                .base_values
                .get_attribute(max_core::unit_values::ATTRIB_RANGE);
            let squared = range * range;

            for id in self.state_ref().unit_ids_in_order() {
                let Some(enemy) = self.state_ref().unit(id) else {
                    continue;
                };

                if enemy.team == unit.team
                    || enemy.hits == 0
                    || !enemy.is_visible_to_team(unit.team)
                {
                    continue;
                }

                if max_core::access::squared_distance(unit.grid, enemy.grid) <= squared {
                    return true;
                }
            }
        }

        false
    }
    /// `GameManager_SelectNextUnit(1)` (`game_manager.cpp:1544`): the next
    /// valid team unit in `Access_UnitsLists` order, wrapping to
    /// the start; the camera centers if it is outside the window.
    pub fn select_next_unit(&mut self) -> Option<UnitId> {
        let player = self.state_ref().player_team();
        let current = self.hud.selected;
        let next = self.next_valid_unit(player, current)?;

        self.close_unit_menu();
        self.select_unit(Some(next));

        let grid = self.state_ref().unit(next).map(|unit| unit.grid);

        if let Some(grid) = grid {
            if !self.map_viewport().is_tile_visible(grid.x, grid.y) {
                self.viewport.center_on_grid(grid.x, grid.y);
            }
        }

        Some(next)
    }
    /// `Access_SeekNextUnit(team, unit, +1)` over the five lists in
    /// `Access_UnitsLists` (mobile land/sea → air → stationary → ground cover →
    /// order), then `GameManager_GetFirstRelevantUnit`.
    pub(crate) fn next_valid_unit(&self, team: TeamId, current: Option<UnitId>) -> Option<UnitId> {
        const ORDER_: [max_core::unit::UnitListKind; 5] = [
            max_core::unit::UnitListKind::MobileLandSea,
            max_core::unit::UnitListKind::MobileAir,
            max_core::unit::UnitListKind::Stationary,
            max_core::unit::UnitListKind::GroundCover,
            max_core::unit::UnitListKind::Particle,
        ];

        // Flat traversal order + the position of the current unit in it.
        let mut flat: Vec<UnitId> = Vec::new();

        for kind in ORDER_ {
            flat.extend_from_slice(self.state_ref().unit_list(kind));
        }

        let start = current
            .and_then(|id| flat.iter().position(|candidate| *candidate == id))
            .map(|index| index + 1)
            .unwrap_or(0);

        for step in 0..flat.len() {
            let id = flat[(start + step) % flat.len()];
            let Some(unit) = self.state_ref().unit(id) else {
                continue;
            };

            // C++ `Access_SeekNextUnit` does not return the current unit itself.
            if Some(id) == current {
                continue;
            }

            if unit.team == team && Self::is_valid_next_unit(unit) {
                return Some(id);
            }
        }

        // `GameManager_GetFirstRelevantUnit`: a mine, otherwise the first active unit.
        for kind in ORDER_ {
            for id in self.state_ref().unit_list(kind) {
                let Some(unit) = self.state_ref().unit(*id) else {
                    continue;
                };

                if unit.team == team && unit.hits > 0 && unit.unit_type == UnitType::MiningStation {
                    return Some(*id);
                }
            }
        }

        for kind in ORDER_ {
            for id in self.state_ref().unit_list(kind) {
                let Some(unit) = self.state_ref().unit(*id) else {
                    continue;
                };

                if unit.team == team && unit.hits > 0 && Self::is_valid_next_unit(unit) {
                    return Some(*id);
                }
            }
        }

        None
    }
    /// `Access_IsValidNextUnit` (`access.cpp:1377`).
    pub(crate) fn is_valid_next_unit(unit: &max_core::unit::UnitInfo) -> bool {
        if matches!(
            unit.orders,
            UnitOrder::Sentry | UnitOrder::Idle | UnitOrder::Disable | UnitOrder::Explode
        ) || matches!(
            unit.state,
            UnitOrderState::Destroy | UnitOrderState::ReadyToExecuteOrder
        ) || (unit.orders == UnitOrder::Build && unit.state != UnitOrderState::UnitReady)
        {
            return false;
        }

        if unit.speed > 0 || unit.shots > 0 || unit.storage != 0 {
            return true;
        }

        unit.orders != UnitOrder::Await
    }
}
