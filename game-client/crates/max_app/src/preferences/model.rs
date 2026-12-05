//! The preferences model: the value table and its INI file.
//!
//! Split from `preferences` under HR-2.2; behaviour-neutral.

use super::*;

/// `play_mode`/`opponent`/`victory_*` values for the read-only labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreferencesInfo {
    /// Game mode (`PlayMode`).
    pub play_mode: PlayMode,
    /// AI difficulty (`Opponent`).
    pub opponent: Opponent,
    /// Victory limit (`victory_limit`).
    pub victory_limit: i32,
    /// Victory type (`victory_type`).
    pub victory_type: VictoryType,
}

impl Default for PreferencesInfo {
    fn default() -> Self {
        Self {
            // The default of a fresh match (owner decision 2026-12-03): `LocalSetup`
            // starts turn-based, so the main-menu `Options` window shows the same
            // mode before a match is created.
            play_mode: PlayMode::TurnBased,
            opponent: Opponent::Apprentice,
            victory_limit: 50,
            victory_type: VictoryType::Duration,
        }
    }
}

impl PreferencesInfo {
    /// `Play Mode: %s` label (`d0a7`/`ee25`).
    pub fn play_mode_text(self) -> String {
        let value = match self.play_mode {
            PlayMode::TurnBased => "Turn Based",
            PlayMode::SimultaneousMoves => "Simultaneous Moves",
            PlayMode::Unknown => "Unknown",
        };

        format!("Play Mode: {value}")
    }

    /// `Computer Player(s): %s` label (`a24d`…`c7e3`).
    pub fn opponent_text(self) -> String {
        let value = match self.opponent {
            Opponent::Clueless => "Clueless",
            Opponent::Apprentice => "Apprentice",
            Opponent::Average => "Average",
            Opponent::Expert => "Expert",
            Opponent::Master => "Master",
            Opponent::God => "God",
        };

        format!("Computer Player(s): {value}")
    }

    /// `Game ends at %i %s.` label (`b542`/`c303`).
    pub fn victory_text(self) -> String {
        let unit = match self.victory_type {
            VictoryType::Duration => "turns",
            VictoryType::Score => "points",
        };

        format!("Game ends at {} {unit}.", self.victory_limit)
    }
}

/// User settings (`SETUP` + `PREFERENCES` + part of `OPTIONS` + `DEBUG`).
///
/// Default values — `settings.cpp`: `effects=1`, `click_scroll=1`,
/// `quick_scroll=16`, `fast_movement=1`, `follow_unit=0`, `auto_select=0`,
/// `enemy_halt=1`; volumes 100, `auto_save=1`, `enhanced_graphics=1`,
/// `game_file_number=1`, `last_campaign=1`, `player_name="Player 1"`,
/// `timer=180`, `endturn=45`. Debug (`settings.cpp`
/// `DEBUG`/`TEAMS`): `debug=0`, `disable_fire=0`, `real_time=0`, team control
/// `red=1` (player), `green=2` (computer), `blue=0`, `gray=0` (`TEAM_TYPE_NONE`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preferences {
    /// `effects` — «Animate Effects».
    pub effects: bool,
    /// `click_scroll` — «Click to Scroll».
    pub click_scroll: bool,
    /// `quick_scroll` — «Scroll Speed», 4..=128.
    pub quick_scroll: i32,
    /// `fast_movement` — «Double Unit Steps».
    pub fast_movement: bool,
    /// `follow_unit` — «Track Selected Unit».
    pub follow_unit: bool,
    /// `auto_select` — «Auto-Select Next Unit».
    pub auto_select: bool,
    /// `enemy_halt` — «Halt movement when enemy is detected».
    pub enemy_halt: bool,
    /// `music_level`, 0..=100.
    pub music_level: i32,
    /// `fx_sound_level`, 0..=100.
    pub fx_sound_level: i32,
    /// `voice_level`, 0..=100.
    pub voice_level: i32,
    /// `movie_level`, 0..=100.
    pub movie_level: i32,
    /// `disable_music`.
    pub disable_music: bool,
    /// `disable_fx`.
    pub disable_fx: bool,
    /// `disable_voice`.
    pub disable_voice: bool,
    /// `disable_movie`.
    pub disable_movie: bool,
    /// `auto_save`.
    pub auto_save: bool,
    /// `game_file_number` — 1-based mission selected last (`settings.cpp:102`).
    ///
    /// Persistent campaign progression state (`campaign::`): the mission start sets
    /// it (`menu.cpp:2058`) and the victory wrap-up moves it to the next mission
    /// (`menu.cpp:532`). Not a UI flag and not part of the snapshot.
    pub game_file_number: i32,
    /// `enhanced_graphics`.
    pub enhanced_graphics: bool,
    /// `last_campaign` — number of unlocked campaign missions (`settings.cpp:105`),
    /// a 1-based count (`gamesetupmenu.cpp:281`). Persistent progression state
    /// raised on a campaign win (`menu.cpp:534-536`) and clamped to the mission
    /// list when the campaign menu opens (`menu.cpp:1970-1982`).
    pub last_campaign: i32,
    /// `player_name`.
    pub player_name: String,
    /// `host_address`.
    pub host_address: String,
    /// `host_port`, 1024..=65535.
    pub host_port: i32,
    /// `timer` (sec).
    pub turn_timer: i32,
    /// `endturn` (sec).
    pub endturn: i32,
    /// `debug` — the `invalid` debug section gate (`settings.cpp` `DEBUG`).
    ///
    /// Pure UI state: it decides whether the six debug controls are laid out and
    /// installed; it is not part of the snapshot. The section itself is built into
    /// debug builds only ([`DEBUG_SECTION_BUILT`]).
    pub debug: bool,
    /// `disable_fire` — reaction fire off (simulation, `game.rs:357`).
    pub disable_fire: bool,
    /// `real_time` — a path step does not spend `speed` (`GameManager_RealTime`,
    /// `game.rs:360`).
    pub real_time: bool,
    /// `red_team_player` … `gray_team_player` — who controls each team
    /// (`menu_team_player_setting`, `settings.cpp` `TEAMS`), `0..=3`.
    pub team_players: [TeamKind; DEBUG_TEAM_COUNT],
    /// `no_fow` — **debug/presentation only**: draw every unit and the whole
    /// minimap without the fog of war (the `GameManager_AllVisible` observation
    /// mode of the oracle). Not a player setting and not part of the dialog: it
    /// is switched by the `--no-fow` command line flag or the
    /// `no_fow=1` line of `preferences.ini`, and it never writes the
    /// simulation state (`GameState`/CRC unchanged).
    pub no_fow: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            effects: true,
            click_scroll: true,
            quick_scroll: 16,
            fast_movement: true,
            follow_unit: false,
            auto_select: false,
            enemy_halt: true,
            music_level: 100,
            fx_sound_level: 100,
            voice_level: 100,
            movie_level: 100,
            disable_music: false,
            disable_fx: false,
            disable_voice: false,
            disable_movie: false,
            auto_save: true,
            game_file_number: 1,
            enhanced_graphics: true,
            last_campaign: 1,
            player_name: "Player 1".to_string(),
            host_address: "127.0.0.1".to_string(),
            host_port: 31554,
            turn_timer: 180,
            endturn: 45,
            debug: false,
            disable_fire: false,
            real_time: false,
            team_players: [
                TeamKind::Player,
                TeamKind::Computer,
                TeamKind::None,
                TeamKind::None,
            ],
            no_fow: false,
        }
    }
}

impl Preferences {
    /// `IniPreferences` (7 V70 fields: `effects`, `click_scroll`,
    /// `quick_scroll`, `fast_movement`, `follow_unit`, `auto_select`,
    /// `enemy_halt`).
    pub fn to_ini(&self) -> IniPreferences {
        IniPreferences {
            effects: i32::from(self.effects),
            click_scroll: i32::from(self.click_scroll),
            quick_scroll: self.quick_scroll,
            fast_movement: i32::from(self.fast_movement),
            follow_unit: i32::from(self.follow_unit),
            auto_select: i32::from(self.auto_select),
            enemy_halt: i32::from(self.enemy_halt),
        }
    }

    /// Applies `IniPreferences` from a save (like `SaveLoad_Load`:
    /// `settings->SetNumericValue(...)` for the seven fields).
    pub fn apply_ini(&mut self, ini: IniPreferences) {
        self.effects = ini.effects != 0;
        self.click_scroll = ini.click_scroll != 0;
        self.quick_scroll = ini.quick_scroll.clamp(4, 128);
        self.fast_movement = ini.fast_movement != 0;
        self.follow_unit = ini.follow_unit != 0;
        self.auto_select = ini.auto_select != 0;
        self.enemy_halt = ini.enemy_halt != 0;
    }

    /// SFX sound enabled (`!disable_fx`).
    pub fn sound_enabled(&self) -> bool {
        !self.disable_fx
    }

    /// Voices enabled (`!disable_voice`) — C++ `AUDIO_TYPE_VOICE`.
    pub fn voice_enabled(&self) -> bool {
        !self.disable_voice
    }

    /// Music enabled (`!disable_music`) — C++ `AUDIO_TYPE_MUSIC` (`D2`).
    pub fn music_enabled(&self) -> bool {
        !self.disable_music
    }

    /// Music volume 0.0..=1.0 (`music_level / 100`, `SoundManager::PlayMusic` gain).
    pub fn music_volume(&self) -> f32 {
        self.music_level.clamp(0, 100) as f32 / 100.0
    }

    /// Movie sound enabled (`!disable_movie`) — C++ `movie_run` (`movie_level`).
    pub fn movie_enabled(&self) -> bool {
        !self.disable_movie
    }

    /// Movie sound volume 0.0..=1.0 (`movie_level / 100`, `MVE_sndVolume`).
    pub fn movie_volume(&self) -> f32 {
        self.movie_level.clamp(0, 100) as f32 / 100.0
    }

    /// SFX volume 0.0..=1.0 (`fx_sound_level / 100`).
    pub fn sound_volume(&self) -> f32 {
        self.fx_sound_level.clamp(0, 100) as f32 / 100.0
    }

    /// Checkbox value by key.
    pub fn bool_value(&self, key: PrefKey) -> Option<bool> {
        Some(match key {
            PrefKey::EnhancedGraphics => self.enhanced_graphics,
            PrefKey::DisableMusic => self.disable_music,
            PrefKey::DisableFx => self.disable_fx,
            PrefKey::DisableVoice => self.disable_voice,
            PrefKey::DisableMovie => self.disable_movie,
            PrefKey::AutoSave => self.auto_save,
            PrefKey::Effects => self.effects,
            PrefKey::ClickScroll => self.click_scroll,
            PrefKey::FastMovement => self.fast_movement,
            PrefKey::FollowUnit => self.follow_unit,
            PrefKey::EnemyHalt => self.enemy_halt,
            PrefKey::AutoSelect => self.auto_select,
            PrefKey::DisableFire => self.disable_fire,
            PrefKey::RealTime => self.real_time,
            _ => return None,
        })
    }

    /// Numeric value by key.
    pub fn int_value(&self, key: PrefKey) -> Option<i32> {
        if let Some(slot) = key.team_slot() {
            return Some(team_kind_value(self.team_players[slot]));
        }

        Some(match key {
            PrefKey::MusicLevel => self.music_level,
            PrefKey::FxSoundLevel => self.fx_sound_level,
            PrefKey::VoiceLevel => self.voice_level,
            PrefKey::MovieLevel => self.movie_level,
            PrefKey::QuickScroll => self.quick_scroll,
            PrefKey::HostPort => self.host_port,
            PrefKey::TurnTimer => self.turn_timer,
            PrefKey::EndTurn => self.endturn,
            _ => return None,
        })
    }

    /// String value by key.
    pub fn string_value(&self, key: PrefKey) -> Option<&str> {
        match key {
            PrefKey::PlayerName => Some(&self.player_name),
            PrefKey::HostAddress => Some(&self.host_address),
            _ => None,
        }
    }

    /// Sets a checkbox; `false` — the key is not a checkbox.
    pub fn set_bool(&mut self, key: PrefKey, value: bool) -> bool {
        match key {
            PrefKey::EnhancedGraphics => self.enhanced_graphics = value,
            PrefKey::DisableMusic => self.disable_music = value,
            PrefKey::DisableFx => self.disable_fx = value,
            PrefKey::DisableVoice => self.disable_voice = value,
            PrefKey::DisableMovie => self.disable_movie = value,
            PrefKey::AutoSave => self.auto_save = value,
            PrefKey::Effects => self.effects = value,
            PrefKey::ClickScroll => self.click_scroll = value,
            PrefKey::FastMovement => self.fast_movement = value,
            PrefKey::FollowUnit => self.follow_unit = value,
            PrefKey::EnemyHalt => self.enemy_halt = value,
            PrefKey::AutoSelect => self.auto_select = value,
            PrefKey::DisableFire => self.disable_fire = value,
            PrefKey::RealTime => self.real_time = value,
            _ => return false,
        }

        true
    }

    /// Sets a number clamped to the control bounds.
    pub fn set_int(&mut self, key: PrefKey, value: i32) -> bool {
        let (min, max) = key.range();
        let value = value.clamp(min, max);

        if let Some(slot) = key.team_slot() {
            self.team_players[slot] = team_kind_from_value(value);
            return true;
        }

        match key {
            PrefKey::MusicLevel => self.music_level = value,
            PrefKey::FxSoundLevel => self.fx_sound_level = value,
            PrefKey::VoiceLevel => self.voice_level = value,
            PrefKey::MovieLevel => self.movie_level = value,
            PrefKey::QuickScroll => self.quick_scroll = value,
            PrefKey::HostPort => self.host_port = value,
            PrefKey::TurnTimer => self.turn_timer = value,
            PrefKey::EndTurn => self.endturn = value,
            _ => return false,
        }

        true
    }

    /// String value by key (for committing the input field).
    pub fn set_string(&mut self, key: PrefKey, value: &str) -> bool {
        match key {
            PrefKey::PlayerName => self.player_name = value.to_string(),
            PrefKey::HostAddress => self.host_address = value.to_string(),
            _ => return false,
        }

        true
    }

    /// Reads `preferences.ini` (unknown keys are ignored); `None` —
    /// no file/not readable.
    pub fn load_file(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut prefs = Self::default();

        for line in text.lines() {
            let line = line.trim();

            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }

            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();

            match key {
                "effects" => prefs.effects = parse_bool(value, prefs.effects),
                "click_scroll" => prefs.click_scroll = parse_bool(value, prefs.click_scroll),
                "quick_scroll" => {
                    prefs.quick_scroll =
                        parse_int(value).unwrap_or(prefs.quick_scroll).clamp(4, 128)
                }
                "fast_movement" => prefs.fast_movement = parse_bool(value, prefs.fast_movement),
                "follow_unit" => prefs.follow_unit = parse_bool(value, prefs.follow_unit),
                "auto_select" => prefs.auto_select = parse_bool(value, prefs.auto_select),
                "enemy_halt" => prefs.enemy_halt = parse_bool(value, prefs.enemy_halt),
                "music_level" => {
                    prefs.music_level = parse_int(value).unwrap_or(prefs.music_level).clamp(0, 100)
                }
                "fx_sound_level" => {
                    prefs.fx_sound_level = parse_int(value)
                        .unwrap_or(prefs.fx_sound_level)
                        .clamp(0, 100)
                }
                "voice_level" => {
                    prefs.voice_level = parse_int(value).unwrap_or(prefs.voice_level).clamp(0, 100)
                }
                "movie_level" => {
                    prefs.movie_level = parse_int(value).unwrap_or(prefs.movie_level).clamp(0, 100)
                }
                "disable_music" => prefs.disable_music = parse_bool(value, prefs.disable_music),
                "disable_fx" => prefs.disable_fx = parse_bool(value, prefs.disable_fx),
                "disable_voice" => prefs.disable_voice = parse_bool(value, prefs.disable_voice),
                "disable_movie" => prefs.disable_movie = parse_bool(value, prefs.disable_movie),
                "auto_save" => prefs.auto_save = parse_bool(value, prefs.auto_save),
                // Campaign progression (`settings.cpp` SETUP): raw integers, no
                // clamping on load — the clamp is the campaign menu's rule
                // (`campaign::menu_open`, `menu.cpp:1970-1982`).
                "game_file_number" => {
                    prefs.game_file_number = parse_int(value).unwrap_or(prefs.game_file_number)
                }
                "last_campaign" => {
                    prefs.last_campaign = parse_int(value).unwrap_or(prefs.last_campaign)
                }
                "enhanced_graphics" => {
                    prefs.enhanced_graphics = parse_bool(value, prefs.enhanced_graphics)
                }
                "player_name" => prefs.player_name = value.to_string(),
                "host_address" => prefs.host_address = value.to_string(),
                "host_port" => {
                    prefs.host_port = parse_int(value)
                        .unwrap_or(prefs.host_port)
                        .clamp(1024, 65535)
                }
                "timer" => prefs.turn_timer = parse_int(value).unwrap_or(prefs.turn_timer),
                "endturn" => prefs.endturn = parse_int(value).unwrap_or(prefs.endturn),
                // DEBUG/TEAMS section (`settings.cpp`): the debug dialog section.
                "debug" => prefs.debug = parse_bool(value, prefs.debug),
                "disable_fire" => prefs.disable_fire = parse_bool(value, prefs.disable_fire),
                "real_time" => prefs.real_time = parse_bool(value, prefs.real_time),
                // Debug observation mode: draw the world without the fog of war.
                "no_fow" => prefs.no_fow = parse_bool(value, prefs.no_fow),
                "red_team_player" => {
                    prefs.team_players[0] = parse_team_kind(value, prefs.team_players[0])
                }
                "green_team_player" => {
                    prefs.team_players[1] = parse_team_kind(value, prefs.team_players[1])
                }
                "blue_team_player" => {
                    prefs.team_players[2] = parse_team_kind(value, prefs.team_players[2])
                }
                "gray_team_player" => {
                    prefs.team_players[3] = parse_team_kind(value, prefs.team_players[3])
                }
                _ => {}
            }
        }

        Some(prefs)
    }

    /// Writes `preferences.ini` (creates the directory).
    pub fn save_file(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let mut out = String::new();
        out.push_str(
            "# M.A.X. Rust client preferences (C++ settings.cpp SETUP/PREFERENCES/OPTIONS)\n",
        );
        push_bool(&mut out, "effects", self.effects);
        push_bool(&mut out, "click_scroll", self.click_scroll);
        out.push_str(&format!("quick_scroll={}\n", self.quick_scroll));
        push_bool(&mut out, "fast_movement", self.fast_movement);
        push_bool(&mut out, "follow_unit", self.follow_unit);
        push_bool(&mut out, "auto_select", self.auto_select);
        push_bool(&mut out, "enemy_halt", self.enemy_halt);
        out.push_str(&format!("music_level={}\n", self.music_level));
        out.push_str(&format!("fx_sound_level={}\n", self.fx_sound_level));
        out.push_str(&format!("voice_level={}\n", self.voice_level));
        out.push_str(&format!("movie_level={}\n", self.movie_level));
        push_bool(&mut out, "disable_music", self.disable_music);
        push_bool(&mut out, "disable_fx", self.disable_fx);
        push_bool(&mut out, "disable_voice", self.disable_voice);
        push_bool(&mut out, "disable_movie", self.disable_movie);
        push_bool(&mut out, "auto_save", self.auto_save);
        out.push_str(&format!("game_file_number={}\n", self.game_file_number));
        push_bool(&mut out, "enhanced_graphics", self.enhanced_graphics);
        out.push_str(&format!("last_campaign={}\n", self.last_campaign));
        out.push_str(&format!("player_name={}\n", self.player_name));
        out.push_str(&format!("host_address={}\n", self.host_address));
        out.push_str(&format!("host_port={}\n", self.host_port));
        out.push_str(&format!("timer={}\n", self.turn_timer));
        out.push_str(&format!("endturn={}\n", self.endturn));
        // DEBUG/TEAMS (`settings.cpp`): the `invalid` debug dialog section.
        push_bool(&mut out, "debug", self.debug);
        push_bool(&mut out, "disable_fire", self.disable_fire);
        push_bool(&mut out, "real_time", self.real_time);
        push_bool(&mut out, "no_fow", self.no_fow);
        for (slot, name) in [
            (0, "red_team_player"),
            (1, "green_team_player"),
            (2, "blue_team_player"),
            (3, "gray_team_player"),
        ] {
            out.push_str(&format!(
                "{name}={}\n",
                team_kind_value(self.team_players[slot])
            ));
        }

        std::fs::write(path, out)
    }
}
