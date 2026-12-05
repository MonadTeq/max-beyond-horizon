//! V70 hash, heat map, log, AI and full file parsing.
//! Split from `save` under HR-2.2; behaviour-neutral.

use super::*;

impl<'a> Reader<'a> {
    pub(crate) fn read_unit_hash(&mut self) -> Result<UnitHash<u16>> {
        let size = self.u16()?;
        if size == 0 {
            return Err(SaveError::InvalidLength {
                what: "UnitHash::hash_size",
                length: 0,
            });
        }
        let mut hash = UnitHash::new(size);
        for bucket_index in 0..size {
            let count = usize::from(self.u16()?);
            let bucket = hash.bucket_mut(bucket_index).expect("bucket in range");
            for _ in 0..count {
                match self.object_ref(&[SaveObjectKind::UnitInfo])? {
                    ObjRef::Null => bucket.push(0),
                    ObjRef::Existing(index) => bucket.push(index),
                    ObjRef::New(index) => {
                        self.read_unit(index, 0)?;
                        bucket.push(index);
                    }
                }
            }
        }
        Ok(hash)
    }
    pub(crate) fn read_map_hash(&mut self) -> Result<MapHash<u16>> {
        let size = self.u16()?;
        // C++ `MapHash::FileLoad` (`hash.cpp:240`) reads the saved shift into
        // `saved_x_shift` and ignores it: the objects are rehashed with the
        // shift derived from the saved size (`Init`), and `GameState` then
        // rehashes them again into the live map-size table. The field is
        // informational, so a mismatch must not abort the load (a debug
        // assertion here used to panic on such saves).
        let _saved_x_shift = self.u16()?;
        if size == 0 {
            return Err(SaveError::InvalidLength {
                what: "MapHash::hash_size",
                length: 0,
            });
        }
        let mut hash = MapHash::new(size);
        for bucket_index in 0..size {
            let count = usize::from(self.u16()?);
            let buckets = hash.buckets_mut();
            let bucket = &mut buckets[bucket_index as usize];
            for _ in 0..count {
                let x = self.u16()?;
                let y = self.u16()?;
                let mut object = MapHashObject::new(x, y);
                let unit_count = usize::from(self.u16()?);
                for _ in 0..unit_count {
                    match self.object_ref(&[SaveObjectKind::UnitInfo])? {
                        ObjRef::Null => object.units.push(0),
                        ObjRef::Existing(index) => object.units.push(index),
                        ObjRef::New(index) => {
                            self.read_unit(index, 0)?;
                            object.units.push(index);
                        }
                    }
                }
                bucket.push(object);
            }
        }
        Ok(hash)
    }
    pub(crate) fn read_heat_map(&mut self) -> Result<HeatMap> {
        Ok(HeatMap {
            complete: self.bytes::<MAP_TILES>()?.map(|byte| byte as i8),
            stealth_sea: self.bytes::<MAP_TILES>()?.map(|byte| byte as i8),
            stealth_land: self.bytes::<MAP_TILES>()?.map(|byte| byte as i8),
        })
    }
    pub(crate) fn read_message_logs(&mut self) -> Result<Vec<MessageLogEntry>> {
        let count = usize::from(self.u16()?);
        let mut entries = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            let length = usize::from(self.u16()?);
            if length > 65_535 {
                return Err(SaveError::InvalidLength {
                    what: "MessageLogEntry::text",
                    length,
                });
            }
            let text = self.take(length)?.to_vec();
            let unit_object_index = match self.object_ref(&[SaveObjectKind::UnitInfo])? {
                ObjRef::Null => 0,
                ObjRef::Existing(index) => index,
                ObjRef::New(index) => {
                    self.read_unit(index, 0)?;
                    index
                }
            };
            entries.push(MessageLogEntry {
                text,
                unit_object_index,
                unit: None,
                point: self.point()?,
                is_alert_message: self.bool()?,
                id: self.u16()?,
            });
        }
        Ok(entries)
    }
    pub(crate) fn read_ai_player(&mut self) -> Result<AiPlayerState> {
        let player_team = self.u16()?;
        let strategy = self.u8()?;
        let unused_v70 = self.i16()?;
        let greenhouse_ratio = self.i16()?;
        let minefield_density = self.i16()?;
        let target_team_v70 = self.i16()?;
        let spotted_count = usize::from(self.u16()?);
        let mut spotted_units = Vec::with_capacity(spotted_count.min(4096));
        for _ in 0..spotted_count {
            let unit_object_index = match self.object_ref(&[SaveObjectKind::UnitInfo])? {
                ObjRef::Null => 0,
                ObjRef::Existing(index) => index,
                ObjRef::New(index) => {
                    self.read_unit(index, 0)?;
                    index
                }
            };
            spotted_units.push(SpottedUnit {
                unit_object_index,
                unit: None,
                team: self.u16()?,
                visible_to_team: self.bool()?,
                last_position: self.point()?,
            });
        }
        let has_info_map = self.u16()?;
        let info_map = if has_info_map != 0 {
            Some(Box::new(self.bytes::<MAP_TILES>()?))
        } else {
            None
        };
        let has_mine_map = self.u16()?;
        let mine_map = if has_mine_map != 0 {
            Some(Box::new(self.bytes::<MAP_TILES>()?.map(|byte| byte as i8)))
        } else {
            None
        };
        Ok(AiPlayerState {
            player_team,
            strategy,
            unused_v70,
            greenhouse_ratio,
            minefield_density,
            target_team_v70,
            spotted_units,
            info_map,
            mine_map,
            target_location: self.point()?,
        })
    }
    pub(crate) fn parse(mut self) -> Result<SaveFile> {
        let version = self.u16()?;
        if version != SAVE_VERSION_V70 {
            return Err(SaveError::UnknownVersion(version));
        }
        let save_game_type: FileType = self.enum_u8("FileType")?;
        let save_name = self.bytes::<30>()?;
        let world: Planet = self.enum_u8("Planet")?;
        let mission_index = self.u16()?;
        let mut team_names = [[0u8; 30]; 4];
        for name in team_names.iter_mut() {
            *name = self.bytes::<30>()?;
        }
        let mut team_type = [TeamKind::None; 5];
        for slot in team_type.iter_mut() {
            *slot = self.enum_u8("TeamKind")?;
        }
        let mut team_clan = [TeamClan::Random; 5];
        for slot in team_clan.iter_mut() {
            *slot = self.enum_u8("TeamClan")?;
        }
        let rng_seed = self.u32()?;
        let opponent: Opponent = self.enum_u8("Opponent")?;
        let turn_timer_time = self.u16()?;
        let endturn_time = self.u16()?;
        let play_mode: PlayMode = self.enum_u8("PlayMode")?;
        let ini_options = IniOptions {
            world: self.i32()?,
            turn_timer: self.i32()?,
            endturn: self.i32()?,
            start_gold: self.i32()?,
            play_mode: self.enum_i32("PlayMode", |value| PlayMode::try_from(value as u8).ok())?,
            victory_type: self.enum_i32("VictoryType", |value| {
                VictoryType::try_from(value as u8).ok()
            })?,
            victory_limit: self.i32()?,
            opponent: self.enum_i32("Opponent", |value| Opponent::try_from(value as u8).ok())?,
            raw_resource: self.i32()?,
            fuel_resource: self.i32()?,
            gold_resource: self.i32()?,
            alien_derelicts: self.i32()?,
        };
        let header = SaveFormatHeader {
            version,
            save_game_type,
            save_name,
            world,
            mission_index,
            team_names,
            team_type,
            team_clan,
            rng_seed,
            opponent,
            turn_timer_time,
            endturn_time,
            play_mode,
        };

        let surface_map = self.bytes::<MAP_TILES>()?;
        let cargo_map = self.u16_array::<MAP_TILES>()?;

        let mut teams: [TeamInfo; SAVE_TEAM_COUNT] = Default::default();
        let mut team_ui: [TeamInfoUi; SAVE_TEAM_COUNT] = Default::default();
        let mut team_gold_spent_raw = [0i16; SAVE_TEAM_COUNT];
        for index in 0..SAVE_TEAM_COUNT {
            let (info, ui, raw) = self.read_team_info()?;
            teams[index] = info;
            team_ui[index] = ui;
            team_gold_spent_raw[index] = raw;
        }

        let game = GameManagerState {
            active_turn_team: TeamId(self.u8()?),
            player_team: TeamId(self.u8()?),
            turn_counter: self.i32()?,
            game_state: self.enum_u16("GameStateType")?,
            turn_timer: self.u16()?,
        };
        let ini_preferences = IniPreferences {
            effects: self.i32()?,
            click_scroll: self.i32()?,
            quick_scroll: self.i32()?,
            fast_movement: self.i32()?,
            follow_unit: self.i32()?,
            auto_select: self.i32()?,
            enemy_halt: self.i32()?,
        };

        let mut team_units: [SaveTeamUnits; SAVE_TEAM_COUNT] =
            std::array::from_fn(|_| SaveTeamUnits {
                gold: 0,
                base_values: std::array::from_fn(|_| SavedUnitValues {
                    object_index: 0,
                    values: UnitValues::new(),
                }),
                current_values: std::array::from_fn(|_| SavedUnitValues {
                    object_index: 0,
                    values: UnitValues::new(),
                }),
                complexes: Vec::new(),
            });
        for slot in team_units.iter_mut() {
            *slot = self.read_team_units()?;
        }

        let mut unit_lists: [Vec<u16>; UNIT_LIST_COUNT] = Default::default();
        for (index, kind) in UnitListKind::ALL.iter().enumerate() {
            let list = self.read_unit_list()?;
            // The list the unit landed in is reflected in its `unit_list`.
            for object_index in &list {
                if let Some(position) = self
                    .units
                    .iter()
                    .position(|unit| unit.object_index == *object_index)
                {
                    self.units[position].info.unit_list = *kind;
                }
            }
            unit_lists[index] = list;
        }

        let unit_hash = self.read_unit_hash()?;
        let map_hash = self.read_map_hash()?;

        let mut heat_maps: [Option<Box<HeatMap>>; SAVE_TEAM_COUNT] = Default::default();
        for index in 0..SAVE_TEAM_COUNT {
            if teams[index].team_type == TeamKind::None {
                continue;
            }
            heat_maps[index] = Some(Box::new(self.read_heat_map()?));
        }

        let mut message_logs: [Vec<MessageLogEntry>; SAVE_TEAM_COUNT] = Default::default();
        for logs in message_logs.iter_mut() {
            *logs = self.read_message_logs()?;
        }

        let mut ai_players: [Option<Box<AiPlayerState>>; SAVE_TEAM_COUNT] = Default::default();
        for index in 0..SAVE_TEAM_COUNT {
            if teams[index].team_type == TeamKind::Computer {
                ai_players[index] = Some(Box::new(self.read_ai_player()?));
            }
        }

        if self.pos != self.data.len() {
            return Err(SaveError::TrailingBytes(self.data.len() - self.pos));
        }

        // Sort by object number (for binary search on write).
        self.units.sort_by_key(|unit| unit.object_index);
        // Resolution of parent/enemy references and objects in logs/AI.
        let mut ids: Vec<(u16, UnitId)> = self
            .units
            .iter()
            .map(|unit| (unit.object_index, unit.info.id))
            .collect();
        ids.sort_by_key(|(object_index, _)| *object_index);
        let resolve = |object_index: u16, ids: &[(u16, UnitId)]| -> Option<UnitId> {
            if object_index == 0 {
                None
            } else {
                ids.binary_search_by_key(&object_index, |(index, _)| *index)
                    .ok()
                    .map(|position| ids[position].1)
            }
        };
        for unit in self.units.iter_mut() {
            let parent = resolve(unit.parent_object_index, &ids);
            let enemy = resolve(unit.enemy_object_index, &ids);
            unit.info.parent_unit = parent;
            unit.info.enemy_unit = enemy;
        }
        for logs in message_logs.iter_mut() {
            for entry in logs.iter_mut() {
                entry.unit = resolve(entry.unit_object_index, &ids);
            }
        }
        for ai in ai_players.iter_mut().flatten() {
            for spotted in ai.spotted_units.iter_mut() {
                spotted.unit = resolve(spotted.unit_object_index, &ids);
            }
        }

        Ok(SaveFile {
            header,
            ini_options,
            ini_preferences,
            surface_map,
            cargo_map,
            teams,
            team_ui,
            team_gold_spent_raw,
            game,
            team_units,
            unit_lists,
            units: self.units,
            unit_hash,
            map_hash,
            heat_maps,
            message_logs,
            ai_players,
        })
    }
}
