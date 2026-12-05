//! Canonical state digest and the team complex table.
//! Split from `game` under HR-2.2; behaviour-neutral.

use super::*;

impl GameState {
    // -----------------------------------------------------------------------
    // Canonical state digest (for determinism tests, groundwork for P7/crc)
    // -----------------------------------------------------------------------

    /// The canonical byte digest of the state.
    ///
    /// Encodes **only** simulation fields in a deterministic order:
    /// map (surface + resources), settings affecting the sim, the five unit
    /// lists (insertion order), the unit's `OrderData`, live attacks, the phase and
    /// barriers. The format is an explicit little-endian writer without `serde` and without
    /// map iteration (DESIGN §6.4): it is the groundwork for `crc.rs` (P7) and a snapshot for
    /// comparing two runs.
    ///
    /// Why not `save.rs`: `save.rs` is the V70 format of the real game's **save
    /// file**; there is no `GameState → V70` writer yet (P7, DESIGN §8.2 item 5), and
    /// the digest must be stable between runs already at P4.
    pub fn snapshot_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(4096 + self.unit_count() * 128);

        out.extend_from_slice(self.map.surface.to_bytes().as_slice());
        out.extend_from_slice(self.map.resources.to_le_bytes().as_slice());
        out.push(u8::from(self.network_game));
        out.push(u8::from(self.settings_effects));
        out.push(u8::from(self.disable_fire));
        out.push(u8::from(self.real_time));

        out.push(self.game_state as u8);
        out.push(self.play_mode as u8);
        put_i32(&mut out, self.turn_counter);
        out.push(self.active_turn_team.0);
        out.push(self.player_team.0);
        out.push(u8::from(self.update_flag));
        out.push(u8::from(self.orders_pending));
        out.push(u8::from(self.combat_effects_active));
        out.push(u8::from(self.delayed_reactions_pending));
        put_u32(&mut out, self.unit_id_counter);
        put_u32(&mut out, self.live_attack_counter);
        for word in self.rng.state() {
            put_u32(&mut out, word);
        }

        for team in 0..TEAM_SLOTS {
            let info = &self.teams[team];
            out.push(team as u8);
            out.push(info.team_type as u8);
            out.push(u8::from(info.finished_turn));
            out.push(info.team_clan as u8);
            put_u32(&mut out, info.team_points);
            put_u16(&mut out, info.number_of_objects_created);
            put_u32(&mut out, self.team_units[team].gold);
            for topic in &info.research_topics {
                put_u32(&mut out, topic.research_level);
                put_u32(&mut out, topic.turns_to_complete);
                put_u32(&mut out, topic.allocation);
            }
            for value in &info.score_graph {
                put_i16(&mut out, *value);
            }
            for value in &info.team_unit_counters {
                put_u32(&mut out, *value);
            }
            for value in &info.casualties {
                put_u32(&mut out, *value);
            }
            put_u32(&mut out, info.stats_gold_spent_on_upgrades);
            out.push(self.turn_indices[team]);
            out.push(self.next_turn_indices[team]);
            put_u16(&mut out, self.team_data_crc16[team]);
            out.push(self.frame_sync_counter[team]);
            out.push(self.frame_sync_counter2[team]);

            // Team complexes — C++ `TeamUnits::complexes` (ascending id
            // order maintained by `CreateComplex`): id, stocks and
            // building count. The `Complex::{raw,fuel,gold,power,workers}` fields
            // are the `Access_UpdateResourcesTotal` cache, but they affect the display and
            // `Complex::Transfer`, so they enter the snapshot/CRC (`state_digest`).
            let complexes = &self.team_units[team].complexes;
            put_u32(&mut out, complexes.len() as u32);
            for complex in complexes {
                put_i16(&mut out, complex.id);
                put_i16(&mut out, complex.raw);
                put_i16(&mut out, complex.fuel);
                put_i16(&mut out, complex.gold);
                put_i16(&mut out, complex.power);
                put_i16(&mut out, complex.workers);
                put_i16(&mut out, complex.buildings);
            }
        }

        put_u32(&mut out, self.pending_attacks.len() as u32);
        for id in &self.pending_attacks {
            put_u16(&mut out, id.0);
        }
        put_u32(&mut out, self.live_attacks.len() as u32);
        for attack in &self.live_attacks {
            put_u32(&mut out, attack.id);
            put_u32(&mut out, attack.targets.len() as u32);
            for target in &attack.targets {
                put_u16(&mut out, target.0);
            }
        }
        out.push(u8::from(self.pending_air_group_leader.is_some()));
        put_u32(&mut out, self.unit_events.len() as u32);

        // Delayed reactions (`UnitsManager_DelayedAttackTargets`).
        out.push(self.delayed_reactions_team.0);
        for targets in &self.delayed_attack_targets {
            put_u32(&mut out, targets.len() as u32);
            for id in targets {
                put_u16(&mut out, id.0);
            }
        }

        // Path request queue (order = submission order).
        put_u32(&mut out, self.path_requests.len() as u32);
        for request in &self.path_requests {
            put_u16(&mut out, request.unit.0);
            put_i16(&mut out, request.destination.x);
            put_i16(&mut out, request.destination.y);
            put_u32(&mut out, request.flags);
            put_i32(&mut out, request.minimum_distance);
            out.push(u8::from(request.board_transport));
        }

        // Group lists (`UnitInfoGroup`): group numbers by slot.
        put_u32(&mut out, self.groups.len() as u32);
        for group in &self.groups {
            match group {
                Some(members) => {
                    out.push(1);
                    put_u32(&mut out, members.len() as u32);
                    for id in members {
                        put_u16(&mut out, id.0);
                    }
                }
                None => out.push(0),
            }
        }
        put_u32(&mut out, self.unit_group.len() as u32);
        for group in &self.unit_group {
            put_u32(&mut out, group.unwrap_or(u32::MAX));
        }

        // Units: canonical order — five lists (+ units outside lists).
        let ids = self.snapshot_unit_ids();
        put_u32(&mut out, ids.len() as u32);
        for id in ids {
            let Some(unit) = self.unit(id) else { continue };
            let data = self.order_data(id);
            put_u16(&mut out, unit.id.0);
            put_u16(&mut out, unit.unit_type as u16);
            out.push(unit.team.0);
            out.push(unit.unit_id);
            out.push(unit.unit_list as u8);
            put_u32(&mut out, unit.flags);
            put_i16(&mut out, unit.grid.x);
            put_i16(&mut out, unit.grid.y);
            put_i16(&mut out, data.move_to.x);
            put_i16(&mut out, data.move_to.y);
            put_i16(&mut out, data.fire_on.x);
            put_i16(&mut out, data.fire_on.y);
            put_i16(&mut out, unit.target_grid.x);
            put_i16(&mut out, unit.target_grid.y);
            out.push(unit.orders as u8);
            out.push(unit.state as u8);
            out.push(unit.prior_orders as u8);
            out.push(unit.prior_state as u8);
            put_u16(&mut out, unit.hits);
            put_u16(&mut out, unit.speed);
            put_u16(&mut out, unit.group_speed);
            out.push(unit.shots);
            out.push(unit.move_and_fire);
            put_i16(&mut out, unit.storage);
            put_i16(&mut out, unit.experience);
            put_i16(&mut out, unit.transfer_cargo);
            out.push(unit.stealth_dice_roll);
            out.push(unit.ammo);
            out.push(unit.targeting_mode);
            out.push(unit.enter_mode);
            out.push(unit.firing_recoil_frames);
            out.push(unit.disabled_turns_remaining);
            out.push(unit.delayed_reaction);
            out.push(u8::from(unit.damaged_this_turn));
            out.push(u8::from(unit.disabled_reaction_fire));
            out.push(u8::from(unit.auto_survey));
            out.push(unit.research_topic as u8);
            out.push(unit.moved);
            out.push(unit.laying_state);
            put_u16(&mut out, unit.movement_wait_count);
            out.push(unit.build_time);
            out.push(unit.total_mining);
            out.push(unit.raw_mining);
            out.push(unit.fuel_mining);
            out.push(unit.gold_mining);
            put_u16(&mut out, unit.build_rate);
            out.push(u8::from(unit.repeat_build));
            out.push(unit.angle);
            out.push(unit.max_velocity);
            out.push(unit.velocity);
            out.push(unit.move_fraction);
            out.push(u8::from(unit.in_transit));
            put_i16(&mut out, unit.pin_count);
            put_u32(&mut out, unit.live_attack);
            out.push(u8::from(unit.tasks_enabled));
            put_u32(&mut out, unit.ai_state_bits);
            put_u16(&mut out, unit.connectors);
            put_u16(
                &mut out,
                unit.complex
                    .map(|complex| complex.0 as u16)
                    .unwrap_or(u16::MAX),
            );
            put_u16(&mut out, unit.parent_unit.map(|p| p.0).unwrap_or(u16::MAX));
            put_u16(&mut out, unit.enemy_unit.map(|p| p.0).unwrap_or(u16::MAX));
            put_u32(&mut out, unit.build_list.len() as u32);
            for unit_type in &unit.build_list {
                put_u16(&mut out, *unit_type as u16);
            }
            for visible in &unit.visible_to_team {
                out.push(u8::from(*visible));
            }
            for spotted in &unit.spotted_by_team {
                out.push(u8::from(*spotted));
            }
            match &unit.path {
                None => out.push(0),
                Some(UnitPath::Ground(path)) => {
                    out.push(1);
                    put_i16(&mut out, path.end_x);
                    put_i16(&mut out, path.end_y);
                    put_u32(&mut out, path.step_index);
                    put_u32(&mut out, path.steps.len() as u32);
                    for step in &path.steps {
                        out.push(step.x as u8);
                        out.push(step.y as u8);
                    }
                }
                Some(UnitPath::Air(path)) => {
                    out.push(2);
                    put_i16(&mut out, path.end_x);
                    put_i16(&mut out, path.end_y);
                    put_i16(&mut out, path.length);
                    out.push(path.angle as u8);
                }
                Some(UnitPath::Builder(path)) => {
                    out.push(3);
                    put_i16(&mut out, path.direction_x);
                    put_i16(&mut out, path.direction_y);
                }
            }
            // Unit attributes (`base_values`) — 14 fields.
            for attribute in 0..crate::unit_values::ATTRIB_COUNT {
                put_i16(&mut out, unit.base_values.get_attribute(attribute) as i16);
            }
        }

        // AI state (P6): tasks, reminders, players, heat maps.
        self.ai.digest_into(&mut out);

        out
    }
}

// ---------------------------------------------------------------------------
// Digest encoders
// ---------------------------------------------------------------------------

pub(crate) fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

pub(crate) fn put_i16(out: &mut Vec<u8>, value: i16) {
    out.extend_from_slice(&value.to_le_bytes());
}

pub(crate) fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

pub(crate) fn put_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// `UnitInfo::UpdateProduction`, step 5: take from the complex up to `capacity`
/// resource units into the building storage (`storage = min(complex->field, ATTRIB_STORAGE)`,
/// `complex->field -= storage`). Returns the new `storage` value.
///
/// Complex fields are `int16_t` (C++), so the assignment truncates
/// (`wrapping_*`), even if `capacity` is greater.
pub(crate) fn state_complex_pull(
    state: &mut GameState,
    team: TeamId,
    complex: crate::team::ComplexId,
    cargo: CargoType,
    capacity: i32,
) -> Option<i32> {
    let target = state.complex_mut(team, complex.0 as u16)?;

    let value = match cargo {
        CargoType::Raw => {
            let value = i32::from(target.raw).min(capacity);
            target.raw = target.raw.wrapping_sub(value as i16);
            value
        }
        CargoType::Fuel => {
            let value = i32::from(target.fuel).min(capacity);
            target.fuel = target.fuel.wrapping_sub(value as i16);
            value
        }
        CargoType::Gold => {
            let value = i32::from(target.gold).min(capacity);
            target.gold = target.gold.wrapping_sub(value as i16);
            value
        }
        _ => return None,
    };

    Some(value)
}

impl GameState {
    /// A team complex by id (`TeamUnits::GetComplex`).
    pub fn complex(&self, team: TeamId, complex_id: u16) -> Option<&Complex> {
        self.team_units
            .get(team.0 as usize)?
            .complexes()
            .iter()
            .find(|complex| complex.id == complex_id as i16)
    }
    /// Mutable team complex by id.
    pub fn complex_mut(&mut self, team: TeamId, complex_id: u16) -> Option<&mut Complex> {
        self.team_units
            .get_mut(team.0 as usize)?
            .complexes
            .iter_mut()
            .find(|complex| complex.id == complex_id as i16)
    }
    /// `TeamUnits::OptimizeComplexes(team)` (`teamunits.cpp:170`) in the
    /// economy scope: for each team complex — `Access_UpdateResourcesTotal`
    /// (`access.cpp:912`), i.e. recomputation of `raw/fuel/gold/power/workers`
    /// from buildings (`Cargo_GetNetProduction + Cargo_GetInventory`).
    ///
    /// Mine mining enters here via `raw_mining`/`fuel_mining`/
    /// `gold_mining` (see [`crate::alloc`]), so the allocation from the
    /// `allocate` dialog directly changes the complex income per turn.
    ///
    /// Complex order — the `TeamUnits::complexes` order (the same as in the
    /// C++ list: ascending id).
    pub fn update_complex_resources(&mut self, team: TeamId) {
        let Some(ids) = self.team_units.get(team.0 as usize).map(|units| {
            units
                .complexes
                .iter()
                .map(|complex| complex.id)
                .collect::<Vec<_>>()
        }) else {
            return;
        };

        for id in ids {
            // `UpdateResourcesTotal` touches only complex fields; the composition
            // of buildings and their orders does not change — a loop over an id snapshot is safe.
            crate::alloc::update_resources_total(self, team, crate::team::ComplexId(id));
        }
    }
}
