//! Assembling a `SaveFile` from live state.
//! Split from `save_write` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Assembling SaveFile
// ---------------------------------------------------------------------------

/// Assembles the V70 representation of live state.
///
/// All objects are renumbered in the C++ writer's traversal order (see the module
/// documentation), so a reference save loaded and immediately written
/// comes out byte-identical (see `tests/save_write.rs`).
pub(crate) fn build_save_file(state: &GameState) -> SaveFile {
    let meta = &state.save_meta;
    let mut layout = Layout::new();

    // --- 1. TeamUnits × 4: values and complexes ---
    let mut team_units: [SaveTeamUnits; SAVE_TEAM_COUNT] = std::array::from_fn(|_| SaveTeamUnits {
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

    for team in 0..SAVE_TEAM_COUNT {
        let units = &state.team_units[team];
        let mut base_values: [SavedUnitValues; UNIT_COUNT] =
            std::array::from_fn(|_| SavedUnitValues {
                object_index: 0,
                values: UnitValues::new(),
            });
        let mut current_values: [SavedUnitValues; UNIT_COUNT] =
            std::array::from_fn(|_| SavedUnitValues {
                object_index: 0,
                values: UnitValues::new(),
            });

        // C++ `TeamUnits::FileSave` writes **all base** values first, then
        // all current ones — object numbers are assigned in this same order.
        let mut base_index: [u16; UNIT_COUNT] = [0; UNIT_COUNT];
        for unit_type in 0..UNIT_COUNT {
            base_index[unit_type] = layout.object(ObjectKey::TeamValues {
                team: team as u8,
                base: true,
                unit_type: unit_type as u16,
            });
            base_values[unit_type] = SavedUnitValues {
                object_index: base_index[unit_type],
                values: units.base_values[unit_type],
            };
        }

        for unit_type in 0..UNIT_COUNT {
            // C++ `TeamUnits` holds `UnitValues*`: while there has been no research,
            // current and base are one object. At runtime only values remain,
            // so sharing is restored by equality: an upgrade always
            // changes at least one characteristic (`upgrade_offset_factor`).
            let current_index = if units.current_values[unit_type] == units.base_values[unit_type] {
                base_index[unit_type]
            } else {
                layout.object(ObjectKey::TeamValues {
                    team: team as u8,
                    base: false,
                    unit_type: unit_type as u16,
                })
            };
            current_values[unit_type] = SavedUnitValues {
                object_index: current_index,
                values: units.current_values[unit_type],
            };
        }

        let mut complexes = Vec::with_capacity(units.complexes.len());
        for complex in &units.complexes {
            let index = layout.object(ObjectKey::TeamComplex {
                team: team as u8,
                id: complex.id,
            });
            complexes.push(SavedComplex {
                object_index: index,
                complex: *complex,
            });
        }

        team_units[team] = SaveTeamUnits {
            // V70 writes `signed short`; C++ stores `uint32_t`.
            gold: units.gold as u16,
            base_values,
            current_values,
            complexes,
        };
    }

    // --- 2-3. Units: lists and bodies ---
    let mut units: Vec<SaveUnit> = Vec::with_capacity(state.unit_count());
    let mut unit_lists: [Vec<u16>; 5] = Default::default();

    for kind in UnitListKind::ALL {
        let mut list = Vec::with_capacity(state.unit_list(kind).len());
        for &id in state.unit_list(kind) {
            if let Some(object_index) = walk_unit(state, id, &mut layout, &mut units, 0) {
                list.push(object_index);
            }
        }
        unit_lists[kind.index()] = list;
    }

    // Units that are in no list (for example, just created and
    // not yet added to a list): written as reference 0 they would not get into the lists, but
    // the object must be in the file, otherwise it would be lost.
    for id in state.unit_ids_in_order() {
        walk_unit(state, id, &mut layout, &mut units, 0);
    }

    units.sort_by_key(|unit| unit.object_index);

    // --- UnitHash: bucket order as in the loaded file + new units ---
    //
    // C++ inserts a unit into a bucket on creation (`UnitsManager_DeployUnit`),
    // so the order within a bucket is creation order: it is not derived from
    // ids/lists and is transferred via [`SaveMeta::unit_hash_order`].
    let mut unit_hash: UnitHash<u16> = UnitHash::new(meta.unit_hash_size.max(1));
    let mut hashed: BTreeMap<UnitId, ()> = BTreeMap::new();
    for bucket in &meta.unit_hash_order {
        for &id in bucket {
            let object_index = layout.unit(Some(id));
            if object_index == 0 || hashed.contains_key(&id) {
                continue;
            }
            hashed.insert(id, ());
            unit_hash.push_at(u32::from(id.0), object_index);
        }
    }
    for unit in &units {
        if hashed.contains_key(&unit.info.id) {
            continue;
        }
        hashed.insert(unit.info.id, ());
        unit_hash.push_at(u32::from(unit.info.id.0), unit.object_index);
    }

    // --- MapHash: cell order as in the file + new cells ---
    //
    // Size and x_shift come from [`SaveMeta`]: C++ rehashes on load
    // the table to the map size, so the reference's 512 buckets cannot
    // be restored from runtime. Cells that were in the file are written in the old order with
    // the **current** set of units; cells that appeared in the game — at the end.
    let mut map_hash: MapHash<u16> =
        MapHash::new(meta.map_hash_size.max(crate::hash::HASH_MAP_HASH_SIZE_MIN));
    let mut current_cells: BTreeMap<(u16, u16), Vec<u16>> = BTreeMap::new();
    for object in state.map_hash.iter_objects() {
        let mut mapped = Vec::with_capacity(object.units.len());
        for &id in &object.units {
            let object_index = layout.unit(Some(id));
            if object_index != 0 {
                mapped.push(object_index);
            }
        }
        if mapped.is_empty() {
            continue;
        }
        current_cells.insert((object.x, object.y), mapped);
    }
    for (x, y, _) in &meta.map_hash_cells {
        let Some(mapped) = current_cells.remove(&(*x, *y)) else {
            // The cell became empty — no object in the file (C++ deletes empty ones).
            continue;
        };
        map_hash.bucket_mut(*x, *y).push(MapHashObject {
            x: *x,
            y: *y,
            units: mapped,
        });
    }
    for ((x, y), units) in current_cells {
        map_hash
            .bucket_mut(x, y)
            .push(MapHashObject { x, y, units });
    }

    // --- heat maps × 4 (playing teams only) ---
    let mut heat_maps: [Option<Box<HeatMap>>; SAVE_TEAM_COUNT] = Default::default();
    for team in 0..SAVE_TEAM_COUNT {
        if state.teams[team].team_type == TeamKind::None {
            continue;
        }
        let cells = state.ai.heat_maps[team].cells();
        let mut map = Box::new(HeatMap {
            complete: [0; MAP_TILES],
            stealth_sea: [0; MAP_TILES],
            stealth_land: [0; MAP_TILES],
        });
        for (index, cell) in cells.iter().take(MAP_TILES).enumerate() {
            map.complete[index] = heat_value(cell.complete);
            map.stealth_sea[index] = heat_value(cell.stealth_sea);
            map.stealth_land[index] = heat_value(cell.stealth_land);
        }
        heat_maps[team] = Some(map);
    }

    // --- message logs × 4 ---
    let mut message_logs: [Vec<MessageLogEntry>; SAVE_TEAM_COUNT] =
        std::array::from_fn(|_| Vec::new());
    for (team, logs) in message_logs.iter_mut().enumerate() {
        for entry in &meta.message_logs[team] {
            let mut entry = entry.clone();
            entry.unit_object_index = layout.unit(entry.unit);
            logs.push(entry);
        }
    }

    // --- AiPlayer × 4 (computer teams only) ---
    let mut ai_players: [Option<Box<AiPlayerState>>; SAVE_TEAM_COUNT] = Default::default();
    for team in 0..SAVE_TEAM_COUNT {
        if state.teams[team].team_type != TeamKind::Computer {
            continue;
        }
        let player = &state.ai.players[team];
        let mut spotted_units = Vec::with_capacity(player.spotted_units.len());
        for spotted in &player.spotted_units {
            let Some(unit) = spotted.unit else { continue };
            let object_index = layout.unit(Some(unit));
            if object_index == 0 {
                continue;
            }
            spotted_units.push(SpottedUnit {
                unit_object_index: object_index,
                unit: Some(unit),
                team: u16::from(spotted.team.0),
                visible_to_team: spotted.visible_to_team,
                last_position: spotted.last_position,
            });
        }
        ai_players[team] = Some(Box::new(AiPlayerState {
            player_team: team as u16,
            strategy: player.strategy as u8,
            unused_v70: meta.ai_unused_v70[team],
            greenhouse_ratio: player.greenhouse_ratio,
            minefield_density: player.minefield_density,
            target_team_v70: meta.ai_target_team_v70[team],
            spotted_units,
            info_map: if meta.ai_has_info_map[team] {
                map_bytes(&player.info_map)
            } else {
                None
            },
            mine_map: if meta.ai_has_mine_map[team] {
                mine_map_bytes(&player.mine_map)
            } else {
                None
            },
            target_location: player.target_location,
        }));
    }

    // --- header and settings ---
    let mut team_type = [TeamKind::None; SAVE_TEAM_COUNT + 1];
    let mut team_clan = [TeamClan::Random; SAVE_TEAM_COUNT + 1];
    for team in 0..SAVE_TEAM_COUNT {
        team_type[team] = state.teams[team].team_type;
        team_clan[team] = state.teams[team].team_clan;
    }
    team_type[SAVE_TEAM_COUNT] = meta.alien_team_type;
    team_clan[SAVE_TEAM_COUNT] = meta.alien_team_clan;

    let header = SaveFormatHeader {
        version: crate::save::SAVE_VERSION_V70,
        save_game_type: meta.save_game_type,
        save_name: meta.save_name,
        world: meta.world,
        mission_index: state.mission_index,
        team_names: meta.team_names,
        team_type,
        team_clan,
        rng_seed: meta.rng_seed,
        opponent: meta.opponent,
        turn_timer_time: meta.turn_timer_time,
        endturn_time: meta.endturn_time,
        play_mode: state.play_mode,
    };

    let game = GameManagerState {
        active_turn_team: state.active_turn_team,
        player_team: state.player_team,
        turn_counter: state.turn_counter,
        game_state: state.game_state,
        turn_timer: meta.turn_timer,
    };

    SaveFile {
        header,
        ini_options: meta.ini_options,
        ini_preferences: meta.ini_preferences,
        surface_map: state.map.surface.to_bytes(),
        cargo_map: {
            let mut cargo = [0u16; MAP_TILES];
            for (slot, entry) in cargo.iter_mut().zip(state.map.resources.tiles().iter()) {
                *slot = entry.bits();
            }
            cargo
        },
        teams: std::array::from_fn(|team| state.teams[team].clone()),
        team_ui: meta.team_ui.clone(),
        team_gold_spent_raw: meta.team_gold_spent_raw,
        game,
        team_units,
        unit_lists,
        units,
        unit_hash,
        map_hash,
        heat_maps,
        message_logs,
        ai_players,
    }
}

/// Heat-map cell → the file's `int8_t` (C++ `HeatMap::FileSave` writes
/// the `legacy` value; in memory a cell is `uint32_t`).
pub(crate) fn heat_value(value: u32) -> i8 {
    value.min(i8::MAX as u32) as i8
}

/// `info_map` (112×112) → the file array; a short map is padded
/// `INFO_MAP_NO_INFO` (0).
pub(crate) fn map_bytes(values: &[u8]) -> Option<Box<[u8; MAP_TILES]>> {
    let mut map = Box::new([0u8; MAP_TILES]);
    for (slot, value) in map.iter_mut().zip(values.iter()) {
        *slot = *value;
    }
    Some(map)
}

/// `mine_map` (112×112) → the file array.
pub(crate) fn mine_map_bytes(values: &[i8]) -> Option<Box<[i8; MAP_TILES]>> {
    let mut map = Box::new([0i8; MAP_TILES]);
    for (slot, value) in map.iter_mut().zip(values.iter()) {
        *slot = *value;
    }
    Some(map)
}
