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
use serde::Deserialize;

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
