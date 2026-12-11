//! Application assets: `MAX.RES`, `PATCHES.RES`, `COLOR.PAL` and unit sprites.
//!
//! The module is the only place in `max_app` that knows about the game files. It
//! assembles [`Assets`] from them:
//!
//! * [`ResArchive`] for `MAX.RES` and `PATCHES.RES` (maps, sprites, data);
//! * the planet [`WrlMap`] from `MAX.RES` (the original game archive contains
//!   `SNOW_1`…`DESERT_6`, not separate `.WRL` files);
//! * [`Palette`] + [`BrightnessLut`] from `COLOR.PAL` (rendering [`max_render`]);
//! * [`SpriteSheet`] and [`ShadowSheet`] for unit types from [`UNIT_SPRITES`].
//!
//! Only the absence/corruption of the mandatory files and the planet map is
//! considered an error. An individual sprite missing from the archive is a warning in
//! [`Assets::warnings`]: the client must show the map and marker units even on
//! an incomplete data set.

use anyhow::{Context, Result};
use max_assets::flic::Flic;
use max_assets::sprite::{FrameInfo, ShadowFrame, SpriteFrame};
use max_assets::{
    decode_shadow, decode_sprite, BigImage, CursorSet, ResArchive, ResourceMarkers, ShadowSheet,
    SimpleImage, SpriteSheet, WrlMap,
};
use max_core::enums::{Planet, UnitType};
use max_render::palette::{BrightnessLut, Palette};

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::AppConfig;

// The `assets` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::assets::*` paths are unchanged.
mod load;
mod paths;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::load::resolved_world_dir;
pub use self::paths::data_search_roots;
pub(crate) use self::paths::data_search_roots_from;
pub(crate) use self::paths::exe_search_roots;
pub(crate) use self::paths::find_max_res_in;
pub(crate) use self::paths::flc_index;
pub(crate) use self::paths::mve_index;
pub use self::paths::resolve_color_pal;
#[cfg(test)]
pub(crate) use self::paths::resolve_color_pal_at;
pub use self::paths::resolve_max_res;
pub(crate) use self::paths::resolve_max_res_at;
pub use self::paths::resolve_patches_res;
#[cfg(test)]
pub(crate) use self::paths::resolve_patches_res_at;
pub use self::paths::world_asset_name;

/// `MAX.RES` resource names for the 24 planets — `SNOW_1 + world_index`
/// (`resource_manager.cpp:1183`, `ResourceID` 0x76E…0x785).
pub const WORLD_ASSETS: [&str; 24] = [
    "SNOW_1", "SNOW_2", "SNOW_3", "SNOW_4", "SNOW_5", "SNOW_6", "CRATER_1", "CRATER_2", "CRATER_3",
    "CRATER_4", "CRATER_5", "CRATER_6", "GREEN_1", "GREEN_2", "GREEN_3", "GREEN_4", "GREEN_5",
    "GREEN_6", "DESERT_1", "DESERT_2", "DESERT_3", "DESERT_4", "DESERT_5", "DESERT_6",
];

/// Planet pictures by groups of 6 (`SNOW_PIC + world/6`,
/// `planetselectmenu.cpp:94`, `resourcetable.hpp:1925-1928`).
pub const PLANET_GROUP_PICTURES: [&str; 4] = ["SNOW_PIC", "CRTR_PIC", "GREN_PIC", "DSRT_PIC"];

/// Where to look for `PATCHES.RES` if [`AppConfig::patches_res`] does not exist.
///
/// The paths are relative: to the repository root, the current directory and the
/// [`AppConfig::max_res`] directory. The first — the headless server template the live
/// smoke is launched from; the second — the repository's usual `assets/`; the third —
/// the C++ port's shared directory (`origins/max-cpp-port/assets/`), where `PATCHES.RES`
/// lies in this checkout.
pub const PATCHES_RES_FALLBACKS: [&str; 3] = [
    "bin/linux-server-template/PATCHES.RES",
    "assets/PATCHES.RES",
    "origins/max-cpp-port/assets/PATCHES.RES",
];

/// Data directory names at the delivery root, in priority order.
///
/// * `origins/max-original` — the development checkout (the Interplay oracle directory);
/// * `data` — the portable install layout (`<install-dir>/data/MAX.RES`, …,
///   `distro-installers.md` §B).
///
/// The first marker found next to the executable wins, so a development
/// checkout keeps its layout while an installed game is found by `data/`.
pub const DATA_DIR_NAMES: [&str; 2] = ["origins/max-original", "data"];
/// Development-checkout data directory name (`DATA_DIR_NAMES[0]`).
pub const DATA_DIR_NAME: &str = "origins/max-original";
/// Main data archive name.
pub const MAX_RES_NAME: &str = "MAX.RES";
/// Mission rules archive name (lives in the data directory of a portable build).
pub const PATCHES_RES_NAME: &str = "PATCHES.RES";
/// Palette name.
pub const COLOR_PAL_NAME: &str = "COLOR.PAL";

/// Which unit types are loaded from `MAX.RES` into [`Assets`].
///
/// This is a line-by-line port of `SC_UNITS` (`assets/PATCHES.RES`,
/// `Units::LoadResource`): the `sprite` field (`Unit::GetSprite()`) and `shadow`
/// (`Unit::GetShadow()`; `None` — `INVALID_ID`). Order — [`UnitType`]
/// (0x00–0x5C, all 93 `UNIT_END` types), so **every** original unit
/// is drawn on the map with a sprite: body + shadow + a separate turret from `D_*`
/// (`Unit::GetFrameInfo()`), not with a team marker. The HUD portrait
/// (`panels::draw_portrait`), `BuildMenu` and `UpgradeMenu` take the same records
/// through [`Assets::sprite`].
///
/// Format: `(type, sprite name, shadow name)`. In the original the shadows are truncated to 8
/// characters (`S_` + the first 6 letters of the name), so the names are given explicitly.
///
/// The list covers not only mobile units but also **buildings**, debris,
/// mines, explosions and projectiles: in M.A.X. these are also `UnitType`s with a sprite from
/// `MAX.RES`.
///
/// Two discrepancies of the game data itself (not of the table) — see
/// [`UNIT_TYPES_WITHOUT_SPRITE_DATA`] and [`UNIT_TYPES_WITHOUT_SHADOW_DATA`]:
/// `MASTER` has no body resource either in `MAX.RES` or `PATCHES.RES`, and
/// `SUBMARNE` — the `S_SUBMAR` shadow. The original in these cases simply draws
/// nothing (`UnitInfo::RenderSprite`/`RenderShadow` check the data pointer);
/// the Rust client keeps the team marker for `MASTER`.
pub const UNIT_SPRITES: [(UnitType, &str, Option<&str>); 93] = [
    // --- buildings and stationary objects ---------------------------------
    (UnitType::GoldRefinery, "COMMTWR", Some("S_COMMTW")),
    (UnitType::PowerStation, "POWERSTN", Some("S_POWERS")),
    (UnitType::PowerGenerator, "POWGEN", Some("S_POWGEN")),
    (UnitType::Barracks, "BARRACKS", Some("S_BARRAC")),
    (UnitType::MonopoleMine, "SHIELDGN", Some("S_SHIELD")),
    (UnitType::Radar, "RADAR", Some("S_RADAR")),
    (UnitType::MaterialStorage, "ADUMP", Some("S_ADUMP")),
    (UnitType::FuelStorage, "FDUMP", Some("S_FDUMP")),
    (UnitType::GoldVault, "GOLDSM", Some("S_GOLDSM")),
    (UnitType::Depot, "DEPOT", Some("S_DEPOT")),
    (UnitType::Hangar, "HANGAR", Some("S_HANGAR")),
    (UnitType::Dock, "DOCK", Some("S_DOCK")),
    (UnitType::Connector, "CNCT_4W", Some("S_CNCT4W")),
    (UnitType::LargeRubble, "LRGRUBLE", Some("S_LRGRBL")),
    (UnitType::SmallRubble, "SMLRUBLE", Some("S_SMLRBL")),
    // Films — flat decals, no shadow in SC_UNITS (`INVALID_ID`).
    (UnitType::LargeTape, "LRGTAPE", None),
    (UnitType::SmallTape, "SMLTAPE", None),
    (UnitType::LargeSlab, "LRGSLAB", Some("S_LRGSLA")),
    (UnitType::SmallSlab, "SMLSLAB", Some("S_SMLSLA")),
    (UnitType::LargeCones, "LRGCONES", Some("S_LRGCON")),
    (UnitType::SmallCones, "SMLCONES", Some("S_SMLCON")),
    (UnitType::Road, "ROAD", Some("S_ROAD")),
    (UnitType::LandingPad, "LANDPAD", Some("S_LANDPA")),
    (UnitType::Shipyard, "SHIPYARD", Some("S_SHIPYA")),
    (UnitType::LightVehiclePlant, "LIGHTPLT", Some("S_LIGHTP")),
    (UnitType::HeavyVehiclePlant, "LANDPLT", Some("S_LANDPL")),
    (UnitType::SupportPlant, "SUPRTPLT", Some("S_SUPRTP")),
    (UnitType::AirUnitsPlant, "AIRPLT", Some("S_AIRPLT")),
    (UnitType::Habitat, "HABITAT", Some("S_HABITA")),
    (UnitType::ResearchCentre, "RESEARCH", Some("S_RESEAR")),
    (UnitType::EcoSphere, "GREENHSE", Some("S_GREENH")),
    (UnitType::RecreationCenter, "RECCENTR", Some("S_RECCEN")),
    (UnitType::TrainingHall, "TRAINHAL", Some("S_TRAINH")),
    (UnitType::WaterPlatform, "WTRPLTFM", Some("S_WTRPLT")),
    // --- defensive turrets, mines, explosions -----------------------------
    (UnitType::GunTurret, "GUNTURRT", Some("S_GUNTUR")),
    (UnitType::AntiAir, "ANTIAIR", Some("S_ANTIAI")),
    (UnitType::Artillery, "ARTYTRRT", Some("S_ARTYTR")),
    (UnitType::MissileLauncher, "ANTIMSSL", Some("S_ANTIMS")),
    (UnitType::ConcreteBlock, "BLOCK", Some("S_BLOCK")),
    (UnitType::Bridge, "BRIDGE", Some("S_BRIDGE")),
    (UnitType::MiningStation, "MININGST", Some("S_MINING")),
    (UnitType::LandMine, "LANDMINE", Some("S_LANDMI")),
    // Mine/explosions — no shadow in SC_UNITS (`INVALID_ID`).
    (UnitType::SeaMine, "SEAMINE", None),
    (UnitType::LandExplosion, "LNDEXPLD", None),
    (UnitType::AirExplosion, "AIREXPLD", None),
    (UnitType::SeaExplosion, "SEAEXPLD", None),
    (UnitType::BuildingExplosion, "BLDEXPLD", None),
    (UnitType::HitExplosion, "HITEXPLD", None),
    // --- ground vehicles and infantry -------------------------------------
    // `MASTER` — the only type without a body resource (see below).
    (UnitType::MasterBuilder, "MASTER", Some("S_MASTER")),
    (UnitType::Constructor, "CONSTRCT", Some("S_CONSTR")),
    (UnitType::Scout, "SCOUT", Some("S_SCOUT")),
    (UnitType::Tank, "TANK", Some("S_TANK")),
    (UnitType::AssaultGun, "ARTILLRY", Some("S_ARTILL")),
    (UnitType::RocketLauncher, "ROCKTLCH", Some("S_ROCKTL")),
    (UnitType::MissileCrawler, "MISSLLCH", Some("S_MISSLL")),
    (UnitType::MobileAntiAir, "SP_FLAK", Some("S_FLAK")),
    (UnitType::MineLayer, "MINELAYR", Some("S_MINELA")),
    (UnitType::Surveyor, "SURVEYOR", Some("S_SURVEY")),
    (UnitType::Scanner, "SCANNER", Some("S_SCANNE")),
    (UnitType::SupplyTruck, "SPLYTRCK", Some("S_SPLYTR")),
    (UnitType::GoldTruck, "GOLDTRCK", Some("S_GOLDTR")),
    (UnitType::Engineer, "ENGINEER", Some("S_ENGINE")),
    (UnitType::Bulldozer, "BULLDOZR", Some("S_BULLDO")),
    (UnitType::RepairUnit, "REPAIR", Some("S_REPAIR")),
    (UnitType::FuelTruck, "FUELTRCK", Some("S_FUELTR")),
    (
        UnitType::ArmouredPersonnelCarrier,
        "CLNTRANS",
        Some("S_CLNTRA"),
    ),
    (UnitType::Infiltrator, "COMMANDO", Some("S_COMMAN")),
    (UnitType::Infantry, "INFANTRY", Some("S_INFANT")),
    // --- navy -------------------------------------------------------------
    (UnitType::Escort, "FASTBOAT", Some("S_FASTBO")),
    (UnitType::Corvette, "CORVETTE", Some("S_CORVET")),
    (UnitType::Gunboat, "BATTLSHP", Some("S_BATTLS")),
    // `S_SUBMAR` is declared in SC_UNITS, but there is no resource in the game data.
    (UnitType::Submarine, "SUBMARNE", Some("S_SUBMAR")),
    (UnitType::SeaTransport, "SEATRANS", Some("S_SEATRA")),
    (UnitType::MissileCruiser, "MSSLBOAT", Some("S_MSSLBO")),
    (UnitType::SeaMineLayer, "SEAMNLYR", Some("S_SEAMNL")),
    (UnitType::CargoShip, "CARGOSHP", Some("S_CARGOS")),
    // --- aviation ---------------------------------------------------------
    (UnitType::Fighter, "FIGHTER", Some("S_FIGHTE")),
    (UnitType::Bomber, "BOMBER", Some("S_BOMBER")),
    (UnitType::AirTransport, "AIRTRANS", Some("S_AIRTRA")),
    (UnitType::Awac, "AWAC", Some("S_AWAC")),
    // --- aliens -----------------------------------------------------------
    (UnitType::Juggernaut, "JUGGRNT", Some("S_JUGGRN")),
    (UnitType::AlienTank, "ALNTANK", Some("S_ALNTAN")),
    (UnitType::AlienAssaultGun, "ALNASGUN", Some("S_ALNASG")),
    (UnitType::AlienPlane, "ALNPLANE", Some("S_ALNPLA")),
    // --- projectiles and trails (`MISSILE_UNIT` units, without shadows) ---
    (UnitType::Rocket, "ROCKET", None),
    (UnitType::Torpedo, "TORPEDO", None),
    (UnitType::AlienMissile, "ALNMISSL", None),
    (UnitType::AlienTankBall, "ALNTBALL", None),
    (UnitType::AlienArtilleryBall, "ALNABALL", None),
    (UnitType::RocketSmoke, "RKTSMOKE", None),
    (UnitType::TorpedoBubble, "TRPBUBLE", None),
    // --- extraction and decor ---------------------------------------------
    (UnitType::Harvester, "HARVSTER", Some("S_HARVST")),
    (UnitType::DeadWaldo, "WALDO", None),
];

/// Types for which `SC_UNITS` defines a sprite but the game data has no resource.
///
/// `MASTER` (Master Builder): neither `MAX.RES` nor `PATCHES.RES` has `MASTER` or
/// `S_MASTER` (the game directory contains an orphaned `MASTR17.SPW`, but there is no
/// reference to it in the archives). C++ `UnitInfo::RenderSprite` checks
/// `sprite_data != null` and in this case draws nothing; the Rust client
/// keeps the team marker — this is the **only** type on the map without a sprite.
pub const UNIT_TYPES_WITHOUT_SPRITE_DATA: [UnitType; 1] = [UnitType::MasterBuilder];

/// Types whose `SC_UNITS` references an `S_*` shadow missing from the game
/// data (neither in `MAX.RES` nor in `PATCHES.RES`).
///
/// `SUBMARNE` → `S_SUBMAR`: the original draws the submarine without a shadow, the port too
/// (`LoadedSprite::shadow` remains `None`).
pub const UNIT_TYPES_WITHOUT_SHADOW_DATA: [UnitType; 1] = [UnitType::Submarine];

/// Loaded sprite of one unit type.
#[derive(Debug, Clone)]
pub struct LoadedSprite {
    /// Unit type (the lookup key).
    pub unit_type: UnitType,
    /// Resource name in `MAX.RES` (`TANK`, `INFANTRY`, …).
    pub sprite_name: String,
    /// Shadow resource name, if the shadow was in the archive and parsed.
    pub shadow_name: Option<String>,
    /// Normal sprite frames.
    pub sheet: SpriteSheet,
    /// Shadow frames (darkening of the already drawn map).
    pub shadow: Option<ShadowSheet>,
    /// `Unit::GetFrameInfo()` from the `D_*` resource: the turret frame base and
    /// `angle_offsets` for its overlay (`None` — no resource/not parsed).
    pub frame_info: Option<FrameInfo>,
}

impl LoadedSprite {
    /// Body frame by an explicit index (`GetSpriteFrame`).
    ///
    /// Needed when the frame index is chosen by the calling layer (e.g.
    /// a powered-on building draws `image_base + 1`, see
    /// `render::unit_frame_index`). If the index is outside the sprite,
    /// frame 0 is returned — like the [`Self::frame_for`] fallback.
    pub fn frame_at(&self, index: usize) -> Option<&max_assets::sprite::SpriteFrame> {
        self.sheet.frame(index).or_else(|| self.sheet.frame(0))
    }

    /// Shadow frame by the same index as [`Self::frame_at`].
    ///
    /// The shadow may have fewer frames than the body (or none at all) —
    /// then the last available/frame 0 is taken.
    pub fn shadow_at(&self, index: usize) -> Option<&max_assets::sprite::ShadowFrame> {
        let shadow = self.shadow.as_ref()?;
        let last = shadow.len().checked_sub(1)?;

        shadow.frame(index.min(last)).or_else(|| shadow.frame(0))
    }

    /// Frame for a unit: `image_base + angle` wrapped in `frame(0)`.
    ///
    /// The original layout — "phase × 8 + angle" (`docs/formats/spw.md` §5.3), and
    /// in a V70 save `image_base`/`angle` are already stored per unit. The index
    /// is clamped by the frame count because buildings/vehicles have a different number of
    /// phases.
    pub fn frame_for(
        &self,
        image_base: i16,
        angle: u8,
    ) -> Option<&max_assets::sprite::SpriteFrame> {
        let base = usize::try_from(image_base.max(0)).unwrap_or(0);
        let index = base.saturating_add(usize::from(angle % 8));
        let last = self.sheet.len().checked_sub(1)?;

        self.sheet
            .frame(index.min(last))
            .or_else(|| self.sheet.frame(0))
    }

    /// Shadow frame corresponding to [`Self::frame_for`] (where possible).
    pub fn shadow_for(
        &self,
        image_base: i16,
        angle: u8,
    ) -> Option<&max_assets::sprite::ShadowFrame> {
        let shadow = self.shadow.as_ref()?;
        let last = shadow.len().checked_sub(1)?;
        let base = usize::try_from(image_base.max(0)).unwrap_or(0);
        let index = base.saturating_add(usize::from(angle % 8)).min(last);

        shadow.frame(index).or_else(|| shadow.frame(0))
    }

    /// Turret/gun frame — `turret_image_base + turret_angle`
    /// (`Unit::GetFrameInfo()`; `UnitInfo::RenderWithConnectors`).
    ///
    /// `None` if the type has no `D_*` or turret frames.
    pub fn turret_frame(&self, turret_angle: u8) -> Option<&SpriteFrame> {
        let info = self.frame_info?;

        if info.turret_image_count == 0 {
            return None;
        }

        let index = info.turret_frame_index(turret_angle);

        self.sheet.frame(index)
    }

    /// Turret shadow frame (`ShadowSheet`, the same index as the sprite).
    pub fn turret_shadow(&self, turret_angle: u8) -> Option<&ShadowFrame> {
        let info = self.frame_info?;
        let shadow = self.shadow.as_ref()?;

        if info.turret_image_count == 0 {
            return None;
        }

        let index = info.turret_frame_index(turret_angle);
        let last = shadow.len().checked_sub(1)?;

        shadow.frame(index.min(last))
    }

    /// Where to draw the turret relative to the body anchor:
    /// `angle_offsets[body_angle]` (`UnitInfo::UpdateTurretAngle`).
    pub fn turret_offset(&self, body_angle: u8) -> (i32, i32) {
        self.frame_info
            .map_or((0, 0), |info| info.turret_offset(body_angle))
    }
}

/// Brief information about the loaded sprite (for the CLI report).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteInfo {
    /// Unit type.
    pub unit_type: UnitType,
    /// Resource name in `MAX.RES`.
    pub name: String,
    /// Number of frames.
    pub frames: usize,
    /// Number of shadow frames (0 — no shadow).
    pub shadow_frames: usize,
}

/// [`Assets::load`] report — what the CLI prints and the smoke tests check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetsReport {
    /// Number of records in `MAX.RES`.
    pub max_res_entries: usize,
    /// Number of records in `PATCHES.RES`.
    pub patches_res_entries: usize,
    /// Planet and its `.WRL` resource.
    pub planet: Planet,
    /// Map resource name (`GREEN_1`, …).
    pub world: String,
    /// Where the map was loaded from: the `.WRL` path or `MAX.RES:<name>`.
    pub world_source: String,
    /// Map size in cells.
    pub world_size: (i16, i16),
    /// Loaded sprites.
    pub sprites: Vec<SpriteInfo>,
    /// How many portrait FLC animations were loaded (the reference — 71).
    pub flics: usize,
    /// Non-critical problems (no sprite, broken shadow, …).
    pub warnings: Vec<String>,
}

impl AssetsReport {
    /// Number of loaded sprites.
    pub fn sprite_count(&self) -> usize {
        self.sprites.len()
    }
}

/// Copies slots 64..159 of the world (`.WRL`) palette over the window palette —
/// `World::ApplyPaletteAndTints` (`world.cpp:329-331`).
///
/// C++ iterates the **byte** range `i = 64 * PALETTE_STRIDE .. 160 * PALETTE_STRIDE`
/// and assigns `WindowManager_ColorPalette[i] = palette[i] / 4`: the slot index is
/// the same on both sides. Using `(index - 64) * 3` here shifted the whole range by
/// 64 entries, so every sprite pixel with a palette index in 64..159 got the color
/// of a different slot — most visibly the submerged `SUBMARNE`/`CLNTRANS` silhouette
/// (its "underwater mask" is drawn with indices 123..127) which came out in
/// unrelated earthy tones instead of the map's water colors.
///
/// `bytes` — the 768-byte RGB palette of the window (8 bits per channel), `world` —
/// the 768-byte palette section of the `.WRL` file.
pub(crate) fn system_palette_bytes(bytes: &mut [u8], world: &[u8]) {
    for index in 64..160 {
        let source = index * 3;

        if source + 3 <= world.len() && index * 3 + 3 <= bytes.len() {
            bytes[index * 3..index * 3 + 3].copy_from_slice(&world[source..source + 3]);
        }
    }
}

/// All game data the application needs.
#[derive(Debug, Clone)]
pub struct Assets {
    /// `MAX.RES` archive.
    pub max_res: ResArchive,
    /// `PATCHES.RES` archive (mission rules, `SC_*`).
    pub patches_res: ResArchive,
    /// `COLOR.PAL` palette.
    pub palette: Palette,
    /// The game system palette used to draw sprites and rotated by
    /// the palette cycles (`World::InitColorCycles`): `FRAMEPIC` for slots
    /// 0..63/160..255 + the `.WRL` palette for 64..159.
    pub system_palette: Palette,
    /// Brightness tables built from the palette.
    pub brightness: BrightnessLut,
    /// The planet the map was loaded for.
    pub planet: Planet,
    /// Planet `.WRL` resource name.
    pub world_name: String,
    /// Where the map was loaded from (`path` or `MAX.RES:<name>`).
    pub world_source: String,
    /// Parsed planet map.
    pub world: WrlMap,
    /// Real surface tiles (palette + 64×64 from `.WRL`) for 1:1 rendering.
    pub terrain: max_render::terrain::TerrainAtlas,
    /// 1:1 window chrome (`FRAMEPIC` + panels), if present in `MAX.RES`.
    pub chrome: Option<crate::chrome::Chrome>,
    /// Panel contents over `FRAMEPIC` (buttons, counters, grid, zoom).
    pub panels: Option<crate::panels::Panels>,
    /// Menu on the original resources (`MAINPIC`/`PLANETSE`/`MULTGAME` +
    /// `BLANK_*`/`MNUBTN*`/`BTNHIDE`), item E.
    pub menu: Option<crate::menu::MenuAssets>,
    /// Unit/building order screen (`FACBUILD`/`CONBUILD` + `BLD*`), P2.
    pub build_menu: Option<crate::buildmenu::BuildMenuAssets>,
    /// V70 save/load window (`LOADPIC` + `FILE*` + `MNUBTN*`), P3.
    pub save_load: Option<crate::saveload::SaveLoadAssets>,
    /// Purchasable upgrades screen (`UPGRADE` + `UPG*`/`BLD*`/`SEL*`), P6.
    pub upgrade: Option<crate::upgrademenu::UpgradeMenuAssets>,
    /// Research screen (`RSRCHPIC` + `I_*` + `UPG*` + `PRFSLIDE`), P7.
    pub research: Option<crate::researchmenu::ResearchMenuAssets>,
    /// In-game chat window (`CHATWNDO` + `CHT*` + team targets), C++ `ChatMenu`.
    /// Boxed to keep `App` small (the headless session tests run on a limited stack).
    pub chat: Option<Box<crate::chatmenu::ChatMenuAssets>>,
    /// Debug quick-build panel (`QWKBUILD` + `QWK*`), C++ `QuickBuild_Menu`.
    /// Boxed like the chat window.
    pub quick_build: Option<Box<crate::quickbuild::QuickBuildAssets>>,
    /// Help window (`HELPFRAM` + `HELPOK` + `BLDUP__`/`BLDDWN`).
    pub help: Option<crate::helpmenu::HelpMenuAssets>,
    /// `Preferences`/`Setup` dialog (`PREFSPIC` + `PRF*` + `UNCHKED`/`CHECKED`
    /// + `PREFEDIT`/`PREFNAME`), C++ `OptionsMenu`.
    pub preferences: Option<crate::preferences::PreferencesAssets>,
    /// Unit command menu (`UNTBTN_U`/`UNTBTN_D`, 42×21) — the
    /// `GameManager_PopupButtons`.
    pub unit_menu: Option<crate::unitmenu::UnitMenuAssets>,
    /// Unit statistics window (`STATS` + `BLDONE`/`BLDHLP`) — C++ `UnitStats_Menu`.
    pub unit_stats: Option<crate::unitstats::UnitStatsAssets>,
    /// Building self-destruct dialog (`SELFDSTR`/`SLFDAR`/`SLFDCN`/
    /// `SLFDOPN1..6`/`SLFDOK`), C++ `UnitsManager_SelfDestructMenu`.
    pub self_destruct: Option<crate::selfdestruct::SelfDestructAssets>,
    /// Mine extraction allocation dialog (`ALLOCFRM` + `BARRAW`/`BARFUEL`/
    /// `BARGOLD` + `BARTAPE` + `LFARO_OF`/`RTARO_OF` + `MNUBTN*`), C++
    /// `AllocMenu`.
    pub alloc: Option<crate::allocmenu::AllocMenuAssets>,
    /// X-FER window (`XFERPIC` + `XFR*` + `SMBRRAW/FUEL/GOLD`), C++ `TransferMenu`.
    pub transfer: Option<crate::transfermenu::TransferMenuAssets>,
    /// Repair shop screen (`DEPOTFRM`/`HANGRFRM` + `DPTBAY*`/`DPTUP*`/`DPTDN*`/
    /// `DPTHP*`/`DPTMNU*`), C++ `RepairShopMenu`.
    ///
    /// Boxed: two 640×480 `BigImage`s carry their own 768-byte palettes, and
    /// `App` (which holds `Assets` inline) has to stay small — the headless
    /// session tests run the game loop on a 2 MiB thread stack.
    pub repair_shop: Option<Box<crate::repairshopmenu::RepairShopAssets>>,
    /// Reports screen (`REP_FRME` + `DPTMNU*`/`DPTUP*`/`DPTDN*`/`DPTHP*` +
    /// `UNCHKED`/`CHECKED`), C++ `ReportMenu`.
    pub reports: Option<crate::reports::ReportsAssets>,
    /// Mobilization screen (`CARGOPIC` + `CRG*` + `BLD*`/`SEL*` + `VERT*` + `I_*`).
    pub cargo: Option<crate::mobilize::CargoMenuAssets>,
    /// Intro video: path to `maxint.mve` (the `INTROFLC` resource is an ASCIIZ reference).
    ///
    /// The 71 MB file itself is not read here: `max_app::intro` opens it when
    /// entering `Introduction`, so as not to pay for it at the start and in QA.
    pub intro_mve: Option<std::path::PathBuf>,
    /// Mouse cursors (`Cursor_Descriptor`, 30 resources).
    pub cursors: Option<CursorSet>,
    /// Resource markers on the map (`RAWMSK*`/`FUELMK*`/`GOLDMK*` + small ones).
    pub resource_markers: ResourceMarkers,
    /// Blinking construction markers `BLDMRK1..5` (`DrawMap_BuildMarkImages`,
    /// `drawmap.cpp:49`) — a hint to the player where to take the builder off the site
    /// (`_(276c)`: «click on a square with a symbol in it»).
    pub build_markers: Vec<SimpleImage>,
    /// Planet pictures by groups (4 × 128×128 big image, `SNOW_PIC + world/6`).
    pub planet_pictures: Vec<BigImage>,
    /// Portrait FLC animations: resource tag `F_*` → parsed file
    /// (`Unit::GetFlicsAnimation`, `GameManager_MenuCreateFlic`).
    ///
    /// There are 71 files (that many `flc-ref` records in `MAX.RES`); `Arc` so that
    /// [`Assets::clone`] does not copy ~13 MB of raw FLC bytes.
    flics: BTreeMap<String, Arc<Flic>>,
    sprites: Vec<LoadedSprite>,
    warnings: Vec<String>,
}

impl Assets {
    /// Sprite for a unit type (if it was in the archive and parsed).
    pub fn sprite(&self, unit_type: UnitType) -> Option<&LoadedSprite> {
        self.sprites
            .iter()
            .find(|sprite| sprite.unit_type == unit_type)
    }

    /// FLC portrait animation of a unit type (`Unit::GetFlicsAnimation`).
    ///
    /// `None` — the type has no `F_*` resource (22 types: debris, explosions, missiles,
    /// `HARVSTER`, `WALDO`) or the file did not load; then `panels::draw_portrait`
    /// draws a static sprite (fallback).
    pub fn flic(&self, unit_type: UnitType) -> Option<&Arc<Flic>> {
        let tag = crate::cargo_unit_data::unit_flic(unit_type)?;

        self.flics.get(tag)
    }

    /// How many FLC animations were loaded (the reference — 71).
    pub fn flic_count(&self) -> usize {
        self.flics.len()
    }

    /// Planet group picture `SNOW_PIC + world/6` (`planetselectmenu.cpp:94`).
    ///
    /// Planets of one group (6 in a row) share a 128×128 picture; its own
    /// `ulx/uly` (26,98 for `SNOW_PIC`) — the position on the selection screen.
    pub fn planet_picture(&self, planet: Planet) -> Option<&BigImage> {
        self.planet_pictures.get(planet as usize / 6)
    }

    /// All loaded sprites in [`UNIT_SPRITES`] order.
    pub fn sprites(&self) -> &[LoadedSprite] {
        &self.sprites
    }

    /// Non-critical load problems.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Report on the loaded data (without re-reading the files).
    pub fn report(&self) -> AssetsReport {
        AssetsReport {
            max_res_entries: self.max_res.len(),
            patches_res_entries: self.patches_res.len(),
            planet: self.planet,
            world: self.world_name.clone(),
            world_source: self.world_source.clone(),
            world_size: (self.world.width(), self.world.height()),
            sprites: self
                .sprites
                .iter()
                .map(|sprite| SpriteInfo {
                    unit_type: sprite.unit_type,
                    name: sprite.sprite_name.clone(),
                    frames: sprite.sheet.len(),
                    shadow_frames: sprite.shadow.as_ref().map_or(0, ShadowSheet::len),
                })
                .collect(),
            flics: self.flics.len(),
            warnings: self.warnings.clone(),
        }
    }
}

#[cfg(test)]
#[path = "assets_tests.rs"]
mod tests;
