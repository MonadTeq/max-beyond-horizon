//! UI sounds — a port of the `SoundManager::PlaySfx` calls of the C++ port.
//!
//! The module's job is to provide **one** place where a UI event turns into
//! the name of a `MAX.RES` sound resource. They are played by [`crate::audio::AudioPlayer`]
//! (in headless/CI — the silent `NoopBackend`), and `App` only accumulates the event queue:
//! this way tests check "which sound for which event" without an audio device.
//!
//! # Table (oracle — the C++ port)
//!
//! | Event | Resource | Where in C++ |
//! |---|---|---|
//! | click on the map/popup item (by key)/help item/menu rows | `KCARG0` | `game_manager.cpp:6711`, `:2689`; `helpmenu.cpp:331`; `gameconfigmenu.hpp` |
//! | `Done`/confirmation | `NDONE0` | `game_manager.cpp:6727`; `helpmenu.cpp:91`; `menu.cpp:2182+` (buttons `MBUTT0`, `Exit` — `NCANC0`) |
//! | `Cancel`/`Esc`/refusal | `NCANC0` | `units_manager.cpp:278`; `game_manager.cpp:4612`; `menu.cpp:2188` |
//! | panel/main menu buttons | `MBUTT0` | `game_manager.cpp:5446/5692/5713`; `menu.cpp:2182` |
//! | `Help` button of the setup screens | `NHELP0` | `gamesetupmenu.hpp:77`, `networkmenu.hpp` |
//! | player `Human`/`Computer`/`None`/`Clan` | `NHUMN0`/`NCOMP0`/`NNONE0`/`NCLAN0` | `chooseplayermenu.hpp:59-74` |
//! | left panel opening / closing | `IOPEN0`/`ICLOS0` | `menulandingsequence.cpp:114/148` (`MenuLandingSequence::OpenPanel`/`ClosePanel`) |
//! | self-destruct `Arm` | `MBUTT0` | `units_manager.cpp:312` |
//! | placing a build site | `V_M049` | `game_manager.cpp:4569` (`PlayVoice`) |
//! | repair/refuel/cargo transfer | `V_M210`/`V_M085`/`V_M224` | `game_manager.cpp:4609/4626/4675` |
//! | «%s has been captured!» (saboteur) | `V_M243` | `game_manager.cpp:3492` |
//! | «%s has been disabled!» (saboteur) | `V_M249` | `game_manager.cpp:3499` |
//! | «Enemy unit captured.» (victim) | `V_M239` | `units_manager.cpp:4349` |
//! | «Enemy unit disabled for %i turns.» (victim) | `V_M244` | `units_manager.cpp:4432` |
//! | «Unable to capture/disable enemy unit.» (revealed saboteur) | `V_M007` | `units_manager.cpp:4326` |
//! | «Attempt to capture/disable %s!» (revealed victim) | `V_M012` | `game_manager.cpp:3506/3513` |
//! | turn announcement, one new long-build unit | `V_M215` | `game_manager.cpp:8162-8164` |
//! | turn announcement, several | `V_M206` | `game_manager.cpp:8170-8172` |
//! | radar ping of a spotted unit | `RADRPING` | `unitinfo.cpp:3714` |
//! | enemy in radar range, off-screen | `V_M070` | `game_manager.cpp:3465-3467` |
//! | unit under attack, off-screen | `V_M229` | `game_manager.cpp:3477-3479` |
//! | unit destroyed, off-screen | `V_M234` | `game_manager.cpp:3484-3485` |
//! | reaction fire, own unit not selected, off-screen | `V_M250` | `units_manager.cpp:4737`/`:4914` |
//! | own submarine spotted | `V_M201` | `unitinfo.cpp:2836-2837` |
//! | first gold of a refinery | `V_M276` | `unitinfo.cpp:2924-2925` |
//! | selected unit low on ammo | `V_M270` | `unitinfo.cpp:2943-2944` |
//! | blocked path of the selected unit | `V_M094` | `pathrequest.cpp:181-182` |
//! | match start | `V_M053` | `game_manager.cpp:2510-2511` |
//! | turn timer 20 s / expired | `V_M272`/`V_M275` | `game_manager.cpp:2200/2203` |
//! | select starting location | `V_M278` | `game_manager.cpp:1341-1342` |
//! | game saved | `V_M013` | `saveloadmenu.cpp:621-624` |
//! | victory / defeat screen | `V_M283`/`V_M010` | `menu.cpp:484/487` |
//! | repair shop reload-all / repair-all | `V_M089`/`V_M211` | `repairshopmenu.cpp:871/892` |
//! | enemy ecosphere first point / winner / remote left / remote turn end | `V_M098`/`V_M118`/`V_M025`/`V_M279` families | see [`TeamVoiceEvent`] |
//!
//! Voices (`V_*`) are also `.spw` resources, so they go through the same player; they
//! are disabled by the `disable_voice` setting, the effects — by `disable_fx`
//! (`Preferences`). `PlayVoice(id1, id2)` picks one of the male/female variants at
//! random in C++; the port plays the first id of the range — audio is presentation
//! only and never enters the snapshot.
//!
//! # Combat sounds (`SC_UNITS`)
//!
//! The shot, hit and explosion take their resource **from the unit table**:
//! `SoundManager::PlaySfx(UnitInfo*, Unit::SfxType)` (`sound_manager.cpp:413-490`)
//! and looks up `Unit::SoundEffectInfo` in
//! `Unit::m_sound_effects` (`units.cpp` `ParseSoundEffects`, `units.cpp:228-290`):
//! first `units[TOKEN].sound_effects`, otherwise `default_sound_effects`. The table
//! is generated into `data/unit_sfx.json` (`tools/gen_unit_sfx.py`) and read by
//! [`unit_sound`]; the events are accumulated by the simulation (`max_core::UnitSound`), and
//! [`combat_sound`] turns them into `(tag, volume)`.
//!
//! C++ calls:
//! * shot — `UnitInfo::PrepareFire` (`unitinfo.cpp:4725`), `SFX_TYPE_FIRE`;
//! * hit — `UnitsManager_StartExplosion` when `hits > 0`
//!   (`units_manager.cpp:3922`), `SFX_TYPE_HIT`;
//! * explosion — in the same place when `hits == 0` (`units_manager.cpp:3929`),
//!   `SFX_TYPE_EXPLOAD` (`LNDEXPLD`/`AIREXPLD`/`SEAEXPLD`/`BLDEXPLD`/
//!   `HITEXPLD` have no sound of their own — `GEN_XPLD` plays, as in C++).
//!
//! The same table also carries the **movement and work** sounds of the selected unit
//! (`idle`/`drive`/`stop`/`building`/`turret`): `UnitInfo::Move` uses `SFX_TYPE_DRIVE`
//! while the route has steps left and `SFX_TYPE_STOP` on the last one
//! (`unitinfo.cpp:1749-1758`, `airpath.cpp:215/266`), a builder in
//! `ORDER_STATE_BUILD_IN_PROGRESS` plays `SFX_TYPE_BUILDING`
//! (`units_manager.cpp:2870-2872`) and `ORDER_STATE_ATTACK_BEGINNING` plays
//! `SFX_TYPE_TURRET` (`:2820-2822`). They are **persistent** sounds in `SC_UNITS`
//! (`drive`/`stop`/`building`), so `PlaySfx` starts them once per change and never
//! plays a default one (`sound_manager.cpp:429-435`); the state machine is
//! [`crate::unitsfx::SelectedUnitSounds`]. `sfx_types.infinite_looping` makes
//! `idle`/`drive`/`building` endless loops (`:468`), and every unit sound carries the
//! positional volume of [`CameraAttenuation`] (`:483-484`).
//!
//! # Positional volume
//!
//! `SoundManager::PlaySfx` multiplies the table volume by `GetDistanceAttenuation`
//! (Chebyshev cell distance from the map-view center, fading to silence over
//! [`ATTENUATION_RANGE`] = 112 cells) and by `GetZoomAttenuation` (half volume at the
//! minimum zoom), `sound_manager.cpp:853-870`. [`CameraAttenuation`] reproduces the
//! two factors; the frame loop re-applies them to the running unit loop, exactly like
//! `SoundManager::UpdateSfxPosition` (`:496-539`). Panning (`GetPanning`) is not
//! modeled: the client does not render a stereo image of the map view.

use std::sync::OnceLock;

use max_core::enums::{UnitType, UNIT_END};
use max_core::game::{UnitSound, UnitSoundKind};
use max_core::geo::Point;
use max_core::team::TeamId;
use serde::Deserialize;

/// A voice whose resource id depends on the team — `PlayVoice(V_M### + team * N, …)`.
///
/// The oracle builds the id arithmetically; the port keeps the four male resource
/// names of each family and picks by the team slot. The female variant interleaves
/// the same families in `resourcetable.hpp`, so the **name** step differs from the
/// id step (`V_M098`/`V_M103`/`V_M108`/`V_M113` for ids `0x43B + 2 * team`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamVoiceEvent {
    /// `V_M098 + team * 2` — the first ecosphere point of an **enemy** team
    /// (`UnitInfo::UpdateProduction`, `unitinfo.cpp:2933-2935`).
    EnemyEcosphere,
    /// `V_M118 + winner * 2` — the winner announcement
    /// (`GameManager_AnnounceWinner`, `game_manager.cpp:2126-2129`).
    Winner,
    /// `V_M025 + team * 4` — a remote player left the game
    /// (`Remote_LeaveGame`, `remote.cpp:621-622`).
    RemoteLeft,
    /// `V_M279 + team * 2` — a remote player ended the turn
    /// (`remote.cpp:1968-1973`).
    RemoteTurnEnded,
}

impl TeamVoiceEvent {
    /// Male `V_M###` resource name for the event and the team slot.
    pub const fn tag(self, team: TeamId) -> &'static str {
        match (self, team.0) {
            (Self::EnemyEcosphere, 0) => "V_M098",
            (Self::EnemyEcosphere, 1) => "V_M103",
            (Self::EnemyEcosphere, 2) => "V_M108",
            (Self::EnemyEcosphere, 3) => "V_M113",
            (Self::Winner, 0) => "V_M118",
            (Self::Winner, 1) => "V_M122",
            (Self::Winner, 2) => "V_M126",
            (Self::Winner, 3) => "V_M130",
            (Self::RemoteLeft, 0) => "V_M025",
            (Self::RemoteLeft, 1) => "V_M031",
            (Self::RemoteLeft, 2) => "V_M037",
            (Self::RemoteLeft, 3) => "V_M043",
            (Self::RemoteTurnEnded, 0) => "V_M279",
            (Self::RemoteTurnEnded, 1) => "V_M280",
            (Self::RemoteTurnEnded, 2) => "V_M281",
            (Self::RemoteTurnEnded, 3) => "V_M282",
            // Out-of-range slots (`PLAYER_TEAM_ALIEN` and beyond) never voice a
            // team event; the first name keeps the helper total.
            (Self::EnemyEcosphere, _) => "V_M098",
            (Self::Winner, _) => "V_M118",
            (Self::RemoteLeft, _) => "V_M025",
            (Self::RemoteTurnEnded, _) => "V_M279",
        }
    }
}

/// UI sound event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sfx {
    /// `KCARG0` — click on the map, menu row, help item.
    Click,
    /// `NDONE0` — `Done`/`Enter`/confirmation.
    Done,
    /// `NCANC0` — `Cancel`/`Esc`/unavailable action.
    Cancel,
    /// `MBUTT0` — panel/main menu button.
    Button,
    /// `IGRID0` — the grid display toggle (`GameManager_ProcessKey`,
    /// `game_manager.cpp:5516`: `G`/`Shift+G`).
    Grid,
    /// `NHELP0` — `Help` button of the setup screen.
    Help,
    /// `IOPEN0` — the left panel cover halves slide apart at the start of a match
    /// (`MenuLandingSequence::OpenPanel`, `menulandingsequence.cpp:114`).
    PanelOpen,
    /// `ICLOS0` — the cover halves slide back over the interface when the match
    /// ends (`MenuLandingSequence::ClosePanel`, `menulandingsequence.cpp:148`).
    PanelClose,
    /// `NHUMN0` — choosing «Human» in the player slot.
    PlayerHuman,
    /// `NCOMP0` — choosing «Computer».
    PlayerComputer,
    /// `NNONE0` — choosing «None».
    PlayerNone,
    /// `NCLAN0` — opening the clan selection.
    PlayerClan,
    /// `V_M049` — placing a build site (`GameManager_PathBuild`).
    BuildSitePlaced,
    /// `V_M210` — repair (`GameManager_RepairUnit`).
    Repair,
    /// `V_M085` — refuel/recharge (`GameManager_ReloadUnit`).
    Reload,
    /// `V_M224` — cargo transfer (`GameManager_TransferCargo`).
    Transfer,
    /// `V_M243` — «%s has been captured!» on the saboteur's client
    /// (`GameManager_NotifyEvent`, `game_manager.cpp:3489-3494`).
    CaptureAttacker,
    /// `V_M239` — «Enemy unit captured.» on the victim's client
    /// (`UnitsManager_CaptureUnit`, `units_manager.cpp:4347-4350`).
    CaptureVictim,
    /// `V_M249` — «%s has been disabled!» on the saboteur's client
    /// (`game_manager.cpp:3496-3501`).
    DisableAttacker,
    /// `V_M244` — «Enemy unit disabled for %i turns.» on the victim's client
    /// (`UnitsManager_DisableUnit`, `units_manager.cpp:4432`).
    DisableVictim,
    /// `V_M007` — «Unable to capture/disable enemy unit.» on the revealed
    /// saboteur's client (`UnitsManager_AttemptStealthAction`,
    /// `units_manager.cpp:4326`).
    SabotageFailedAttacker,
    /// `V_M012` — «Attempt to capture/disable %s!» on the revealed victim's client
    /// (`GameManager_NotifyEvent(parent, 4 | 5)`, `game_manager.cpp:3506/3513`).
    SabotageAttemptVictim,
    /// `V_M215` — the turn-start announcement when **one** new unit with a build
    /// time above one turn is ready (`GameManager_ReportNewUnitsMessage`,
    /// `game_manager.cpp:8158-8165`).
    TurnNewUnit,
    /// `V_M206` — the same announcement for several new units
    /// (`game_manager.cpp:8166-8173`).
    TurnNewUnits,
    /// `RADRPING` — a player-team `RadarPing` of `UnitInfo::SpotByTeam`
    /// (`unitinfo.cpp:3711-3717`). An effect, not a voice.
    RadarPing,
    /// `V_M070` — «Enemy %s in radar range.» off-screen (`GameManager_NotifyEvent`
    /// event 0, `game_manager.cpp:3465-3467`).
    EnemySpotted,
    /// `V_M229` — «%s under attack!» off-screen (`:3477-3479`).
    UnderAttack,
    /// `V_M234` — «%s has been destroyed!» off-screen (`:3484-3485`).
    UnitDestroyed,
    /// `V_M250` — reaction fire of an own off-screen unit that is not selected
    /// (`UnitsManager_ReactionsToEnemy`, `units_manager.cpp:4737`/`:4914`).
    ReactionFire,
    /// `V_M201` — an own submarine surfaced by an enemy `SpotByTeam`
    /// (`unitinfo.cpp:2836-2837`).
    SubmarineSpotted,
    /// `V_M276` — the first gold income of a powered gold refinery
    /// (`UnitInfo::UpdateProduction`, `unitinfo.cpp:2924-2925`).
    GoldEarned,
    /// `V_M270` — the selected unit runs low on ammo
    /// (`UnitInfo::UpdateProduction`, `:2943-2944`).
    AmmoLow,
    /// `V_M094` — «No path» of the selected unit (`PathRequest`, `pathrequest.cpp:181-182`).
    PathBlocked,
    /// `V_M053` — the match-start advisor line (`GameManager_InitGame`,
    /// `game_manager.cpp:2510-2511`).
    TurnStart,
    /// `V_M272` — the 20 s warning of the turn timer (`GameManager_DrawTurnTimer`,
    /// `game_manager.cpp:2200`).
    TimerWarning,
    /// `V_M275` — the turn timer expired (`:2203`).
    TimerExpired,
    /// `V_M278` — «Select starting location.» (`game_manager.cpp:1341-1342`).
    SelectStartingLocation,
    /// `V_M013` — «Game saved.» (`SaveLoadMenu_Save`, `saveloadmenu.cpp:621-624`).
    GameSaved,
    /// `V_M283` — the victory line of the game-over screen (`menu.cpp:484`).
    Victory,
    /// `V_M010` — the defeat line of the game-over screen (`menu.cpp:487`).
    Defeat,
    /// `V_M089` — `RepairShopMenu_OnClick_ReloadAll` (`repairshopmenu.cpp:871`).
    RepairShopReload,
    /// `V_M211` — `RepairShopMenu_OnClick_RepairAll` (`repairshopmenu.cpp:892`).
    RepairShopRepair,
    /// A team-dependent voice — the oracle adds `team * N` to the first resource id.
    TeamVoice {
        /// The voice family.
        event: TeamVoiceEvent,
        /// The team slot that shapes the id.
        team: TeamId,
    },
}

impl Sfx {
    /// Resource name in `MAX.RES` (`AudioPlayer::play_once`).
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Click => "KCARG0",
            Self::Done => "NDONE0",
            Self::Cancel => "NCANC0",
            Self::Button => "MBUTT0",
            Self::Grid => "IGRID0",
            Self::Help => "NHELP0",
            Self::PanelOpen => "IOPEN0",
            Self::PanelClose => "ICLOS0",
            Self::PlayerHuman => "NHUMN0",
            Self::PlayerComputer => "NCOMP0",
            Self::PlayerNone => "NNONE0",
            Self::PlayerClan => "NCLAN0",
            Self::BuildSitePlaced => "V_M049",
            Self::Repair => "V_M210",
            Self::Reload => "V_M085",
            Self::Transfer => "V_M224",
            Self::CaptureAttacker => "V_M243",
            Self::CaptureVictim => "V_M239",
            Self::DisableAttacker => "V_M249",
            Self::DisableVictim => "V_M244",
            Self::SabotageFailedAttacker => "V_M007",
            Self::SabotageAttemptVictim => "V_M012",
            Self::TurnNewUnit => "V_M215",
            Self::TurnNewUnits => "V_M206",
            Self::RadarPing => "RADRPING",
            Self::EnemySpotted => "V_M070",
            Self::UnderAttack => "V_M229",
            Self::UnitDestroyed => "V_M234",
            Self::ReactionFire => "V_M250",
            Self::SubmarineSpotted => "V_M201",
            Self::GoldEarned => "V_M276",
            Self::AmmoLow => "V_M270",
            Self::PathBlocked => "V_M094",
            Self::TurnStart => "V_M053",
            Self::TimerWarning => "V_M272",
            Self::TimerExpired => "V_M275",
            Self::SelectStartingLocation => "V_M278",
            Self::GameSaved => "V_M013",
            Self::Victory => "V_M283",
            Self::Defeat => "V_M010",
            Self::RepairShopReload => "V_M089",
            Self::RepairShopRepair => "V_M211",
            Self::TeamVoice { event, team } => event.tag(team),
        }
    }

    /// This is a voice (`V_*`), not an SFX: controlled by `disable_voice`.
    pub const fn is_voice(self) -> bool {
        matches!(
            self,
            Self::BuildSitePlaced
                | Self::Repair
                | Self::Reload
                | Self::Transfer
                | Self::CaptureAttacker
                | Self::CaptureVictim
                | Self::DisableAttacker
                | Self::DisableVictim
                | Self::SabotageFailedAttacker
                | Self::SabotageAttemptVictim
                | Self::TurnNewUnit
                | Self::TurnNewUnits
                | Self::EnemySpotted
                | Self::UnderAttack
                | Self::UnitDestroyed
                | Self::ReactionFire
                | Self::SubmarineSpotted
                | Self::GoldEarned
                | Self::AmmoLow
                | Self::PathBlocked
                | Self::TurnStart
                | Self::TimerWarning
                | Self::TimerExpired
                | Self::SelectStartingLocation
                | Self::GameSaved
                | Self::Victory
                | Self::Defeat
                | Self::RepairShopReload
                | Self::RepairShopRepair
                | Self::TeamVoice { .. }
        )
    }
}

// ---------------------------------------------------------------------------
// Unit sounds (combat) — SC_UNITS
// ---------------------------------------------------------------------------

/// Sound JSON table (`tools/gen_unit_sfx.py` from `SC_UNITS`).
pub const UNIT_SFX_JSON: &str = include_str!("../data/unit_sfx.json");

/// `Unit::SoundEffectInfo` (`unit.hpp:64-70`) for one `SfxType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitSfxInfo {
    /// `MAX.RES` resource tag (`TANK14` → `tank14.spw`).
    pub tag: &'static str,
    /// Volume 0..100 from `SC_UNITS` (`SoundManager::PlaySfx`: `volume / 100`).
    pub volume: u8,
    /// `is_default` C++: the unit did not define its own sound and played
    /// `default_sound_effects` (`units.cpp:288`).
    pub is_default: bool,
    /// `sfx_types.persistent` (`SC_UNITS`): the sound occupies the single
    /// persistent unit slot, so it starts only on a kind change
    /// (`sound_manager.cpp:431-435`) and is replaced (faded out) by the next one
    /// (`:783-789`).
    pub persistent: bool,
    /// `sfx_types.infinite_looping` (`SC_UNITS`): `loop_count = -1`
    /// (`sound_manager.cpp:468`), i.e. the clip repeats until it is replaced.
    pub looping: bool,
}

/// A unit sound ready to play: the resource tag and gain 0..1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CombatSfx {
    /// Resource tag (`AudioPlayer::play_gain`).
    pub tag: &'static str,
    /// Volume from the unit table (`volume / 100`), already attenuated by the
    /// camera distance/zoom where a camera is known.
    pub gain: f32,
    /// `is_default` (diagnostics/tests).
    pub is_default: bool,
    /// `sfx_types.persistent` (`SC_UNITS`).
    pub persistent: bool,
    /// `sfx_types.infinite_looping` (`SC_UNITS`) — play with
    /// [`crate::audio::PlayMode::Loop`] and keep it until it is replaced.
    pub looping: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct UnitSfxJson {
    resource: String,
    volume: u8,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    persistent: bool,
    #[serde(default)]
    looping: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct UnitSfxRecord {
    token: String,
    #[serde(default)]
    idle: Option<UnitSfxJson>,
    #[serde(default)]
    drive: Option<UnitSfxJson>,
    #[serde(default)]
    stop: Option<UnitSfxJson>,
    #[serde(default)]
    building: Option<UnitSfxJson>,
    #[serde(default)]
    turret: Option<UnitSfxJson>,
    fire: Option<UnitSfxJson>,
    hit: Option<UnitSfxJson>,
    expload: Option<UnitSfxJson>,
}

#[derive(Debug, Deserialize)]
struct UnitSfxFile {
    units: Vec<UnitSfxRecord>,
}

/// Parsed table (index — [`UnitType`] as `usize`).
fn unit_sfx_table() -> &'static [UnitSfxRecord] {
    static TABLE: OnceLock<Vec<UnitSfxRecord>> = OnceLock::new();

    TABLE
        .get_or_init(|| {
            serde_json::from_str::<UnitSfxFile>(UNIT_SFX_JSON)
                .map(|file| file.units)
                .unwrap_or_default()
        })
        .as_slice()
}

/// `Unit::GetSoundEffect(SfxType)` (`unit.hpp`, `units.cpp`): the resource and volume
/// of the unit sound as chosen by `ParseSoundEffects` (`units.cpp:228-290`).
///
/// `None` — the type is outside the table or `INVALID_ID` (no sound).
pub fn unit_sound(unit_type: UnitType, kind: UnitSoundKind) -> Option<UnitSfxInfo> {
    let record = unit_sfx_table().get(unit_type as usize)?;

    let entry = match kind {
        UnitSoundKind::Idle => record.idle.as_ref(),
        UnitSoundKind::Drive => record.drive.as_ref(),
        UnitSoundKind::Stop => record.stop.as_ref(),
        UnitSoundKind::Building => record.building.as_ref(),
        UnitSoundKind::Turret => record.turret.as_ref(),
        UnitSoundKind::Fire => record.fire.as_ref(),
        UnitSoundKind::Hit => record.hit.as_ref(),
        UnitSoundKind::Explode => record.expload.as_ref(),
    }?;

    Some(UnitSfxInfo {
        tag: entry.resource.as_str(),
        volume: entry.volume,
        is_default: entry.default,
        persistent: entry.persistent,
        looping: entry.looping,
    })
}

/// Simulation event → combat sound (`SoundManager::PlaySfx`).
///
/// Volume — `volume / 100` from `SC_UNITS` (`sound_manager.cpp:479-482`:
/// `const float volume = sfx_info.volume / 100.0f`), before the camera
/// attenuation of [`CameraAttenuation`] (the caller applies it where the camera
/// is known: `PlaySfx` multiplies by `GetDistanceAttenuation` and
/// `GetZoomAttenuation` in the same job, `:483-484`).
pub fn combat_sound(event: UnitSound) -> Option<CombatSfx> {
    let info = unit_sound(event.unit_type, event.kind)?;

    Some(CombatSfx {
        tag: info.tag,
        gain: f32::from(info.volume) / 100.0,
        is_default: info.is_default,
        persistent: info.persistent,
        looping: info.looping,
    })
}

// ---------------------------------------------------------------------------
// Camera attenuation — SoundManager::GetDistanceAttenuation/GetZoomAttenuation
// ---------------------------------------------------------------------------

/// `SOUND_MANAGER_ATTENUATION_RANGE` (`sound_manager.cpp:52`): grid cells over
/// which a positional effect fades to silence. Fixed, not relative to the map.
pub const ATTENUATION_RANGE: i32 = 112;

/// Zoom level above which no attenuation applies
/// (`no_attenuation_threshold`, `sound_manager.cpp:860`).
pub const NO_ZOOM_ATTENUATION: u32 = 32;
/// Zoom level at which the zoom attenuation is at its minimum of 0.5
/// (`minimum_zoom_level`, `sound_manager.cpp:861`).
pub const MIN_ZOOM_ATTENUATION_LEVEL: u32 = 4;

/// `SoundManager::GetDistanceAttenuation` (`sound_manager.cpp:853-857`):
/// `1 - min(max(|dx|, |dy|), 112) / 112` — Chebyshev distance in cells from the
/// map-view center to the unit.
pub fn distance_attenuation(distance_x: i32, distance_y: i32) -> f32 {
    let distance = distance_x.max(distance_y).clamp(0, ATTENUATION_RANGE);

    1.0 - distance as f32 / ATTENUATION_RANGE as f32
}

/// `SoundManager::GetZoomAttenuation` (`sound_manager.cpp:859-870`).
///
/// `1.0` from zoom 32 (the default 1:1 game zoom) up; `0.5` at zoom 4 and linear
/// in between, so a zoomed-out camera hears the engine at half volume.
pub fn zoom_attenuation(zoom: u32) -> f32 {
    if zoom < NO_ZOOM_ATTENUATION {
        0.5 + 0.5 * (zoom as f32 - MIN_ZOOM_ATTENUATION_LEVEL as f32)
            / (NO_ZOOM_ATTENUATION - MIN_ZOOM_ATTENUATION_LEVEL) as f32
    } else {
        1.0
    }
}

/// Camera state of the positional volume of `SoundManager::PlaySfx`.
///
/// The oracle keeps `GameManager_MapView` in **map cells**
/// (`GameManager_MapWindowDrawBounds.ulx / GFX_MAP_TILE_SIZE`,
/// `game_manager.cpp:1623-1626`) and measures the sound distance from its center:
/// `grid_center = (MapView.ulx + MapView.lrx) / 2` (`sound_manager.cpp:471-475`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraAttenuation {
    /// Map-view center in cells (`(ulx + lrx) / 2`, integer division).
    pub center: Point,
    /// `Gfx_ZoomLevel` (pixels per cell; 64 is 1:1).
    pub zoom: u32,
}

impl CameraAttenuation {
    /// Camera for a map-view center in cells and a zoom level.
    pub fn new(center: Point, zoom: u32) -> Self {
        Self { center, zoom }
    }

    /// Camera of a rendered map viewport.
    ///
    /// Uses the **visible** cell range, exactly like `GameManager_MapView`: its
    /// center is `(ulx + lrx) / 2` of the cells that cover the map window, which
    /// at the window edges is clamped by the map, not by the camera center.
    pub fn for_viewport(viewport: &max_render::viewport::Viewport) -> Self {
        let center = viewport.visible_tiles().map_or(Point::new(0, 0), |range| {
            Point::new(
                ((i32::from(range.x0) + i32::from(range.x1)) / 2) as i16,
                ((i32::from(range.y0) + i32::from(range.y1)) / 2) as i16,
            )
        });

        Self::new(center, viewport.zoom())
    }

    /// `GetDistanceAttenuation * GetZoomAttenuation` for a unit at `grid`
    /// (`sound_manager.cpp:483-484`).
    pub fn volume(&self, grid: Point) -> f32 {
        let distance_x = (i32::from(grid.x) - i32::from(self.center.x)).unsigned_abs() as i32;
        let distance_y = (i32::from(grid.y) - i32::from(self.center.y)).unsigned_abs() as i32;

        distance_attenuation(distance_x, distance_y) * zoom_attenuation(self.zoom)
    }

    /// Base volume of a unit sound after the camera attenuation
    /// (`volume_1 = volume_2 * distance * zoom`, `sound_manager.cpp:482-484`).
    pub fn apply(&self, sound: CombatSfx, grid: Point) -> CombatSfx {
        CombatSfx {
            gain: sound.gain * self.volume(grid),
            ..sound
        }
    }
}

/// Size of the sound table (diagnostics/tests): must be [`UNIT_END`].
pub fn unit_sfx_count() -> usize {
    let count = unit_sfx_table().len();

    debug_assert!(
        count == 0 || count == UNIT_END as usize,
        "unit_sfx.json: {} записей вместо {}",
        count,
        UNIT_END
    );

    count
}

/// C++ type token (`TANK`, …) in the sound table; `""` — no record.
pub fn unit_sfx_token(unit_type: UnitType) -> &'static str {
    unit_sfx_table()
        .get(unit_type as usize)
        .map_or("", |record| record.token.as_str())
}

/// Status voice of the selected unit — `GameManager_PlayUnitStatusVoice`
/// (`game_manager.cpp:7943-8036`).
///
/// Returns `(V_START, status)`: C++ first plays `V_START`/`V_START2`,
/// then — the voice by the unit state. The conditions are repeated in C++ order.
pub fn unit_status_voice(unit: &max_core::unit::UnitInfo) -> (&'static str, Option<&'static str>) {
    use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
    use max_core::unit_values::{ATTRIB_AMMO, ATTRIB_HITS};

    let ammo_base = unit.base_values.get_attribute(ATTRIB_AMMO);
    let hits_base = unit.base_values.get_attribute(ATTRIB_HITS);

    let ammo_depleted = ammo_base != 0 && unit.ammo == 0;
    let ammo_low = ammo_base != 0 && i32::from(unit.ammo) <= ammo_base / 4;
    // Instance class: C++ checks the bits `MOBILE_AIR|MOBILE_SEA|MOBILE_LAND`
    // (= the domain is defined) and `STATIONARY` (= `!is_mobile()`).
    let mobile = unit.environment().is_some();
    let movement_exhausted = mobile && unit.speed == 0;
    let critical = (mobile || !unit.is_mobile()) && i32::from(unit.hits) <= hits_base / 4;
    let damaged = (mobile || !unit.is_mobile()) && i32::from(unit.hits) <= hits_base / 2;

    let status = if ammo_depleted {
        Some("V_M142")
    } else if ammo_low {
        Some("V_M138")
    } else if movement_exhausted {
        Some("V_M145")
    } else if critical {
        Some("V_M154")
    } else if damaged {
        Some("V_M150")
    } else if unit.unit_type == UnitType::Surveyor {
        Some("V_M191")
    } else if unit.orders == UnitOrder::MoveToAttack {
        Some("V_M196")
    } else if matches!(unit.orders, UnitOrder::Await | UnitOrder::Move) && unit.laying_state == 2 {
        Some("V_M181")
    } else if matches!(unit.orders, UnitOrder::Await | UnitOrder::Move) && unit.laying_state == 1 {
        Some("V_M186")
    } else if unit.orders == UnitOrder::Clear {
        Some("V_M171")
    } else if unit.orders == UnitOrder::Sentry && mobile {
        Some("V_M158")
    } else if unit.orders == UnitOrder::Build {
        match unit.state {
            UnitOrderState::BuildingReady => Some("V_M162"),
            UnitOrderState::UnitReady => Some("V_M166"),
            _ => Some("V_M284"),
        }
    } else if unit.unit_type == UnitType::ResearchCentre && unit.orders == UnitOrder::PowerOn {
        // C++ additionally checks `turns_to_complete == 0`; in the port the counter
        // lives in `GameState`, so V_M093 plays when a powered-on
        // Research Center is selected (see `App::select_unit`).
        Some("V_M093")
    } else if mobile {
        Some("V_M001")
    } else {
        None
    };

    ("V_START", status)
}

#[cfg(test)]
#[path = "sfx_tests.rs"]
mod tests;
