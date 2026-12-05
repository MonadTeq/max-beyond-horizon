//! Save metadata: seed, slot names and the local-game save info.
//!
//! Split from `saveload` under HR-2.2; behaviour-neutral.

use super::*;

/// V70 header seed of a save — C++ `SaveLoadMenu_Save`
/// (`saveloadmenu.cpp:611-619`).
///
/// C++ computes `rng_seed = time(nullptr)` (or `Remote_RngSeed` in a network
/// game) and adds the bytes of the slot's **file name**
/// (`for (i …) rng_seed += file_name[i];`), then writes the value into the header
/// (`saveload.cpp:495`). On load the value seeds the `Randomizer`
/// (`saveload.cpp:776`), so the seed is simulation state, not a cosmetic field.
///
/// **Divergence from C++ (owner decision S1.1).** The wall clock makes a save
/// irreproducible, so the port substitutes the low word of the live
/// `Randomizer` state ([`crate::App::state_ref`] → `rng().state()[0]`) for
/// `time(nullptr)`. The addition of the file-name bytes is unchanged, so two
/// saves of the same state into the same slot write the same seed (QA), while a
/// different game state or slot produces a different one, exactly like the
/// oracle's fresh seed. The value enters the state digest only through the RNG:
/// `SaveMeta::rng_seed` itself is not part of `snapshot_bytes`
/// (`state-model.md` §3.12), the loaded `Randomizer` state is.
pub fn save_seed(file_name: &str, base: u32) -> u32 {
    let mut seed = base;
    for byte in file_name.bytes() {
        seed = seed.wrapping_add(u32::from(byte));
    }
    seed
}

/// `SaveLoad_GetSaveFileInfo` (`saveload.cpp:141`): the slot file exists, parses,
/// and its header `save_name` is reused by the quick save and shown by the caption.
pub(crate) fn slot_save_name(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let save = SaveFile::parse(&bytes).ok()?;
    Some(save.header.save_name())
}

/// Fills [`SaveMeta`] with the settings of a new local match.
///
/// `IniPreferences` defaults — from `SETUP` (as in `SAVE1.CAM`: effects=1,
/// quick_scroll=40, fast_movement=1, enemy_halt=1).
pub fn save_meta_for_local_game(setup: &crate::local::LocalSetup) -> SaveMeta {
    save_meta_for_local_game_with(
        setup,
        &max_core::save::IniPreferences {
            effects: 1,
            click_scroll: 0,
            quick_scroll: 40,
            fast_movement: 1,
            follow_unit: 0,
            auto_select: 0,
            enemy_halt: 1,
        },
    )
}

/// The same, but with the current player settings (`Preferences::to_ini`): they are
/// what goes into `SaveMeta::ini_preferences` of a new match, like `SaveLoad_Save`
/// (`saveload.cpp:547`).
pub fn save_meta_for_local_game_with(
    setup: &crate::local::LocalSetup,
    preferences: &max_core::save::IniPreferences,
) -> SaveMeta {
    let category = if setup.is_hot_seat() {
        MissionCategory::HotSeat
    } else {
        MissionCategory::Custom
    };
    let game_type = match category {
        MissionCategory::HotSeat => max_core::enums::FileType::HotSeat,
        _ => max_core::enums::FileType::Custom,
    };
    let opponent = max_core::enums::Opponent::try_from(setup.opponent)
        .unwrap_or(max_core::enums::Opponent::Average);
    let play_mode = setup.effective_play_mode();
    let mut meta = SaveMeta {
        save_game_type: game_type,
        world: crate::local::planet_for_world(setup.world),
        rng_seed: setup.seed,
        opponent,
        turn_timer_time: setup.timer.min(u32::from(u16::MAX)) as u16,
        endturn_time: setup.endturn.min(u32::from(u16::MAX)) as u16,
        ini_options: max_core::save::IniOptions {
            world: i32::try_from(setup.world.clamp(0, 23)).unwrap_or(0),
            turn_timer: setup.timer.min(i32::MAX as u32) as i32,
            endturn: setup.endturn.min(i32::MAX as u32) as i32,
            start_gold: setup.start_gold.min(i32::MAX as u32) as i32,
            play_mode,
            victory_type: setup.victory_type,
            victory_limit: setup.victory_limit,
            opponent,
            raw_resource: i32::from(setup.raw),
            fuel_resource: i32::from(setup.fuel),
            gold_resource: i32::from(setup.gold),
            alien_derelicts: i32::from(setup.derelicts),
        },
        ini_preferences: *preferences,
        ..SaveMeta::default()
    };

    SaveMeta::set_name(&mut meta.save_name, &setup.player_name);
    for team in 0..4 {
        if setup.team_types[team] == TeamKind::None {
            continue;
        }
        SaveMeta::set_name(
            &mut meta.team_names[team],
            &setup.display_name(max_core::TeamId(team as u8)),
        );
    }
    // Our AI always keeps 112×112 maps (`AiPlayer::new`), so they get into the save —
    // unlike the V70 saves of the DOS original.
    meta.ai_has_info_map = [true; 4];
    meta.ai_has_mine_map = [true; 4];
    meta
}
