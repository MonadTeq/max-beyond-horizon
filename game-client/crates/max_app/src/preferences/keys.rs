//! Preference keys, control kinds and their definitions.
//!
//! Split from `preferences` under HR-2.2; behaviour-neutral.

/// Dialog variant: `SETUPPIC` (main menu) or `PREFSPIC` (game).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferencesVariant {
    /// `menu_setup_window()`: only the `setup` section.
    Setup,
    /// `menu_preferences_window()`: all sections, plus the debug one (`invalid`)
    /// when it is enabled.
    InGame,
}

impl PreferencesVariant {
    /// Window title (`_(7013)`/`_(f70f)`).
    pub const fn title(self) -> &'static str {
        match self {
            Self::Setup => "Setup",
            Self::InGame => "Preferences",
        }
    }

    /// Help section (`SETUP_MENU_SETUP`/`PREFS_MENU_SETUP`).
    pub const fn help_section(self) -> crate::helpmenu::HelpSection {
        match self {
            Self::Setup => crate::helpmenu::HelpSection::Setup,
            Self::InGame => crate::helpmenu::HelpSection::Preferences,
        }
    }
}

/// Option key (the C++ setting name / our `Preferences` field).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrefKey {
    /// `setup` section.
    SectionSetup,
    /// `Volume:` label (label, `music_level`).
    MusicVolumeLabel,
    /// `enhanced_graphics` (only `SETUPPIC`).
    EnhancedGraphics,
    /// `music_level` (slider 0..100).
    MusicLevel,
    /// `disable_music`.
    DisableMusic,
    /// `fx_sound_level`.
    FxSoundLevel,
    /// `disable_fx`.
    DisableFx,
    /// `voice_level`.
    VoiceLevel,
    /// `disable_voice`.
    DisableVoice,
    /// `movie_level`.
    MovieLevel,
    /// `disable_movie`.
    DisableMovie,
    /// `auto_save`.
    AutoSave,
    /// `host_address` (only `SETUPPIC`).
    HostAddress,
    /// `host_port` (only `SETUPPIC`).
    HostPort,
    /// `player_name`.
    PlayerName,
    /// `preferences` section.
    SectionPreferences,
    /// `effects`.
    Effects,
    /// `click_scroll`.
    ClickScroll,
    /// `fast_movement`.
    FastMovement,
    /// `follow_unit`.
    FollowUnit,
    /// `enemy_halt`.
    EnemyHalt,
    /// `auto_select`.
    AutoSelect,
    /// `quick_scroll` (slider 4..128).
    QuickScroll,
    /// `options` section.
    SectionOptions,
    /// `timer`.
    TurnTimer,
    /// `endturn`.
    EndTurn,
    /// `play_mode` (label).
    PlayModeLabel,
    /// `opponent` (label).
    OpponentLabel,
    /// `victory_limit` (label).
    VictoryLabel,
    /// `invalid` section: the debug controls start here.
    SectionInvalid,
    /// `disable_fire` (debug section).
    DisableFire,
    /// `real_time` (debug section).
    RealTime,
    /// `red_team_player` (debug section, `0..=3`).
    RedTeamPlayer,
    /// `green_team_player` (debug section, `0..=3`).
    GreenTeamPlayer,
    /// `blue_team_player` (debug section, `0..=3`).
    BlueTeamPlayer,
    /// `gray_team_player` (debug section, `0..=3`).
    GrayTeamPlayer,
}

impl PrefKey {
    /// Setting name for QA/logs (`effects`, `disable_fx`, …).
    pub const fn name(self) -> &'static str {
        match self {
            Self::SectionSetup => "setup",
            Self::MusicVolumeLabel => "music_label",
            Self::EnhancedGraphics => "enhanced_graphics",
            Self::MusicLevel => "music_level",
            Self::DisableMusic => "disable_music",
            Self::FxSoundLevel => "fx_sound_level",
            Self::DisableFx => "disable_fx",
            Self::VoiceLevel => "voice_level",
            Self::DisableVoice => "disable_voice",
            Self::MovieLevel => "movie_level",
            Self::DisableMovie => "disable_movie",
            Self::AutoSave => "auto_save",
            Self::HostAddress => "host_address",
            Self::HostPort => "host_port",
            Self::PlayerName => "player_name",
            Self::SectionPreferences => "preferences",
            Self::Effects => "effects",
            Self::ClickScroll => "click_scroll",
            Self::FastMovement => "fast_movement",
            Self::FollowUnit => "follow_unit",
            Self::EnemyHalt => "enemy_halt",
            Self::AutoSelect => "auto_select",
            Self::QuickScroll => "quick_scroll",
            Self::SectionOptions => "options",
            Self::TurnTimer => "timer",
            Self::EndTurn => "endturn",
            Self::PlayModeLabel => "play_mode",
            Self::OpponentLabel => "opponent",
            Self::VictoryLabel => "victory_limit",
            Self::SectionInvalid => "invalid",
            Self::DisableFire => "disable_fire",
            Self::RealTime => "real_time",
            Self::RedTeamPlayer => "red_team_player",
            Self::GreenTeamPlayer => "green_team_player",
            Self::BlueTeamPlayer => "blue_team_player",
            Self::GrayTeamPlayer => "gray_team_player",
        }
    }

    /// Parsing of the name (QA `prefs toggle …`); case and `-`/`_` do not matter.
    pub fn parse(text: &str) -> Option<Self> {
        let name = text.trim().to_ascii_lowercase().replace('-', "_");
        let key = match name.as_str() {
            "music" | "music_level" | "volume" => Self::MusicLevel,
            "enhanced_graphics" | "enhanced" | "graphics" => Self::EnhancedGraphics,
            "disable_music" | "music_off" => Self::DisableMusic,
            "fx" | "fx_sound_level" | "fx_level" => Self::FxSoundLevel,
            "disable_fx" | "fx_off" | "sound" => Self::DisableFx,
            "voice" | "voice_level" => Self::VoiceLevel,
            "disable_voice" | "voice_off" => Self::DisableVoice,
            "video" | "movie" | "movie_level" => Self::MovieLevel,
            "disable_movie" | "disable_video" | "movie_off" | "video_off" => Self::DisableMovie,
            "auto_save" | "autosave" => Self::AutoSave,
            "host_address" | "host" => Self::HostAddress,
            "host_port" | "port" => Self::HostPort,
            "player_name" | "name" => Self::PlayerName,
            "effects" | "animate_effects" => Self::Effects,
            "click_scroll" | "click_to_scroll" => Self::ClickScroll,
            "fast_movement" | "double_steps" | "double_unit_steps" => Self::FastMovement,
            "follow_unit" | "track_unit" | "track_selected_unit" => Self::FollowUnit,
            "enemy_halt" | "halt_enemy" => Self::EnemyHalt,
            "auto_select" | "auto_select_next_unit" => Self::AutoSelect,
            "quick_scroll" | "scroll_speed" => Self::QuickScroll,
            "timer" | "turn_time" | "turn_timer" => Self::TurnTimer,
            "endturn" | "end_turn" | "end_turn_time" => Self::EndTurn,
            "play_mode" => Self::PlayModeLabel,
            "opponent" | "computer_players" => Self::OpponentLabel,
            "victory" | "victory_limit" => Self::VictoryLabel,
            "disable_fire" | "no_fire" | "fire_off" => Self::DisableFire,
            "real_time" | "realtime" => Self::RealTime,
            "red_team_player" | "red_team" => Self::RedTeamPlayer,
            "green_team_player" | "green_team" => Self::GreenTeamPlayer,
            "blue_team_player" | "blue_team" => Self::BlueTeamPlayer,
            "gray_team_player" | "gray_team" => Self::GrayTeamPlayer,
            _ => return None,
        };

        Some(key)
    }

    /// The control toggles on click/`Space` (checkbox).
    pub const fn is_checkbox(self) -> bool {
        matches!(
            self,
            Self::EnhancedGraphics
                | Self::DisableMusic
                | Self::DisableFx
                | Self::DisableVoice
                | Self::DisableMovie
                | Self::AutoSave
                | Self::Effects
                | Self::ClickScroll
                | Self::FastMovement
                | Self::FollowUnit
                | Self::EnemyHalt
                | Self::AutoSelect
                | Self::DisableFire
                | Self::RealTime
        )
    }

    /// The control is a slider.
    pub const fn is_slider(self) -> bool {
        matches!(
            self,
            Self::MusicLevel
                | Self::FxSoundLevel
                | Self::VoiceLevel
                | Self::MovieLevel
                | Self::QuickScroll
        )
    }

    /// The control is an input field.
    pub const fn is_edit(self) -> bool {
        matches!(
            self,
            Self::HostAddress
                | Self::HostPort
                | Self::PlayerName
                | Self::TurnTimer
                | Self::EndTurn
                | Self::RedTeamPlayer
                | Self::GreenTeamPlayer
                | Self::BlueTeamPlayer
                | Self::GrayTeamPlayer
        )
    }

    /// The team-control slot of a debug field (`red_team_player` — 0 … `gray_team_player` — 3).
    pub const fn team_slot(self) -> Option<usize> {
        match self {
            Self::RedTeamPlayer => Some(0),
            Self::GreenTeamPlayer => Some(1),
            Self::BlueTeamPlayer => Some(2),
            Self::GrayTeamPlayer => Some(3),
            _ => None,
        }
    }

    /// Slider/number field bounds (`range_min`, `range_max` from C++).
    pub const fn range(self) -> (i32, i32) {
        match self {
            Self::QuickScroll => (4, 128),
            Self::HostPort => (1024, 65535),
            Self::TurnTimer | Self::EndTurn => (0, 32767),
            // `red_team_player` … `gray_team_player`: `TEAM_TYPE_NONE..=TEAM_TYPE_REMOTE`.
            Self::RedTeamPlayer
            | Self::GreenTeamPlayer
            | Self::BlueTeamPlayer
            | Self::GrayTeamPlayer => (0, 3),
            _ => (0, 100),
        }
    }
}

/// Control type (`OptionsType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlKind {
    /// Section separator (not drawn).
    Section,
    /// Label/value only.
    Label,
    /// Checkbox `UNCHKED`/`CHECKED`.
    Checkbox,
    /// Slider with the `PRFSLIT` groove and `PRFSLIDE` thumb.
    Slider,
    /// Number field `PREFEDIT`.
    EditInt,
    /// String field `PREFEDIT`/`PREFNAME`.
    EditStr,
}

/// An option of the `options_menu_buttons` table (in C++ order).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Def {
    pub(crate) key: PrefKey,
    pub(crate) kind: ControlKind,
    pub(crate) caption: &'static str,
    pub(crate) ulx: i32,
}

pub(crate) const fn def(key: PrefKey, kind: ControlKind, caption: &'static str, ulx: i32) -> Def {
    Def {
        key,
        kind,
        caption,
        ulx,
    }
}
