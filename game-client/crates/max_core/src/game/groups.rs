//! Unit group lists and the five unit lists of the oracle.
//! Split from `game` under HR-2.2; behaviour-neutral.

use super::*;

/// `UnitInfo::GetDrawLayer` (`unitinfo.cpp:1191-1228`) — the fixed ground-cover
/// draw layer of a unit type: torpedoes 1, water platform 2, road/bridge/waldo/
/// slab 3, rubble 4, mines 5, and everything else 6.
pub fn ground_draw_layer(unit_type: UnitType) -> i32 {
    use UnitType::*;

    match unit_type {
        Torpedo | TorpedoBubble => 1,
        WaterPlatform => 2,
        Road | Bridge | DeadWaldo | LargeSlab | SmallSlab => 3,
        SmallRubble | LargeRubble => 4,
        LandMine | SeaMine => 5,
        _ => 6,
    }
}

impl GameState {
    // -----------------------------------------------------------------------
    // Group lists (`UnitInfoGroup`)
    // -----------------------------------------------------------------------

    /// The unit's group list (`UnitInfo::GetUnitList`).
    pub fn group_members(&self, id: UnitId) -> Option<Vec<UnitId>> {
        let slot = self.lookup(id)?;
        let group = self.unit_group.get(slot).copied().flatten()?;
        self.groups.get(group as usize)?.clone()
    }
    /// The head of the unit's group (`UnitInfo::GetFirstFromUnitList`,
    /// `unitinfo.cpp:603`) — the group leader: the renderer draws the full selector
    /// on it and the yellow member frames on the rest (`drawmap.cpp:802-833`).
    pub fn group_leader(&self, id: UnitId) -> Option<UnitId> {
        self.group_members(id)?.first().copied()
    }
    /// Number of units in the unit's group (`SmartList::GetCount`); `0` — no group.
    pub fn group_member_count(&self, id: UnitId) -> usize {
        self.group_members(id).map_or(0, |members| members.len())
    }
    /// Takes the leader a just applied group-selection command focused — the HUD
    /// report of `Access_MultiSelect` → `GameManager_MenuUnitSelect(parent)`
    /// (`access.cpp:2249-2251`) and of the Shift+click branch
    /// (`game_manager.cpp:6323`).
    pub fn take_group_selection(&mut self) -> Option<UnitId> {
        self.last_group_leader.take()
    }
    /// `UnitInfo::AllocateUnitList` (`unitinfo.cpp:1894`): allocates an empty group
    /// list and attaches it to `id`. Returns the group number.
    pub(crate) fn allocate_unit_list(&mut self, id: UnitId) -> Option<u32> {
        let slot = self.lookup(id)?;
        let group_id = self.groups.len() as u32;
        self.groups.push(Some(Vec::new()));
        if let Some(entry) = self.unit_group.get_mut(slot) {
            *entry = Some(group_id);
        }
        Some(group_id)
    }
    /// `UnitInfo::AssignUnitList` (`unitinfo.cpp:1896`): attaches `id` to the group
    /// of `leader` and appends it at the **back**, so the leader stays the head.
    /// When the leader has no group yet, the list is allocated first.
    ///
    /// C++ overwrites the old list pointer without removing the unit from the old
    /// list; every caller clears the unit first (`Access_MultiSelect`,
    /// `GameManager_UpdateSelection`). The port detaches here as well, so a missed
    /// `ClearUnitList` cannot leave a ghost member in another group.
    pub(crate) fn assign_unit_list(&mut self, id: UnitId, leader: UnitId) {
        if !self.has_unit(id) || !self.has_unit(leader) {
            return;
        }

        if id != leader {
            self.clear_group_pointer(id);
        }

        let group_id = match self.unit_group_of(leader) {
            Some(group_id) => group_id,
            None => match self.allocate_unit_list(leader) {
                Some(group_id) => {
                    if let Some(Some(group)) = self.groups.get_mut(group_id as usize) {
                        group.push(leader);
                    }
                    group_id
                }
                None => return,
            },
        };

        if let Some(slot) = self.lookup(id) {
            if let Some(entry) = self.unit_group.get_mut(slot) {
                *entry = Some(group_id);
            }
        }
        if let Some(Some(group)) = self.groups.get_mut(group_id as usize) {
            if !group.contains(&id) {
                group.push(id);
            }
        }
    }
    /// `UnitInfo::MoveToFrontInUnitList` (`unitinfo.cpp:1926`): the selected member
    /// becomes the head — the group leader (`game_manager.cpp:7242`).
    pub(crate) fn move_to_front_in_group_list(&mut self, id: UnitId) {
        let Some(group_id) = self.unit_group_of(id) else {
            return;
        };
        if let Some(Some(group)) = self.groups.get_mut(group_id as usize) {
            group.retain(|member| *member != id);
            group.insert(0, id);
        }
    }
    /// Group number of the unit (`UnitInfo::unit_list`), without cloning the list.
    pub(crate) fn unit_group_of(&self, id: UnitId) -> Option<u32> {
        let slot = self.lookup(id)?;
        self.unit_group.get(slot).copied().flatten()
    }
    /// Drops only the unit → group link (no list bookkeeping).
    pub(crate) fn clear_group_pointer(&mut self, id: UnitId) {
        let Some(slot) = self.lookup(id) else { return };
        let Some(group_id) = self.unit_group.get(slot).copied().flatten() else {
            return;
        };
        if let Some(entry) = self.unit_group.get_mut(slot) {
            *entry = None;
        }
        if let Some(group) = self.groups.get_mut(group_id as usize) {
            if let Some(members) = group {
                members.retain(|member| *member != id);
                if members.is_empty() {
                    *group = None;
                }
            }
        }
    }
    // -----------------------------------------------------------------------
    // Group lists — cascade
    // -----------------------------------------------------------------------

    /// `UnitInfo::ClearUnitList` (`unitinfo.cpp:1908-1923`): removes the unit from
    /// its group list.
    ///
    /// The oracle cascade is kept: a group that shrinks to a single member dissolves
    /// (`(*unit_list->Begin()).ClearUnitList()`), and a group with two or more
    /// survivors runs the group-order barrier (`Access_ProcessNewGroupOrder(this)`),
    /// which may start or block the running group order. The cleared unit's
    /// [group_speed](crate::unit::UnitInfo::group_speed) drops to zero, as in C++.
    pub fn clear_group_member(&mut self, id: UnitId) {
        let Some(slot) = self.lookup(id) else { return };
        let Some(group_id) = self.unit_group.get(slot).copied().flatten() else {
            return;
        };
        if let Some(entry) = self.unit_group.get_mut(slot) {
            *entry = None;
        }

        let mut survivors: Vec<UnitId> = Vec::new();
        if let Some(group) = self.groups.get_mut(group_id as usize) {
            if let Some(members) = group {
                members.retain(|member| *member != id);
                survivors = members.clone();
                if members.is_empty() {
                    *group = None;
                }
            }
        }

        if let Some(unit) = self.unit(id) {
            let mut unit = unit.clone();
            unit.group_speed = 0;
            self.write_unit(id, unit);
        }

        match survivors.len() {
            0 => {}
            1 => self.clear_group_member(survivors[0]),
            _ => {
                crate::access::process_new_group_order(self, survivors[0]);
            }
        }
    }
    /// Dissolves the whole group the unit belongs to — the port counterpart of
    /// [`Self::clear_group_member`] applied to every member.
    ///
    /// Used by the group-reset input (`Packet57GroupSelect` mode `Dissolve`): the
    /// oracle calls `UnitInfo::ClearUnitList` for a single unit
    /// (`unitinfo.cpp:1908-1923`), and its cascade ends the group when one member
    /// is left. Resetting while nobody is selected must not leave a list behind
    /// (it would come back on the next selection of a member and change the
    /// formation of the next group order), so every member is detached at once
    /// and no group-order barrier runs: the group is gone, not merely smaller.
    ///
    /// `group_speed` of every member returns to zero, exactly as `ClearUnitList`
    /// does for the unit it clears.
    ///
    /// Returns `false` when the unit has no group.
    pub(crate) fn dissolve_group(&mut self, id: UnitId) -> bool {
        let Some(slot) = self.lookup(id) else {
            return false;
        };
        let Some(group_id) = self.unit_group.get(slot).copied().flatten() else {
            return false;
        };

        let members = match self.groups.get_mut(group_id as usize) {
            Some(entry) => entry.take().unwrap_or_default(),
            None => Vec::new(),
        };

        for member in &members {
            if let Some(member_slot) = self.lookup(*member) {
                if let Some(entry) = self.unit_group.get_mut(member_slot) {
                    if *entry == Some(group_id) {
                        *entry = None;
                    }
                }
            }

            if let Some(unit) = self.unit(*member).cloned() {
                if unit.group_speed != 0 {
                    let mut unit = unit;
                    unit.group_speed = 0;
                    self.write_unit(*member, unit);
                }
            }
        }

        // The anchor itself may be missing from the list (a broken table): drop its
        // pointer as well.
        if let Some(entry) = self.unit_group.get_mut(slot) {
            if *entry == Some(group_id) {
                *entry = None;
            }
        }

        true
    }
    /// Removes a target from `UnitsManager_DelayedAttackTargets[team]`.
    pub fn remove_delayed_attack_target(&mut self, team: TeamId, id: UnitId) {
        if let Some(targets) = self.delayed_attack_targets.get_mut(team.0 as usize) {
            targets.retain(|unit| *unit != id);
        }
    }
    /// Removes a unit from `UnitsManager_PendingAttacks`.
    pub fn remove_pending_attack(&mut self, id: UnitId) {
        self.pending_attacks.retain(|unit| *unit != id);
    }
    /// Units of one of the five lists in traversal order (`UnitsManager_*Units`).
    #[inline]
    pub fn unit_list(&self, kind: UnitListKind) -> &[UnitId] {
        &self.lists[kind.index()]
    }
    /// All live units in the canonical order of the five lists.
    pub fn unit_ids_in_order(&self) -> Vec<UnitId> {
        let mut result = Vec::with_capacity(self.unit_count());
        for kind in UnitListKind::ALL {
            result.extend_from_slice(self.unit_list(kind));
        }
        result
    }
    /// All live units for the digest: the five lists in canonical order,
    /// then units outside lists (C++ does not process such units, but they
    /// exist in the state) in slot order.
    pub(crate) fn snapshot_unit_ids(&self) -> Vec<UnitId> {
        let mut result = self.unit_ids_in_order();
        let mut seen: Vec<UnitId> = result.clone();

        for slot in &self.units {
            let Some(unit) = slot else { continue };
            if !seen.contains(&unit.id) {
                seen.push(unit.id);
                result.push(unit.id);
            }
        }

        result
    }
    // -----------------------------------------------------------------------
    // Unit lists: C++ `UnitInfo::AddToDrawList` / `RemoveUnitFromUnitLists`
    // -----------------------------------------------------------------------

    /// `UnitInfo::GetDrawLayer` — the ground cover draw layer (`unitinfo.cpp:1191`).
    pub fn draw_layer(unit_type: UnitType) -> i32 {
        ground_draw_layer(unit_type)
    }
    /// `UnitInfo::AddToDrawList` (`unitinfo.cpp:1230`) — insertion into one of the five
    /// lists while preserving draw order.
    pub fn add_to_draw_list(&mut self, id: UnitId) {
        self.add_to_draw_list_with(id, 0);
    }
    /// `UnitInfo::AddToDrawList(override_flags)` — the variant with flag
    /// override (C++ uses it when raising a bridge).
    pub fn add_to_draw_list_with(&mut self, id: UnitId, override_flags: u32) {
        let Some(unit) = self.unit(id).cloned() else {
            return;
        };
        let flags = if override_flags != 0 {
            override_flags
        } else {
            unit.flags
        };
        use crate::enums::unit_flags::{
            EXPLODING, GROUND_COVER, HOVERING, MISSILE_UNIT, MOBILE_AIR_UNIT, MOBILE_LAND_UNIT,
            MOBILE_SEA_UNIT, STATIONARY,
        };

        let (kind, position) = if flags & (MOBILE_SEA_UNIT | MOBILE_LAND_UNIT) != 0 {
            // `PushFront`.
            (UnitListKind::MobileLandSea, Some(0))
        } else if flags & STATIONARY != 0 {
            if flags & GROUND_COVER != 0 {
                let layer = Self::draw_layer(unit.unit_type);
                let position = self.lists[UnitListKind::GroundCover.index()]
                    .iter()
                    .position(|other| {
                        self.unit(*other)
                            .map(|other| Self::draw_layer(other.unit_type) >= layer)
                            .unwrap_or(true)
                    })
                    .unwrap_or_else(|| self.lists[UnitListKind::GroundCover.index()].len());
                (UnitListKind::GroundCover, Some(position))
            } else {
                let reference_y = unit.y;
                let position = self.lists[UnitListKind::Stationary.index()]
                    .iter()
                    .position(|other| {
                        self.unit(*other)
                            .map(|other| other.y >= reference_y)
                            .unwrap_or(true)
                    })
                    .unwrap_or_else(|| self.lists[UnitListKind::Stationary.index()].len());
                (UnitListKind::Stationary, Some(position))
            }
        } else if flags & MOBILE_AIR_UNIT != 0 {
            let position = self.lists[UnitListKind::MobileAir.index()]
                .iter()
                .position(|other| {
                    self.unit(*other)
                        .map(|other| other.flags & HOVERING != 0)
                        .unwrap_or(true)
                })
                .unwrap_or_else(|| self.lists[UnitListKind::MobileAir.index()].len());
            (UnitListKind::MobileAir, Some(position))
        } else if flags & MISSILE_UNIT != 0 {
            if flags & GROUND_COVER != 0 {
                (UnitListKind::GroundCover, Some(0))
            } else {
                let position = self.lists[UnitListKind::Particle.index()]
                    .iter()
                    .position(|other| {
                        self.unit(*other)
                            .map(|other| {
                                other.flags & EXPLODING != 0
                                    && other.unit_type != UnitType::RocketSmoke
                            })
                            .unwrap_or(true)
                    })
                    .unwrap_or_else(|| self.lists[UnitListKind::Particle.index()].len());
                (UnitListKind::Particle, Some(position))
            }
        } else {
            // No class matched: in C++ the unit stays without a list.
            (UnitListKind::Particle, None)
        };

        if let Some(position) = position {
            let list = &mut self.lists[kind.index()];
            let position = position.min(list.len());
            list.insert(position, id);
            self.set_unit_list_kind(id, kind);
        }
    }
    /// Removes a unit from a concrete list (`SmartList::Remove`).
    pub fn remove_from_list(&mut self, kind: UnitListKind, id: UnitId) -> bool {
        let list = &mut self.lists[kind.index()];
        match list.iter().position(|item| *item == id) {
            Some(position) => {
                list.remove(position);
                true
            }
            None => false,
        }
    }
    pub(crate) fn set_unit_list_kind(&mut self, id: UnitId, kind: UnitListKind) {
        if let Some(unit) = self.unit_mut(id) {
            unit.unit_list = kind;
        }
    }
    /// `UnitsManager_RemoveUnitFromUnitLists` (`units_manager.cpp:2332`).
    pub fn remove_unit_from_unit_lists(&mut self, id: UnitId) {
        let Some(unit) = self.unit(id).cloned() else {
            return;
        };
        use unit_flags::*;
        let remove = |list: &mut Vec<UnitId>| {
            if let Some(position) = list.iter().position(|item| *item == id) {
                list.remove(position);
                true
            } else {
                false
            }
        };
        if unit.flags & GROUND_COVER != 0 {
            if !remove(&mut self.lists[UnitListKind::GroundCover.index()])
                && unit.unit_type == UnitType::Bridge
            {
                remove(&mut self.lists[UnitListKind::Stationary.index()]);
            }
        } else if unit.is_sea() || unit.is_ground() || unit.is_amphibious() {
            remove(&mut self.lists[UnitListKind::MobileLandSea.index()]);
        } else if !unit.is_mobile() {
            remove(&mut self.lists[UnitListKind::Stationary.index()]);
        } else if unit.is_air() {
            remove(&mut self.lists[UnitListKind::MobileAir.index()]);
        } else if unit.flags & MISSILE_UNIT != 0 {
            remove(&mut self.lists[UnitListKind::Particle.index()]);
        }
    }
    /// `UnitInfo::MoveToFrontInUnitList` (`unitinfo.cpp:1926`) — moving to
    /// the front of the current list.
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub fn move_to_front_in_unit_list(&mut self, id: UnitId) {
        let Some(kind) = self.unit(id).map(|unit| unit.unit_list) else {
            return;
        };
        let list = &mut self.lists[kind.index()];
        if let Some(position) = list.iter().position(|item| *item == id) {
            list.remove(position);
            list.insert(0, id);
        }
    }
}
