//! The party block of a loaded network save or scenario.
//!
//! Split from `networkmenu/form` under HR-2.2; behaviour-neutral.
//!
//! `NetworkMenu::UpdateSaveSettings` (`networkmenu.cpp:712-739`) and
//! `ReadIniSettings(GAME_STATE_10_LOAD_GAME)` (`:662-683`).

use max_core::save::SaveFile;
use max_core::team::TeamKind;
use max_core::victory::MissionCategory;
use max_net::WireName;

use super::NetworkMenuForm;
use crate::networkmenu::NO_NAME;

impl NetworkMenuForm {
    /// `NetworkMenu::UpdateSaveSettings` (`networkmenu.cpp:712-739`) together with
    /// `ReadIniSettings(GAME_STATE_10_LOAD_GAME)` (`:662-683`): the chosen V70 save
    /// replaces the party block of the Multiplayer Setup Menu.
    ///
    /// `category` selects the packet-37 branch: [`MissionCategory::Multiplayer`]
    /// carries `multi_scenario_id` (the `.mlt` save slot), while
    /// [`MissionCategory::MultiPlayerScenario`] carries the mission hashes (the
    /// `.mps` scenario). `EventScenarioButton` keeps the party's own
    /// `play_mode`/`timer`/`endturn` (`networkmenu.cpp:487-490`); the lobby `Load`
    /// takes every INI option of the file (`networkmenu.cpp:453-459`).
    ///
    /// The save is the V70 file itself (`SaveLoad_GetSaveFileInfo(...,
    /// load_options = true)`): its header supplies the team names, the clans and the
    /// RNG seed, its `IniOptions` — the party values the settings window shows.
    pub fn apply_party_save(
        &mut self,
        save: &SaveFile,
        category: MissionCategory,
        slot: i32,
        mission_hashes: Vec<String>,
        party_name: &str,
    ) {
        let previous = (
            self.settings.ini_play_mode,
            self.settings.ini_timer,
            self.settings.ini_endturn,
        );
        let header = &save.header;
        let options = &save.ini_options;

        self.settings.mission_category = category;
        self.settings.multi_scenario_id = Some(slot);
        self.settings.mission_hashes = mission_hashes;
        self.settings.is_multi_scenario = true;
        self.settings.is_map_changed = true;
        // `SDL_utf8strlcpy(world_name, save_file_info->save_name, 30)`
        // (`networkmenu.cpp:726`): the `File:` line of the party window.
        self.settings.world_name = WireName::from(party_name);
        self.settings.ini_world_index = options.world;
        self.settings.ini_play_mode = i32::from(options.play_mode as u8);
        self.settings.ini_timer = options.turn_timer;
        self.settings.ini_endturn = options.endturn;
        self.settings.ini_opponent = i32::from(options.opponent as u8);
        self.settings.ini_start_gold = options.start_gold;
        self.settings.ini_raw_resource = options.raw_resource;
        self.settings.ini_fuel_resource = options.fuel_resource;
        self.settings.ini_gold_resource = options.gold_resource;
        self.settings.ini_alien_derelicts = options.alien_derelicts;
        self.settings.ini_victory_type = i32::from(options.victory_type as u8);
        self.settings.ini_victory_limit = options.victory_limit;
        self.settings.rng_seed = header.rng_seed;

        // `default_team_names[i]` from the header, `No Name` for an unnamed human
        // or remote team (`networkmenu.cpp:716-723`).
        self.settings.default_team_names = std::array::from_fn(|team| {
            let name = header.team_name(team);
            let human = matches!(
                header.team_type.get(team),
                Some(TeamKind::Player | TeamKind::Remote)
            );

            WireName::from(if name.is_empty() && human {
                NO_NAME
            } else {
                name.as_str()
            })
        });

        if category == MissionCategory::MultiPlayerScenario {
            // `EventScenarioButton` (`networkmenu.cpp:487-490`) restores the party's
            // own mode and timers after `SaveLoad_GetSaveFileInfo` loaded the file's
            // options.
            self.settings.ini_play_mode = previous.0;
            self.settings.ini_timer = previous.1;
            self.settings.ini_endturn = previous.2;
        }

        // `team_clans[i] = save_file_info.team_clan[i]` (`networkmenu.cpp:454-456`,
        // `:491-493`): a later `EventSetJar` takes the jar's clan as `player_clan`
        // (`:529-537`).
        for (team, seat) in self.slots.iter_mut().enumerate() {
            seat.clan = Some(u8::from(header.team_clan[team]));
        }
        if let Some(slot) = self.player_team {
            self.clan = u8::from(header.team_clan[slot]);
            if let Some(seat) = self.slots.get_mut(slot) {
                seat.clan = Some(self.clan);
            }
        }

        self.status = format!("Party: {party_name}");
    }
}
