//! V70 full file writing.
//! Split from `save` under HR-2.2; behaviour-neutral.

use super::*;

impl Writer {
    pub(crate) fn write(save: &SaveFile) -> Result<Vec<u8>> {
        let mut writer = Writer::new();
        writer.write_body(save)?;
        Ok(writer.out)
    }
    pub(crate) fn write_body(&mut self, save: &SaveFile) -> Result<()> {
        // --- header ---
        self.u16(SAVE_VERSION_V70);
        self.u8(save.header.save_game_type as u8);
        self.bytes(&save.header.save_name);
        self.u8(save.header.world as u8);
        self.u16(save.header.mission_index);
        for name in &save.header.team_names {
            self.bytes(name);
        }
        for team_type in save.header.team_type {
            self.u8(team_type as u8);
        }
        for team_clan in save.header.team_clan {
            self.u8(team_clan as u8);
        }
        self.u32(save.header.rng_seed);
        self.i8(save.header.opponent as i8);
        self.u16(save.header.turn_timer_time);
        self.u16(save.header.endturn_time);
        self.i8(save.header.play_mode as i8);

        // --- IniOptions ---
        self.i32(save.ini_options.world);
        self.i32(save.ini_options.turn_timer);
        self.i32(save.ini_options.endturn);
        self.i32(save.ini_options.start_gold);
        self.i32(i32::from(save.ini_options.play_mode as u8));
        self.i32(i32::from(save.ini_options.victory_type as u8));
        self.i32(save.ini_options.victory_limit);
        self.i32(i32::from(save.ini_options.opponent as u8));
        self.i32(save.ini_options.raw_resource);
        self.i32(save.ini_options.fuel_resource);
        self.i32(save.ini_options.gold_resource);
        self.i32(save.ini_options.alien_derelicts);

        // --- maps ---
        self.bytes(&save.surface_map);
        for entry in &save.cargo_map {
            self.u16(*entry);
        }

        // --- TeamInfo × 4 ---
        for index in 0..SAVE_TEAM_COUNT {
            let info = &save.teams[index];
            let ui = &save.team_ui[index];
            for marker in ui.markers {
                self.point(marker);
            }
            self.u8(info.team_type as u8);
            self.bool(info.finished_turn);
            self.u8(info.team_clan as u8);
            for topic in info.research_topics {
                self.u32(topic.research_level);
                self.u32(topic.turns_to_complete);
                self.u32(topic.allocation);
            }
            self.u32(info.team_points);
            self.u16(info.number_of_objects_created);
            for counter in info.team_unit_counters {
                self.u8(counter as u8);
            }
            for location in ui.screen_locations {
                self.i8(location.x);
                self.i8(location.y);
            }
            for value in info.score_graph {
                self.i16(value);
            }
            self.u16(ui.selected_unit.unwrap_or(0xFFFF));
            self.u16(ui.zoom_level);
            self.point(ui.camera_position);
            for button in ui.display_buttons {
                self.i8(button);
            }
            self.i16(info.stats_factories_built);
            self.i16(info.stats_mines_built);
            self.i16(info.stats_buildings_built);
            self.i16(info.stats_units_built);
            for value in info.casualties {
                self.u16(value as u16);
            }
            self.i16(save.team_gold_spent_raw[index]);
        }

        // --- GameManagerState ---
        self.u8(save.game.active_turn_team.0);
        self.u8(save.game.player_team.0);
        self.i32(save.game.turn_counter);
        self.u16(save.game.game_state as u16);
        self.u16(save.game.turn_timer);

        // --- IniPreferences ---
        self.i32(save.ini_preferences.effects);
        self.i32(save.ini_preferences.click_scroll);
        self.i32(save.ini_preferences.quick_scroll);
        self.i32(save.ini_preferences.fast_movement);
        self.i32(save.ini_preferences.follow_unit);
        self.i32(save.ini_preferences.auto_select);
        self.i32(save.ini_preferences.enemy_halt);

        // --- TeamUnits × 4 ---
        for team in &save.team_units {
            self.u16(team.gold);
            for slot in &team.base_values {
                self.write_unit_values_slot(slot)?;
            }
            for slot in &team.current_values {
                self.write_unit_values_slot(slot)?;
            }
            self.u16(team.complexes.len() as u16);
            for slot in &team.complexes {
                self.write_complex_slot(slot)?;
            }
        }

        // --- unit lists, hashes ---
        let mut all: Vec<&SaveUnit> = save.units.iter().collect();
        all.sort_by_key(|unit| unit.object_index);
        for list in &save.unit_lists {
            self.write_unit_list(list, &all)?;
        }
        self.write_unit_like_hash(&save.unit_hash, &all)?;
        self.write_map_hash(&save.map_hash, &all)?;

        // --- heat maps ---
        for index in 0..SAVE_TEAM_COUNT {
            let Some(heat_map) = save.heat_maps[index].as_deref() else {
                continue;
            };
            self.bytes(&heat_map.complete.map(|value| value as u8));
            self.bytes(&heat_map.stealth_sea.map(|value| value as u8));
            self.bytes(&heat_map.stealth_land.map(|value| value as u8));
        }

        // --- message logs ---
        for logs in &save.message_logs {
            self.u16(logs.len() as u16);
            for entry in logs {
                self.u16(entry.text.len() as u16);
                self.bytes(&entry.text);
                self.write_unit_ref(entry.unit_object_index, &all, 0)?;
                self.point(entry.point);
                self.bool(entry.is_alert_message);
                self.u16(entry.id);
            }
        }

        // --- AI ---
        for ai in &save.ai_players {
            let Some(ai) = ai.as_deref() else {
                continue;
            };
            self.u16(ai.player_team);
            self.u8(ai.strategy);
            self.i16(ai.unused_v70);
            self.i16(ai.greenhouse_ratio);
            self.i16(ai.minefield_density);
            self.i16(ai.target_team_v70);
            self.u16(ai.spotted_units.len() as u16);
            for spotted in &ai.spotted_units {
                self.write_unit_ref(spotted.unit_object_index, &all, 0)?;
                self.u16(spotted.team);
                self.bool(spotted.visible_to_team);
                self.point(spotted.last_position);
            }
            self.u16(u16::from(ai.info_map.is_some()));
            if let Some(info_map) = ai.info_map.as_deref() {
                self.bytes(info_map);
            }
            self.u16(u16::from(ai.mine_map.is_some()));
            if let Some(mine_map) = ai.mine_map.as_deref() {
                self.bytes(&mine_map.map(|value| value as u8));
            }
            self.point(ai.target_location);
        }

        Ok(())
    }
}
