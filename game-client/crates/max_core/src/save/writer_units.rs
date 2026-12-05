//! V70 unit, unit-list and hash writing.
//! Split from `save` under HR-2.2; behaviour-neutral.

use super::*;

impl Writer {
    /// Writes `UnitInfo`: the object header (if new) and the body.
    pub(crate) fn write_unit_body(
        &mut self,
        unit: &SaveUnit,
        all: &[&SaveUnit],
        depth: usize,
    ) -> Result<()> {
        if depth > MAX_UNIT_DEPTH {
            return Err(SaveError::InvalidLength {
                what: "UnitInfo nesting depth",
                length: depth,
            });
        }
        let info = &unit.info;
        // The presentation part — in the original V70 order together with the sim fields.
        let presentation = &unit.presentation;
        self.u16(info.unit_type as u16);
        self.u16(info.id.to_v70());
        self.u32(info.flags);
        self.u16(info.x);
        self.u16(info.y);
        self.i16(info.grid.x);
        self.i16(info.grid.y);
        // `None` = the C++ `nullptr`: a zero-length record (state-model §3.9).
        let name = info.name.as_deref().unwrap_or("");
        self.u16(name.len() as u16);
        self.bytes(name.as_bytes());
        self.point(presentation.shadow_offset);
        self.u8(info.team.0);
        self.u8(info.unit_id);
        self.u8(presentation.brightness);
        self.u8(info.angle);
        for visible in info.visible_to_team {
            self.bool(visible);
        }
        for spotted in info.spotted_by_team {
            self.bool(spotted);
        }
        self.u8(info.max_velocity);
        self.u8(info.velocity);
        self.u8(presentation.sound);
        self.u8(info.scaler_adjust);
        self.rect(presentation.sprite_bounds);
        self.rect(presentation.shadow_bounds);
        self.u8(info.turret_angle);
        self.i8(presentation.turret_offset_x);
        self.i8(presentation.turret_offset_y);
        self.i16(presentation.total_images);
        self.i16(info.image_base);
        self.i16(info.turret_image_base);
        self.i16(presentation.firing_image_base);
        self.i16(presentation.connector_image_base);
        self.i16(info.image_index);
        self.i16(info.turret_image_index);
        self.i16(info.image_index_max);
        self.u8(info.orders as u8);
        self.u8(info.state as u8);
        self.u8(info.prior_orders as u8);
        self.u8(info.prior_state as u8);
        self.u8(info.laying_state);
        self.point(info.target_grid);
        self.u8(info.build_time);
        self.u8(info.total_mining);
        self.u8(info.raw_mining);
        self.u8(info.fuel_mining);
        self.u8(info.gold_mining);
        self.u8(info.raw_mining_max);
        self.u8(info.gold_mining_max);
        self.u8(info.fuel_mining_max);
        // V70: hits/speed — u8.
        self.u8(info.hits as u8);
        self.u8(info.speed as u8);
        self.u8(info.shots);
        self.u8(info.move_and_fire);
        // V70: experience of COMMANDO/REGENERATING_UNIT is stored in `storage`.
        if info.flags & crate::enums::unit_flags::REGENERATING_UNIT != 0
            || info.unit_type == UnitType::Infiltrator
        {
            self.i16(info.storage.wrapping_add(info.experience));
        } else {
            self.i16(info.storage);
        }
        self.u8(info.ammo);
        self.u8(info.targeting_mode);
        self.u8(info.enter_mode);
        self.u8(presentation.cursor);
        let recoil_delay =
            if info.orders == UnitOrder::Disable || info.prior_orders == UnitOrder::Disable {
                info.disabled_turns_remaining
            } else {
                info.firing_recoil_frames
            };
        self.u8(recoil_delay);
        self.u8(info.delayed_reaction);
        self.bool(info.damaged_this_turn);
        self.u8(info.research_topic as u8);
        self.u8(info.moved);
        self.bool(presentation.bobbed);
        self.u8(info.shake_effect_state);
        self.u8(info.engine);
        self.u8(info.weapon);
        self.u8(info.comm);
        self.u8(info.fuel_distance);
        self.u8(info.move_fraction);
        self.bool(info.energized);
        self.bool(info.repeat_build);
        self.u16(info.build_rate);
        self.bool(info.disabled_reaction_fire);
        self.bool(info.auto_survey);
        self.u32(info.ai_state_bits);

        let path_kind = info
            .path
            .as_ref()
            .map(SaveObjectKind::from_path)
            .unwrap_or(SaveObjectKind::GroundPath);
        if self.object_ref(unit.path_object_index, path_kind)? {
            let path = info.path.as_ref().ok_or(SaveError::InvalidLength {
                what: "UnitInfo::path",
                length: 0,
            })?;
            self.write_path_body(path);
        }
        self.u16(info.connectors);
        if self.object_ref(unit.base_values_object_index, SaveObjectKind::UnitValues)? {
            let values = info.base_values;
            self.write_unit_values_body(&values);
        }
        if self.object_ref(unit.complex_object_index, SaveObjectKind::Complex)? {
            let complex = unit.complex_value;
            self.write_complex_body(&complex);
        }
        self.write_unit_ref(unit.parent_object_index, all, depth)?;
        self.write_unit_ref(unit.enemy_object_index, all, depth)?;
        self.u16(info.build_list.len() as u16);
        for unit_type in &info.build_list {
            self.u16(*unit_type as u16);
        }
        Ok(())
    }
    /// Writes a unit reference; if the object is new — its body (recursively).
    pub(crate) fn write_unit_ref(
        &mut self,
        stored: u16,
        all: &[&SaveUnit],
        depth: usize,
    ) -> Result<()> {
        if self.object_ref(stored, SaveObjectKind::UnitInfo)? {
            let position = all
                .binary_search_by_key(&stored, |unit| unit.object_index)
                .map_err(|_| SaveError::ForwardReference {
                    index: stored,
                    next: self.objects,
                })?;
            let unit = all[position];
            self.write_unit_body(unit, all, depth + 1)?;
        }
        Ok(())
    }
    pub(crate) fn write_unit_list(&mut self, list: &[u16], all: &[&SaveUnit]) -> Result<()> {
        // V70: the counter is u16 (`SmartFileReader::ReadObjectCount`); in V71 C++
        // writes u32, so the V70 format is reproduced explicitly here.
        self.u16(list.len() as u16);
        for object_index in list {
            self.write_unit_ref(*object_index, all, 0)?;
        }
        Ok(())
    }
    pub(crate) fn write_unit_like_hash(
        &mut self,
        hash: &UnitHash<u16>,
        all: &[&SaveUnit],
    ) -> Result<()> {
        self.u16(hash.size());
        for bucket_index in 0..hash.size() {
            let bucket = hash.bucket(bucket_index).expect("bucket in range");
            self.u16(bucket.len() as u16);
            for object_index in bucket {
                self.write_unit_ref(*object_index, all, 0)?;
            }
        }
        Ok(())
    }
    pub(crate) fn write_map_hash(&mut self, hash: &MapHash<u16>, all: &[&SaveUnit]) -> Result<()> {
        self.u16(hash.size());
        self.u16(hash.x_shift());
        for bucket in hash.buckets() {
            self.u16(bucket.len() as u16);
            for object in bucket {
                self.u16(object.x);
                self.u16(object.y);
                self.u16(object.units.len() as u16);
                for object_index in &object.units {
                    self.write_unit_ref(*object_index, all, 0)?;
                }
            }
        }
        Ok(())
    }
}
