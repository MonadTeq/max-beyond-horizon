//! Construction of the game state and V70 save loading.
//! Split from `game` under HR-2.2; behaviour-neutral.

use super::*;

impl GameState {
    /// Empty game: default map, `None` teams, tick 0.
    pub fn new() -> Self {
        let mut teams = std::array::from_fn(|_| TeamInfo::new());
        for team in teams.iter_mut() {
            team.team_type = TeamKind::None;
        }
        let team_units = std::array::from_fn(|_| TeamUnits::new());
        // Empty game for unit tests: the surface is `LAND`, otherwise no
        // ground unit could move (the real map comes from
        // `setup::generate_map` and replaces it entirely).
        let mut map = Map::new();
        for y in 0..crate::geo::MAP_HEIGHT {
            for x in 0..crate::geo::MAP_WIDTH {
                map.surface.set(x, y, Surface::LAND);
            }
        }
        Self {
            map,
            teams,
            team_units,
            rng: Randomizer::new(0),
            units: Vec::new(),
            presentations: Vec::new(),
            free_slots: Vec::new(),
            unit_hash: UnitHash::new(HASH_UNIT_HASH_SIZE),
            order_data: Vec::new(),
            lists: std::array::from_fn(|_| Vec::new()),
            map_hash: MapHash::for_standard_map(),
            unit_group: Vec::new(),
            groups: Vec::new(),
            last_group_leader: None,
            path_requests: std::collections::VecDeque::new(),
            delayed_attack_targets: std::array::from_fn(|_| Vec::new()),
            delayed_reactions_team: TeamId::RED,
            game_state: GameStateType::InGame,
            play_mode: PlayMode::TurnBased,
            turn_counter: 0,
            round_team: 0,
            active_turn_team: TeamId::RED,
            player_team: TeamId::RED,
            update_flag: false,
            unit_id_counter: INITIAL_UNIT_ID_COUNTER,
            live_attack_counter: 0,
            orders_pending: false,
            combat_effects_active: false,
            bob_effect_quota: 5,
            reset_bob_state: false,
            pending_attacks: Vec::new(),
            pending_air_group_leader: None,
            unit_events: Vec::new(),
            live_attacks: Vec::new(),
            delayed_reactions_pending: false,
            production_events: Vec::new(),
            research_events: Vec::new(),
            industry_message: None,
            unit_sounds: Vec::new(),
            spotted_reports: Vec::new(),
            sabotage_reports: Vec::new(),
            sabotage_failures: Vec::new(),
            combat_notices: Vec::new(),
            reaction_fire_reports: Vec::new(),
            submarine_spotted_reports: Vec::new(),
            gold_earned_reports: Vec::new(),
            ammo_low_reports: Vec::new(),
            enemy_ecosphere_reports: Vec::new(),
            closing_turn: None,
            movement_budget: std::collections::BTreeMap::new(),
            fast_movement: false,
            turn_indices: [0; TEAM_SLOTS],
            next_turn_indices: [0; TEAM_SLOTS],
            team_data_crc16: [0; TEAM_SLOTS],
            frame_sync_counter: [0; TEAM_SLOTS],
            frame_sync_counter2: [0; TEAM_SLOTS],
            state_sync_indices: [0; TEAM_SLOTS],
            state_sync_receiving_indices: [0; TEAM_SLOTS],
            state_sync_unit_ids: std::array::from_fn(|_| Vec::new()),
            chat_log: Vec::new(),
            mission_supplies: std::array::from_fn(|_| None),
            units_active: [None; TEAM_SLOTS],
            network_game: true,
            settings_effects: false,
            disable_fire: false,
            real_time: false,
            enemy_halt: false,
            commands: CommandQueue::new(),
            slot_drivers: [SlotDriver::Builtin; TEAM_SLOTS],
            builtin_fallback: [false; TEAM_SLOTS],
            ai: crate::ai::AiState::new(),
            save_meta: crate::save_write::SaveMeta::default(),
            // `settings.cpp` defaults: generic custom game, duration, limit 50.
            mission_index: 0,
            mission_category: crate::victory::MissionCategory::Custom,
            victory_type: VictoryType::Duration,
            victory_limit: 50,
        }
    }
    /// A game with a map and a set of teams (`TeamKind` per playing team).
    pub fn with_setup(map: Map, team_kinds: [TeamKind; PLAYER_TEAM_COUNT]) -> Self {
        let mut state = Self::new();
        state.map = map;
        for (index, kind) in team_kinds.iter().enumerate() {
            state.teams[index].team_type = *kind;
            state.team_units[index] = TeamUnits::with_clan(crate::enums::TeamClan::Random);
        }
        state.teams[PLAYER_TEAM_COUNT].team_type = TeamKind::Computer;
        // `ResourceManager_InitClanUnitValues` (`resource_manager.cpp:1275-1277`):
        // the derelict team (`PLAYER_TEAM_ALIEN`) always gets `TEAM_CLAN_THE_CHOSEN`
        // regardless of the menu settings — alien units from the debris use it.
        state.teams[PLAYER_TEAM_COUNT].team_clan = crate::enums::TeamClan::TheChosen;
        state.team_units[PLAYER_TEAM_COUNT] =
            TeamUnits::with_clan(crate::enums::TeamClan::TheChosen);
        state
    }
    // -----------------------------------------------------------------------
    // V70 save loading (P7): normalizations of `saveload.cpp` / `unitinfo.cpp`
    // -----------------------------------------------------------------------

    /// A game from a V70 save: [`Self::new`] + [`Self::load_state`].
    pub fn from_save(save: &crate::save::SaveFile) -> Self {
        let mut state = Self::new();
        state.load_state(save);
        state
    }
    /// Applies a parsed V70 save to the state, **with the C++ normalizations**,
    /// so that the loaded game can be ticked immediately.
    ///
    /// # Port of `SaveLoad_LoadFormatV70` (`saveload.cpp:756`) and
    /// `UnitInfo::FileLoad` (`unitinfo.cpp:2489`)
    ///
    /// 1. `UnitsManager_UnitIdCounter = PLAYER_TEAM_MAX << 13`
    ///    (`saveload.cpp:834`) — new ids do not overlap the V70 range.
    /// 2. `unit.movement_wait_count = 0` (the `FileLoad` V70 branch).
    /// 3. `unit.ai_state_bits &= ~(AI_STATE_MOVE_FINISHED_REMINDER |
    ///    AI_STATE_RETREAT_REMINDER)` (`unitinfo.cpp:2512`) — AI reminders
    ///    live only in the current process and are not carried into the save.
    /// 4. `build_rate == 0 → 1` (`unitinfo.cpp:2514`).
    /// 5. `state ∈ {NEW_ORDER, MOVE_GETTING_PATH, ISSUING_PATH, IN_TRANSITION,
    ///    IN_PROGRESS} → EXECUTING_ORDER` (`unitinfo.cpp:2527`): after loading
    ///    there are no unfinished transitions.
    /// 6. `HeatMap::LoadV70` — negative cell values are clamped to 0
    ///    (`heatmap.cpp:212`) for teams with `team_type != NONE`.
    /// 7. `stats_gold_spent_on_upgrades` — clamped ≥ 0 (`save.rs` does this when
    ///    parsing, `read_team_info`).
    /// 8. `TeamUnits` and `TeamInfo` are transferred as is (`TeamUnits::FileLoad`).
    ///
    /// # Intentional divergences
    ///
    /// * `Randomizer` is not serialized in V70: C++ reads the header's `rng_seed`
    ///   only for the lobby and does **not** touch the RNG state on load
    ///   (`saveload.cpp:776`, `Randomizer_SetSeed` is called only at game
    ///   start). For "load → tick" determinism the stream here
    ///   is re-seeded with `header.rng_seed`.
    /// * `Hash_MapHash`/`Hash_UnitHash` are not copied from the file as objects: they
    ///   are rebuilt from lists and ids (insertion order — file order).
    /// * `MessageLog`, `selected_unit`, camera/zoom and other UI fields are outside
    ///   `max_core` (state-model §6).
    pub(crate) fn load_state(&mut self, save: &crate::save::SaveFile) {
        use crate::enums::{AI_STATE_MOVE_FINISHED_REMINDER, AI_STATE_RETREAT_REMINDER};

        // --- map and game header ---
        self.map = Map::from_parts(save.surface(), save.resource_map());
        self.mission_index = save.header.mission_index;
        self.mission_category =
            crate::victory::MissionCategory::from_file_type(save.header.save_game_type);
        self.play_mode = save.header.play_mode;
        self.victory_type = save.ini_options.victory_type;
        self.victory_limit = save.ini_options.victory_limit;
        // Settings/UI fields/logs and AI V70 fields — for 1:1 save writing (P3).
        self.save_meta = crate::save_write::SaveMeta::from_save(save);

        // --- global game state ---
        self.game_state = save.game.game_state;
        self.turn_counter = save.game.turn_counter;
        self.active_turn_team = save.game.active_turn_team;
        self.player_team = save.game.player_team;
        // The round cursor is not stored in V70: a loaded match resumes at the
        // saved `active_turn_team` ([`Self::resume_round`], the
        // `GAME_STATE_10_LOAD_GAME` entry); a plain round start would begin at
        // `PLAYER_TEAM_RED`.
        self.round_team = 0;
        // V70 does not store the RNG state (see "Intentional divergences").
        self.rng = Randomizer::new(save.header.rng_seed);
        self.unit_id_counter = INITIAL_UNIT_ID_COUNTER;
        self.live_attack_counter = 0;
        self.orders_pending = false;
        self.combat_effects_active = false;
        self.delayed_reactions_pending = false;
        self.pending_attacks.clear();
        self.pending_air_group_leader = None;
        self.unit_events.clear();
        self.live_attacks.clear();
        self.spotted_reports.clear();
        self.sabotage_reports.clear();
        self.sabotage_failures.clear();
        self.reaction_fire_reports.clear();
        self.submarine_spotted_reports.clear();
        self.gold_earned_reports.clear();
        self.ammo_low_reports.clear();
        self.enemy_ecosphere_reports.clear();
        self.path_requests.clear();
        self.chat_log.clear();
        for targets in &mut self.delayed_attack_targets {
            targets.clear();
        }
        self.delayed_reactions_team = TeamId::RED;
        self.units_active = [None; TEAM_SLOTS];
        self.turn_indices = [0; TEAM_SLOTS];
        self.next_turn_indices = [0; TEAM_SLOTS];
        self.team_data_crc16 = [0; TEAM_SLOTS];
        self.frame_sync_counter = [0; TEAM_SLOTS];
        self.frame_sync_counter2 = [0; TEAM_SLOTS];
        self.state_sync_indices = [0; TEAM_SLOTS];
        self.state_sync_receiving_indices = [0; TEAM_SLOTS];
        for ids in &mut self.state_sync_unit_ids {
            ids.clear();
        }
        self.commands = CommandQueue::new();

        // --- teams: TeamInfo × 4 from the file, ALIEN is a service slot ---
        for team in 0..crate::save::SAVE_TEAM_COUNT {
            self.teams[team] = save.teams[team].clone();
        }
        self.teams[PLAYER_TEAM_COUNT].team_type = TeamKind::Computer;
        self.teams[PLAYER_TEAM_COUNT].team_clan = save.header.team_clan[PLAYER_TEAM_COUNT];

        // --- TeamUnits × 4 from the file; ALIEN — the service derelict team ---
        let saved_team_units = save.team_units();
        self.team_units[..crate::save::SAVE_TEAM_COUNT]
            .clone_from_slice(&saved_team_units[..crate::save::SAVE_TEAM_COUNT]);
        // The save has no derelict `TeamUnits`: C++ `GameManager_InitUnitsAndGameState`
        // initializes all five teams (`ResourceManager_InitClanUnitValues`, where
        // `PLAYER_TEAM_ALIEN` is `TEAM_CLAN_THE_CHOSEN`) before the file is loaded.
        self.team_units[PLAYER_TEAM_COUNT] =
            TeamUnits::with_clan(crate::enums::TeamClan::TheChosen);

        // --- units ---
        self.units.clear();
        self.presentations.clear();
        self.free_slots.clear();
        self.order_data.clear();
        self.unit_group.clear();
        self.groups.clear();
        self.last_group_leader = None;
        self.lists = std::array::from_fn(|_| Vec::new());
        self.unit_hash = UnitHash::new(HASH_UNIT_HASH_SIZE);

        let mut object_ids: Vec<(u16, UnitId)> = Vec::with_capacity(save.units.len());

        for saved in &save.units {
            let mut unit = saved.info.clone();

            // `UnitInfo::FileLoad` (V70 branch) + normalizations.
            unit.movement_wait_count = 0;
            unit.ai_state_bits &= !(AI_STATE_MOVE_FINISHED_REMINDER | AI_STATE_RETREAT_REMINDER);
            if unit.build_rate == 0 {
                unit.build_rate = 1;
            }
            if matches!(
                unit.state,
                UnitOrderState::NewOrder
                    | UnitOrderState::MoveGettingPath
                    | UnitOrderState::IssuingPath
                    | UnitOrderState::InTransition
                    | UnitOrderState::InProgress
            ) {
                unit.state = UnitOrderState::ExecutingOrder;
            }
            // A save written before the `DeployUnit` complex fix can carry a complex
            // pointer on a mobile unit: the port used to copy the factory's complex
            // onto every produced unit, while the oracle's `UnitInfo::UnitInfo` attaches
            // one only to a complex member (`unitinfo.cpp:316-318`) and
            // `UnitsManager_DeployUnit` ignores its complex argument
            // (`units_manager.cpp:2354`). Repair that port-only state on load so the
            // x-fer menu again compares a mobile receiver as complex-less.
            if unit.complex.is_some() && !unit.is_complex_member() {
                if let Some(complex) = unit.complex {
                    if let Some(team_units) = self.team_units.get_mut(unit.team.0 as usize) {
                        let empty = team_units
                            .get_complex_mut(complex)
                            .is_some_and(|target| target.shrink());
                        if empty {
                            team_units.remove_complex(complex);
                        }
                    }
                }
                unit.complex = None;
            }

            // References are resolved in a second pass by object number.
            unit.parent_unit = None;
            unit.enemy_unit = None;

            let slot = self.units.len();
            object_ids.push((saved.object_index, unit.id));
            self.units.push(Some(unit.clone()));
            // Presentation of the V70 object — parallel to the slot (F5.3/B).
            self.presentations.push(Some(saved.presentation.clone()));
            self.order_data.push(OrderData {
                move_to: saved.info.target_grid,
                fire_on: Point::ZERO,
            });
            self.unit_group.push(None);
            self.unit_hash.push_at(u32::from(unit.id.0), slot as u16);
        }

        object_ids.sort_by_key(|(object_index, _)| *object_index);
        let resolve = |object_index: u16| -> Option<UnitId> {
            object_ids
                .binary_search_by_key(&object_index, |entry| entry.0)
                .ok()
                .map(|index| object_ids[index].1)
        };

        for (index, saved) in save.units.iter().enumerate() {
            let Some(entry) = self.units.get_mut(index) else {
                continue;
            };
            let Some(unit) = entry.as_mut() else { continue };

            unit.parent_unit = if saved.parent_object_index == 0 {
                None
            } else {
                resolve(saved.parent_object_index)
            };
            unit.enemy_unit = if saved.enemy_object_index == 0 {
                None
            } else {
                resolve(saved.enemy_object_index)
            };
        }

        // Five lists — in file order (`SmartList_UnitInfo_FileLoad`).
        for kind in UnitListKind::ALL {
            let mut members = Vec::new();
            for &object_index in save.unit_list(kind) {
                if let Some(id) = resolve(object_index) {
                    members.push(id);
                }
            }
            for &id in &members {
                if let Some(unit) = self.unit_mut(id) {
                    unit.unit_list = kind;
                }
            }
            self.lists[kind.index()] = members;
        }

        // `Hash_MapHash` — from the file (bucket/cell/unit order is preserved).
        self.map_hash = MapHash::for_standard_map();
        for bucket in save.map_hash.buckets() {
            for object in bucket {
                let mut units = Vec::with_capacity(object.units.len());
                for &object_index in &object.units {
                    if let Some(id) = resolve(object_index) {
                        units.push(id);
                    }
                }
                if !units.is_empty() {
                    self.map_hash
                        .bucket_mut(object.x, object.y)
                        .push(crate::hash::MapHashObject {
                            x: object.x,
                            y: object.y,
                            units,
                        });
                }
            }
        }
        // Safety net: a unit absent from the rebuilt hash is added by
        // its cell (otherwise `Access_*` would "not see" it).
        for id in self.snapshot_unit_ids() {
            let Some(unit) = self.unit(id) else { continue };
            let present = self
                .units_at_opt(unit.grid)
                .is_some_and(|ids| ids.contains(&id));
            if !present {
                self.map_hash_add(id, unit.grid, unit.flags);
            }
        }

        // Load repair for port-only residue: an idle builder (human or AI) can
        // keep the tape/cones/slab of an aborted site because the V70 save stores
        // no task list that would clear it. The same cleanup runs for an AI team
        // after `Ai_BeginTurn` rebuilds its tasks; here it covers every team
        // (`save8.dta` human engineers 135/132).
        for team in 0..PLAYER_TEAM_COUNT {
            crate::production::clear_orphaned_construction_sites(self, TeamId(team as u8));
        }

        // --- heat maps: `HeatMap::LoadV70` with negative clamping ---
        for team in 0..PLAYER_TEAM_COUNT {
            let Some(saved) = save.heat_maps[team].as_deref() else {
                continue;
            };
            self.ai.heat_maps[team].load_v70(
                &saved.complete,
                &saved.stealth_sea,
                &saved.stealth_land,
            );
        }

        // --- AI state: `Ai_FileLoad` (`ai.cpp:164`, `saveload.cpp:1046`) ---
        //
        // `AiPlayer::FileSave` (`aiplayer.cpp:4091`) writes no task lists and no
        // `need_init`; C++ `Ai_FileLoad` therefore calls `Ai_Init` first, and the
        // loaded team gets `need_init = true` (`AiPlayer::Init`, `aiplayer.cpp:2902`)
        // so that its first `Ai_BeginTurn` rebuilds the tasks (`aiplayer.cpp:2242`).
        // The port restores the `AiPlayer` fields here and leaves `need_init` set;
        // the weight tables are rebuilt for the save's opponent here and may be
        // re-targeted to the setup screen's value by `GameUniverse::ai_file_load`
        // (`saveload.cpp:810-821` restores the pre-load settings for missions).
        self.ai.task_manager = crate::ai::TaskManager::new();
        self.ai.reaction_state = crate::ai::AiReactionState::Idle;
        let opponent = save.ini_options.opponent as u8;
        for team in 0..PLAYER_TEAM_COUNT {
            let mut player = crate::ai::AiPlayer::new(TeamId(team as u8));

            if let Some(saved) = save.ai_players[team].as_deref() {
                player.strategy = crate::enums::AiStrategy::try_from(saved.strategy)
                    .unwrap_or(crate::enums::AiStrategy::Random);
                player.greenhouse_ratio = saved.greenhouse_ratio;
                player.minefield_density = saved.minefield_density;
                player.target_location = saved.target_location;
                player.spotted_units = saved
                    .spotted_units
                    .iter()
                    .filter_map(|spotted| {
                        let unit = spotted.unit?;
                        Some(crate::ai::SpottedUnit {
                            unit: Some(unit),
                            task: None,
                            team: TeamId(team as u8),
                            last_position: spotted.last_position,
                            visible_to_team: spotted.visible_to_team,
                        })
                    })
                    .collect();
                if let Some(map) = saved.info_map.as_deref() {
                    player.info_map = map.to_vec();
                }
                if let Some(map) = saved.mine_map.as_deref() {
                    player.mine_map = map.to_vec();
                }
            }

            // `AiPlayer::Init` weight-table block — the opponent is the settings
            // value the file load restores (`saveload.cpp:798`, `:810-821`).
            player.init_weight_tables(opponent);
            player.need_init = true;
            player.tasks_pending = true;

            self.ai.players[team] = player;
        }
    }
}
