//! V70 unit, team and unit-list parsing.
//! Split from `save` under HR-2.2; behaviour-neutral.

use super::*;

impl<'a> Reader<'a> {
    /// Reads `UnitInfo` (the object header is already read).
    pub(crate) fn read_unit(&mut self, object_index: u16, depth: usize) -> Result<()> {
        if depth > MAX_UNIT_DEPTH {
            return Err(SaveError::InvalidLength {
                what: "UnitInfo nesting depth",
                length: depth,
            });
        }
        let position = self.units.len();
        self.units.push(SaveUnit::placeholder(object_index));
        let parsed = self.read_unit_body(object_index, depth)?;
        self.units[position] = parsed;
        Ok(())
    }
    pub(crate) fn read_unit_body(&mut self, object_index: u16, depth: usize) -> Result<SaveUnit> {
        let unit_type: UnitType = self.enum_u16("UnitType")?;
        let id = UnitId::from_v70(self.u16()?);
        let flags = self.u32()?;
        let x = self.u16()?;
        let y = self.u16()?;
        let grid = Point::new(self.i16()?, self.i16()?);
        let name_length = usize::from(self.u16()?);
        if name_length > 4096 {
            return Err(SaveError::InvalidLength {
                what: "UnitInfo::name",
                length: name_length,
            });
        }
        // `UnitInfo::name` in V70: a `u16` length + bytes, no terminator
        // (`state-model.md` §3.9). Length 0 is the C++ `nullptr` = no own name.
        let name = if name_length == 0 {
            None
        } else {
            Some(String::from_utf8_lossy(self.take(name_length)?).into_owned())
        };
        let mut info = UnitInfo::new(unit_type, TeamId::RED, id);
        // The presentation part of the V70 object — alongside the simulation
        // part (F5.3/B). The byte order below is the original V70.
        let mut presentation = UnitPresentation::new();
        info.flags = flags;
        info.x = x;
        info.y = y;
        info.grid = grid;
        info.name = name;
        presentation.shadow_offset = self.point()?;
        info.team = TeamId(self.u8()?);
        info.unit_id = self.u8()?;
        presentation.brightness = self.u8()?;
        info.angle = self.u8()?;
        for slot in info.visible_to_team.iter_mut() {
            *slot = self.bool()?;
        }
        for slot in info.spotted_by_team.iter_mut() {
            *slot = self.bool()?;
        }
        info.max_velocity = self.u8()?;
        info.velocity = self.u8()?;
        presentation.sound = self.u8()?;
        info.scaler_adjust = self.u8()?;
        presentation.sprite_bounds = self.rect()?;
        presentation.shadow_bounds = self.rect()?;
        info.turret_angle = self.u8()?;
        presentation.turret_offset_x = self.i8()?;
        presentation.turret_offset_y = self.i8()?;
        presentation.total_images = self.i16()?;
        info.image_base = self.i16()?;
        info.turret_image_base = self.i16()?;
        presentation.firing_image_base = self.i16()?;
        presentation.connector_image_base = self.i16()?;
        info.image_index = self.i16()?;
        info.turret_image_index = self.i16()?;
        info.image_index_max = self.i16()?;
        info.orders = self.enum_u8("UnitOrder")?;
        info.state = self.enum_u8("UnitOrderState")?;
        info.prior_orders = self.enum_u8("UnitOrder")?;
        info.prior_state = self.enum_u8("UnitOrderState")?;
        info.laying_state = self.u8()?;
        info.target_grid = self.point()?;
        info.build_time = self.u8()?;
        info.total_mining = self.u8()?;
        info.raw_mining = self.u8()?;
        info.fuel_mining = self.u8()?;
        info.gold_mining = self.u8()?;
        info.raw_mining_max = self.u8()?;
        info.gold_mining_max = self.u8()?;
        info.fuel_mining_max = self.u8()?;
        // V70: hits/speed are u8 (u16 in C++).
        info.hits = u16::from(self.u8()?);
        info.speed = u16::from(self.u8()?);
        info.shots = self.u8()?;
        info.move_and_fire = self.u8()?;
        info.storage = self.i16()?;
        // V70: experience lives in `storage` for COMMANDO/REGENERATING_UNIT
        // (`unitinfo.cpp`), `transfer_cargo`/`stealth_dice_roll` — from `move_to_grid_x`.
        if info.flags & crate::enums::unit_flags::REGENERATING_UNIT != 0
            || unit_type == UnitType::Infiltrator
        {
            info.experience = info.storage;
            info.storage = 0;
        }
        info.ammo = self.u8()?;
        info.targeting_mode = self.u8()?;
        info.enter_mode = self.u8()?;
        presentation.cursor = self.u8()?;
        // V70: a single recoil_delay → a pair of C++ fields.
        let recoil_delay = self.u8()?;
        if info.orders == UnitOrder::Disable || info.prior_orders == UnitOrder::Disable {
            info.disabled_turns_remaining = recoil_delay;
            info.firing_recoil_frames = 0;
        } else {
            info.firing_recoil_frames = recoil_delay;
            info.disabled_turns_remaining = 0;
        }
        info.delayed_reaction = self.u8()?;
        info.damaged_this_turn = self.bool()?;
        info.research_topic = self.enum_u8("ResearchTopic")?;
        info.moved = self.u8()?;
        presentation.bobbed = self.bool()?;
        info.shake_effect_state = self.u8()?;
        info.engine = self.u8()?;
        info.weapon = self.u8()?;
        // V70 fields not recovered by the C++ port (state-model §7.6).
        info.comm = self.u8()?;
        info.fuel_distance = self.u8()?;
        info.move_fraction = self.u8()?;
        info.energized = self.bool()?;
        info.movement_wait_count = 0;
        info.repeat_build = self.u8()? != 0;
        info.build_rate = self.u16()?;
        // C++ `UnitInfo::FileLoad` normalizes 0 to 1; the save layer keeps
        // the value as in the file (otherwise a byte-exact round-trip is impossible),
        // normalization is the state loader's concern (P4).
        info.disabled_reaction_fire = self.bool()?;
        info.auto_survey = self.bool()?;
        info.ai_state_bits = self.u32()?;
        // After loading, C++ clears `AI_STATE_MOVE_FINISHED_REMINDER` and
        // `AI_STATE_RETREAT_REMINDER`; here the bits are preserved as in the file. In
        // the simulation (P4) they will already be cleared.

        let (path_object_index, path) = self.read_path_slot()?;
        info.path = path;
        info.connectors = self.u16()?;
        let base_values_object_index;
        match self.object_ref(&[SaveObjectKind::UnitValues])? {
            ObjRef::Null => {
                base_values_object_index = 0;
                info.base_values = crate::unit_values::base_unit_values(unit_type);
            }
            ObjRef::New(index) => {
                let values = self.read_unit_values_body()?;
                self.values_by_object.push((index, values));
                info.base_values = values;
                base_values_object_index = index;
            }
            ObjRef::Existing(index) => {
                info.base_values = self.lookup_values(index)?;
                base_values_object_index = index;
            }
        }
        let complex_object_index;
        let mut complex_value = Complex::new(0);
        match self.object_ref(&[SaveObjectKind::Complex])? {
            ObjRef::Null => {
                complex_object_index = 0;
                info.complex = None;
            }
            ObjRef::New(index) => {
                let complex = self.read_complex_body()?;
                self.complexes_by_object.push((index, complex));
                complex_value = complex;
                info.complex = Some(ComplexId(complex.id));
                complex_object_index = index;
            }
            ObjRef::Existing(index) => {
                let complex = self.lookup_complex(index)?;
                complex_value = complex;
                info.complex = Some(ComplexId(complex.id));
                complex_object_index = index;
            }
        }
        // parent/enemy may be serialized as bodies (if the object is new).
        let parent_object_index = match self.object_ref(&[SaveObjectKind::UnitInfo])? {
            ObjRef::Null => 0,
            ObjRef::Existing(index) => index,
            ObjRef::New(index) => {
                self.read_unit(index, depth + 1)?;
                index
            }
        };
        let enemy_object_index = match self.object_ref(&[SaveObjectKind::UnitInfo])? {
            ObjRef::Null => 0,
            ObjRef::Existing(index) => index,
            ObjRef::New(index) => {
                self.read_unit(index, depth + 1)?;
                index
            }
        };
        let build_count = usize::from(self.u16()?);
        let mut build_list = Vec::with_capacity(build_count.min(256));
        for _ in 0..build_count {
            build_list.push(self.enum_u16("UnitType")?);
        }
        info.build_list = build_list;
        info.unit_list = UnitInfo::list_kind_for_flags(info.flags);

        Ok(SaveUnit {
            object_index,
            info,
            presentation,
            path_object_index,
            base_values_object_index,
            complex_object_index,
            complex_value,
            parent_object_index,
            enemy_object_index,
        })
    }
    /// Reads `TeamInfo` (V70 layout: `markers` + UI fields).
    pub(crate) fn read_team_info(&mut self) -> Result<(TeamInfo, TeamInfoUi, i16)> {
        let mut markers = [Point::ZERO; crate::team::MARKER_COUNT];
        for marker in markers.iter_mut() {
            *marker = self.point()?;
        }
        let mut info = TeamInfo::new();
        info.team_type = self.enum_u8("TeamKind")?;
        info.finished_turn = self.bool()?;
        info.team_clan = self.enum_u8("TeamClan")?;
        for topic in info.research_topics.iter_mut() {
            *topic = ResearchTopicInfo {
                research_level: self.u32()?,
                turns_to_complete: self.u32()?,
                allocation: self.u32()?,
            };
        }
        info.team_points = self.u32()?;
        info.number_of_objects_created = self.u16()?;
        let counters = self.bytes::<{ UNIT_END as usize }>()?;
        for (slot, value) in info.team_unit_counters.iter_mut().zip(counters.iter()) {
            *slot = u32::from(*value);
        }
        let mut ui = TeamInfoUi::default();
        ui.markers = markers;
        for location in ui.screen_locations.iter_mut() {
            *location = ScreenLocation {
                x: self.i8()?,
                y: self.i8()?,
            };
        }
        info.score_graph = self.i16_array::<50>()?;
        ui.selected_unit = match self.u16()? {
            0xFFFF => None,
            value => Some(value),
        };
        ui.zoom_level = self.u16()?;
        ui.camera_position = self.point()?;
        for button in ui.display_buttons.iter_mut() {
            *button = self.i8()?;
        }
        info.stats_factories_built = self.i16()?;
        info.stats_mines_built = self.i16()?;
        info.stats_buildings_built = self.i16()?;
        info.stats_units_built = self.i16()?;
        let casualties = self.u16_array::<{ UNIT_END as usize }>()?;
        for (slot, value) in info.casualties.iter_mut().zip(casualties.iter()) {
            *slot = u32::from(*value);
        }
        let gold_spent_raw = self.i16()?;
        // C++: max(0, value), but the raw value is kept for the round-trip.
        info.stats_gold_spent_on_upgrades = gold_spent_raw.max(0) as u32;
        Ok((info, ui, gold_spent_raw))
    }
    pub(crate) fn read_team_units(&mut self) -> Result<SaveTeamUnits> {
        let gold = self.u16()?;
        let mut base_values: [SavedUnitValues; UNIT_COUNT] =
            std::array::from_fn(|_| SavedUnitValues {
                object_index: 0,
                values: UnitValues::new(),
            });
        for slot in base_values.iter_mut() {
            *slot = self.read_unit_values_slot()?;
        }
        let mut current_values: [SavedUnitValues; UNIT_COUNT] =
            std::array::from_fn(|_| SavedUnitValues {
                object_index: 0,
                values: UnitValues::new(),
            });
        for slot in current_values.iter_mut() {
            *slot = self.read_unit_values_slot()?;
        }
        let complex_count = usize::from(self.u16()?);
        let mut complexes = Vec::with_capacity(complex_count);
        for _ in 0..complex_count {
            complexes.push(self.read_complex_slot()?);
        }
        Ok(SaveTeamUnits {
            gold,
            base_values,
            current_values,
            complexes,
        })
    }
    pub(crate) fn read_unit_list(&mut self) -> Result<Vec<u16>> {
        let count = usize::from(self.u16()?);
        let mut list = Vec::with_capacity(count.min(8192));
        for _ in 0..count {
            match self.object_ref(&[SaveObjectKind::UnitInfo])? {
                ObjRef::Null => list.push(0),
                ObjRef::Existing(index) => list.push(index),
                ObjRef::New(index) => {
                    self.read_unit(index, 0)?;
                    list.push(index);
                }
            }
        }
        Ok(list)
    }
}
