//! `max_app` — the M.A.X. application as a library: `max_core` + `max_net` +
//! `max_assets` + `max_render` in one game loop.
//!
//! The crate separates the **testable logic** (this file and the [`assets`],
//! [`render`], [`net`] modules) from the **binary** (`src/main.rs`): SDL3 lives only in
//! `main.rs` under the `sdl` feature, so `cargo test -p max_app` requires no
//! window, display or SDL.
//!
//! # What [`App`] can do
//!
//! | Method | Purpose |
//! |---|---|
//! | [`App::init_assets`] | reads `MAX.RES`, `PATCHES.RES`, `COLOR.PAL`, the planet map (`SNOW_1`…`DESERT_6`) and the [`assets::UNIT_SPRITES`] sprites |
//! | [`App::load_game`] / [`App::load_save`] | V70 save → [`max_core::game::GameState`] (`SaveLoad_LoadFormatV70` normalizations) |
//! | [`App::new_game`] / [`App::new_game_on_surface`] | `setup::generate_map` + settings + alien debris |
//! | [`App::start_mission_from_registry`] | headless mission start: registry → descriptor → `SAVE*.CAM` → the local match (`menu.cpp:2052-2098`) |
//! | [`App::tick`] | one simulation tick (`GameManager_ProcessTick`) |
//! | [`App::submit`] | the single lockstep entry: queues a `max_core::input::Command` (network packet or local input) |
//! | [`App::render_frame`] | a [`max_render::buffer::RgbaBuffer`] frame without SDL |
//! | [`hud::render_hud`] | HUD (M4.2): minimap, unit panel, log, resources, buttons |
//! | [`audio::AudioPlayer`] | sound (M6.2): WAV clips, `play_once`/`play_loop`; output — behind the `sound` feature |
//! | [`hud::build_move_order`] | packet 38 from the selection/click (`Paths_RequestPath`) |
//! | [`hud::build_attack_order`] | packet 08 (`P3`, `ORDER_MOVE_TO_ATTACK`) on an enemy |
//! | [`App::digest`] | CRC/state snapshot for the desync detector and tests |
//! | [`App::run_demo`] | headless scenario "load save → N ticks → digest" |
//!
//! # Determinism
//!
//! Everything that affects the simulation comes from `max_core`: the tick is
//! [`GameState::tick`], the command — [`max_core::events::apply_command`]. The
//! application itself stores no game state other than diagnostics
//! counters (`ticks`, `applied_commands`), so two runs of the same save
//! give the same [`AppDigest`].

// `deny`, not `forbid`: the only exception is reading the process RSS for
// P4 soak runs (`mem.rs`, Windows: `GetProcessMemoryInfo`). It is marked
// `#[allow(unsafe_code)]` locally; the rest of the crate is still unsafe-free.
#![deny(unsafe_code)]

pub mod allocmenu;
pub mod assets;
pub mod audio;
pub mod buildmenu;
pub mod buildsite;
pub mod campaign;
pub mod cargo_unit_data;
pub mod chrome;
pub mod credits;
pub mod cursor;
pub mod debug_text;
pub mod diagnostics;
pub mod dialog;
pub mod drivers;
pub mod exit_dialog;
pub mod gamesetupmenu;
pub mod hd;
pub mod helpmenu;
pub mod host;
pub mod hotseat;
pub mod hud;
pub mod intro;
pub mod landing;
pub mod landing_anim;
pub mod layout;
pub mod llm;
pub mod local;
pub mod mem;
pub mod menu;
pub mod mission;
pub mod mobilize;
pub mod music;
pub mod net;
pub mod networkmenu;
pub mod newgame;
pub mod overlays;
pub mod panel_anim;
pub mod panels;
pub mod portrait;
pub mod preferences;
pub mod pregame;
pub mod presentation;
pub mod press;
pub mod profile;
pub mod qa;
pub mod rename;
pub mod render;
pub mod repairshopmenu;
pub mod reports;
pub mod researchmenu;
pub mod resource_metrics;
pub mod saveload;
pub mod scroll;
pub mod selfdestruct;
pub mod session;
pub mod settings;
pub mod setup;
pub mod sfx;
pub mod soak;
pub mod story;
pub mod subtitles;
pub mod telemetry;
pub mod transfermenu;
pub mod ui;
pub mod unit_names;
pub mod unitmenu;
pub mod unitsfx;
pub mod unitstats;
pub mod upgrademenu;
pub mod version;
pub mod vision;
pub mod winloss;

/// Optional Tracy profiler surface (feature `profile-tracy`).
///
/// The wrappers and the macros live in `max_core::tracy`: the rules layer has
/// most of the hot paths, and one client/one feature flag serves both layers
/// (this crate's `profile-tracy` forwards to `max_core/profile-tracy`). Every
/// wrapper is a compile-time no-op without the feature; see
/// `docs/development/profiling.md`.
pub use max_core::tracy;

use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use max_core::crc;
use max_core::deploy::TeamDeployment;
use max_core::enums::{
    unit_flags, AiStrategy, GameStateType, Planet, TeamClan, UnitOrder, UnitOrderState, VictoryType,
};
use max_core::events::ApplyOutcome;
use max_core::game::PLAYER_TEAM_COUNT;
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::input::{Command, Packet09TeamState, Packet38Move};
use max_core::map::{Map, ResourceMap};
use max_core::rng::Randomizer;
use max_core::save::SaveFile;
use max_core::setup::{
    populate_map_with_alien_units, populate_map_with_resources, AlienUnitCosts, GameSetup,
    GenerationSettings, ResourceLevel, TeamStart,
};
use max_core::team::{TeamId, TeamKind};
use max_core::tracy_zone;
use max_core::unit::{UnitId, UnitInfo};
use max_core::unit_values::{base_unit_values, ATTRIB_TURNS};
use max_core::universe::{
    Dispatcher, GameEvent, GameUniverse, LocalDispatcher, StateRef, SubmitOutcome,
};
use max_core::{SurfaceMap, UnitType};
use max_render::viewport::{Viewport, MAX_ZOOM, MIN_ZOOM};

use crate::net::NetworkDispatcher;

pub use allocmenu::{AllocAction, AllocMenu, AllocMenuAssets};
pub use assets::{
    data_search_roots, resolve_color_pal, resolve_max_res, resolve_patches_res, Assets,
    AssetsReport, LoadedSprite, SpriteInfo, COLOR_PAL_NAME, DATA_DIR_NAME, DATA_DIR_NAMES,
    MAX_RES_NAME, PATCHES_RES_FALLBACKS, PATCHES_RES_NAME, PLANET_GROUP_PICTURES, UNIT_SPRITES,
    UNIT_TYPES_WITHOUT_SHADOW_DATA, UNIT_TYPES_WITHOUT_SPRITE_DATA, WORLD_ASSETS,
};
pub use audio::{AudioBackend, AudioPlayer, NoopBackend, PlayMode, MENU_CLICK};
pub use buildmenu::{BuildMenu, BuildMenuAction, BuildMenuAssets};
pub use cursor::{cursor_for_context, CursorContext, CursorHover, CursorId, CursorImage};
pub use hd::{
    default_remaster_root, vram_quota, HdPresenter, HdStats, REMASTER_DIR, VRAM_QUOTA_X2_BYTES,
    VRAM_QUOTA_X4_BYTES,
};
pub use hotseat::TurnNotice;
pub use hud::{
    build_attack_order, build_move_order, build_power_order, hud_layout, render_hud, team_color,
    unit_at_screen, HudButton, HudLayout, HudState, HudView, MessageLog, MoveOrder, PathPreview,
};
pub use landing::{LandingAction, LandingScreen};
pub use landing_anim::LandingAnimation;
pub use layout::{Catalog, MISSIONS_DIR_NAME, SAVES_DIR_NAME};
pub use local::{
    LocalGame, LocalOutcome, LocalPhase, LocalSetup, LocalUpdate, SessionChannel, LOCAL_TEAM_COUNT,
};
pub use mem::{
    memory_line, process_cpu_time, process_memory, system_total_memory_bytes, ProcessCpuTime,
    ProcessMemory,
};
pub use mission::MissionStart;
pub use mobilize::Mobilization;
pub use net::{
    connect_horizon, run_network, run_network_with_sink, DirectEndpoint, LobbyInfo, NetFrame,
    NetworkOptions, NetworkReport, PacketHistogram, SharedDigest,
};
pub use panel_anim::{PanelAnimation, PanelPhase};
pub use panels::{PanelButton, PanelState, Panels};
pub use preferences::{
    PrefKey, Preferences, PreferencesAction, PreferencesAssets, PreferencesDialog, PreferencesInfo,
    PreferencesVariant,
};
pub use pregame::{PreGameFlow, PreGameStage, PreGameStep};
pub use presentation::{
    FixedStepClock, FrameLimiter, FramePacer, FrameStats, PresentationState, MAX_RENDER_FPS,
    MAX_STEPS_PER_FRAME, SIMULATION_DT, SIMULATION_HZ,
};
pub use profile::{format_ns, Meter, MeterStats, ProfileSnapshot, FRAME_BUDGET_NS};
pub use render::{
    draw_unit_sprites, draw_unit_sprites_with_angle, draw_unit_sprites_with_base, unit_frame_index,
    unit_frame_index_for_angle, write_ppm, RenderStats, UnitSpriteStats,
};
pub use saveload::{
    save_meta_for_local_game, save_meta_for_local_game_with, save_seed, ConfirmChoice, SaveConfirm,
    SaveConfirmAction, SaveLoadAction, SaveLoadAssets, SaveLoadMenu, SaveLoadMode, AUTOSAVE_SLOT,
    DEFAULT_SAVE_SLOT, LAST_SLOT, SLOTS_PER_PAGE,
};
pub use settings::{
    default_path as default_settings_path, resolve as resolve_presentation, save_gpu_adapter,
    with_gpu_adapter, CliPresentation, DisplaySettings, PresentationSettings, Settings,
    SettingsError, WindowSettings, GPU_ADAPTER_AUTO, SETTINGS_FILE_NAME,
};
pub use soak::{run_soak, SoakOptions, SoakReport, SoakTurn};
pub use subtitles::{SubtitleEntry, SubtitleError, SubtitleTrack};
pub use transfermenu::{TransferAction, TransferMenu, TransferMenuAssets};
pub use ui::{
    handle_session_input, planet_cell_at, planet_cell_rect, planet_grid_rect, planet_name,
    CreateField, CreateForm, HorizonMenuClient, InputEvent, Key, MenuClient, Screen, ScreenView,
    SessionRequest, Transition, UiContext, DEFAULT_GAME_NAME, MAX_WORLD, PLANET_COLUMNS,
    PLANET_COUNT, PLANET_GRID_MIN_HEIGHT, PLANET_NAMES, PLANET_ROWS,
};
pub use unitmenu::{
    MenuEvent, UnitMenu, UnitMenuAssets, UnitMenuItem, CURSOR_LOAD, CURSOR_RELOAD, CURSOR_REPAIR,
    CURSOR_TRANSFER,
};
pub use unitstats::{UnitStatsAction, UnitStatsAssets, UnitStatsMenu};
pub use upgrademenu::{UpgradeAction, UpgradeFilter, UpgradeMenu, UpgradeMenuAssets};

/// Application: match state + assets + camera + counters.
///
/// `D` is the transport policy of the facade ([`Dispatcher`]); the default
/// `LocalDispatcher` keeps every existing call-site — `App` means
/// `App<LocalDispatcher>` unless a network driver names the parameter explicitly
/// (`game-universe-stage-c.md` §2). Switching the mode means creating another
/// `App<D>`, not mutating this one (ADR §7.8).
///
/// Created without game files ([`App::new`]); assets are loaded explicitly
/// ([`App::init_assets`]), and the state — from a save ([`App::load_game`]) or by
/// generation ([`App::new_game`]). Everything else (tick, commands, frame,
/// digest) works without assets too: the map is rendered in a simplified way, units —
/// with team markers.
///
/// `Clone` was dropped together with the modular-AI layer (F1): the match owns a
/// [`max_drivers::DriverHost`], and a driver is a process/thread-bound adapter
/// (`Box<dyn PlayerDriver>`) that must not be duplicated by a state copy — a cloned
/// application would silently lead the same slot with two drivers. No caller cloned
/// an `App` (tests copy `AppConfig` or a world), so nothing else changed.
#[derive(Debug)]
pub struct App<D: Dispatcher = LocalDispatcher> {
    config: AppConfig,
    /// The owning facade over the match state (stage A).
    ///
    /// The `GameState` is not a field of `App`: the facade owns it and is the only
    /// mutable entry to the world. Stage C §5 removed the accessor bridge of
    /// stage B. SDL/UI Stage C3 narrows the field to the crate: the driver uses it
    /// in-crate (`self.universe…`), everything outside the crate installs a world
    /// through [`App::install_world`]/[`App::adopt_universe`], and integration
    /// tests use the hidden test accessor [`App::universe_mut`]. The dispatcher type
    /// is the `App` parameter: the universe and the application share the same
    /// transport policy.
    pub(crate) universe: GameUniverse<D>,
    /// The application event cursor (stage A: the combat sounds of a tick are read
    /// from the facade event stream, see [`App::tick`]).
    universe_events: max_core::universe::EventStream,
    /// The turn-machine event cursor (stage A: `local.rs` consumes
    /// `GameEvent::Turn` notices instead of calling `next_team` itself).
    ///
    /// A dedicated cursor is an independent position in the same buffer (owner
    /// decision 6): consuming turn notices cannot steal the combat sounds from
    /// [`App::universe_events`].
    turn_events: max_core::universe::EventStream,
    /// The music layer cursor (D2): its own position in the same event buffer, so the
    /// background music follows the match without touching the simulation state.
    music_events: max_core::universe::EventStream,
    assets: Option<Assets>,
    viewport: Viewport,
    ticks: u64,
    applied_commands: u64,
    /// Session UI state (M4.2): the selected unit, log, route preview
    /// and orders from input. **Not part of** the snapshot/CRC — selection
    /// must not change the simulation determinism ([`AppDigest`] does not see it).
    hud: hud::HudState,
    /// M-SP local match state (`None` — network/demo/menu).
    pub(crate) local: Option<local::LocalGame>,
    /// Turn countdown of a lockstep match (`GameManager_SyncTurnTimer`,
    /// `game_manager.cpp:5033-5061`). Presentation only — never part of the
    /// snapshot/CRC. `None` — a local match (it counts `local.timer_left`), a demo
    /// or a network client that has not entered the match yet.
    net_turn_timer: Option<hud::NetworkTurnTimer>,
    /// Team names of the lobby (`team_names[i]`) for the game-over table and the
    /// result log. Presentation only; empty when the caller supplied no lobby.
    match_team_names: [String; LOCAL_TEAM_COUNT],
    /// M-AI (F1): the drivers of this match (`ai-plugin-design.md` §3.2/§4).
    ///
    /// Empty in a match without external drivers, so a default match keeps the
    /// port's own AI for every computer slot (gate G1). The host is application
    /// state: it never enters the snapshot/CRC (N2) and is rebuilt from
    /// `LocalSetup::team_drivers` on every match start.
    pub(crate) driver_host: max_drivers::DriverHost,
    /// The `llm` section of `settings.jsonc` (`ai-plugin-design.md` §6.3, N11).
    ///
    /// Match configuration, not simulation state: an `llm.<model>` slot id is
    /// resolved here at match start, and the document never enters the snapshot/CRC.
    /// `None` — no LLM model is configured (the pre-LLM behavior).
    slot_providers: Option<max_ai_llm::SlotProviders>,
    /// Cycle 6: the `drivers.bt_tree` settings (`settings.jsonc`). Match
    /// configuration, never part of the snapshot/CRC: the `Players` screen shows the
    /// strategy on the `bt-tree` badge and the match start passes the profile of the
    /// **slot's clan** (or the explicit strategy) to the driver as its settings text.
    bt_tree: settings::BtTreeSettings,
    /// Open `BuildMenu` (P2). Not part of the snapshot/CRC — this is UI.
    build_menu: Option<buildmenu::BuildMenu>,
    /// Build site selection mode (`ORDER_STATE_SELECT_SITE`, C++
    /// `GameManager_TempTape` + `GameManager_GetBuilderUnitCursor`). Not part of
    /// the snapshot/CRC — the order is not issued before confirmation.
    pub(crate) build_site: Option<buildsite::BuildSiteSelect>,
    /// Open V70 save/load window (P3). Not part of the snapshot/CRC.
    pub(crate) save_load: Option<saveload::SaveLoadMenu>,
    /// Last V70 slot written or loaded — C++ `SaveLoadMenu_SaveSlot`
    /// (`game_manager.cpp:3053`, `saveloadmenu.cpp:440`). The target of the quick
    /// save/load (`Alt+S`/`Alt+L`, `GameManager_SaveLoadGame`). Not part of the
    /// snapshot/CRC.
    pub(crate) last_save_slot: i32,
    /// Open `OKCancelMenu` of the quick save/load (`okcancelmenu.cpp`). Modal;
    /// not part of the snapshot/CRC.
    pub(crate) save_confirm: Option<saveload::SaveConfirm>,
    /// Open match-exit confirmation (`OKCancelMenu` on `Esc`,
    /// `game_manager.cpp:5478`). Modal; not part of the snapshot/CRC.
    pub(crate) exit_dialog: Option<crate::exit_dialog::ExitDialog>,
    /// Whether the local match was paused before the exit dialog opened, so
    /// `Cancel` restores the previous state (like the pause dialog).
    pub(crate) exit_was_paused: bool,
    /// Open purchasable upgrades screen (P6). Not part of the snapshot/CRC.
    upgrade_menu: Option<upgrademenu::UpgradeMenu>,
    /// Open research screen (P7, `ResearchMenu`). Not part of the snapshot/CRC.
    research_menu: Option<researchmenu::ResearchMenu>,
    /// Open selected unit command menu (C++ `GameManager_PopupButtons`).
    /// Not part of the snapshot/CRC — this is UI.
    unit_menu: Option<unitmenu::UnitMenu>,
    /// Open unit statistics window (`UnitStats_Menu`, `STATS`), opened by
    /// an RMB on the selected unit (`game_manager.cpp:6747-6753`).
    /// Not part of the snapshot/CRC.
    unit_stats: Option<unitstats::UnitStatsMenu>,
    /// Open reports screen (`ReportMenu`, `REP_FRME`), opened by the `Reports`
    /// panel button (`GameManager_MenuClickReportButton`). Not part of the
    /// snapshot/CRC. Boxed: `App` is held on the stack in some tests and the
    /// report lists must not grow it inline.
    reports: Option<Box<reports::ReportsMenu>>,
    /// Open repair shop slot list (`RepairShopMenu`, `DEPOTFRM`/`HANGRFRM`) —
    /// the "which stored unit" selector opened by `activate`
    /// (`units_manager.cpp:997-1009`). Not part of the snapshot/CRC.
    repair_shop: Option<repairshopmenu::RepairShopMenu>,
    /// Open building self-destruct dialog (`UnitsManager_SelfDestructMenu`,
    /// windows `SELFDSTR`/`SLFDOPN`/`SLFDOK`). Not part of the snapshot/CRC.
    self_destruct: Option<selfdestruct::SelfDestructMenu>,
    /// UI sound queue for the current frame ([`sfx::Sfx`]): played by `main.rs`
    /// (`AudioPlayer`), tests check events against it. Not part of the snapshot/CRC.
    sounds: Vec<sfx::Sfx>,
    /// Combat sounds for the frame ([`sfx::CombatSfx`]): a unit's shot/hit/explosion
    /// (`max_core::UnitSound` → `SC_UNITS`). Played by `main.rs`; not part of
    /// the snapshot/CRC.
    unit_sounds: Vec<sfx::CombatSfx>,
    /// Engine/building/turret sounds of the **selected** unit
    /// ([`unitsfx::SelectedUnitSounds`], `SoundManager::PlaySfx(unit, …)`). Frame
    /// state only: the simulation is read, never written; not part of the snapshot/CRC.
    unit_sfx: unitsfx::SelectedUnitSounds,
    /// The loop the selected unit's persistent sound must keep sounding
    /// (`SoundManager::m_sfx`): `Some` — `idle`/`drive`/`building` with the
    /// camera-attenuated gain of the frame. Played/kept by
    /// [`App::present_combat_audio`]; not part of the snapshot/CRC.
    unit_loop: Option<sfx::CombatSfx>,
    /// The loop must restart even when its tag did not change (the selection moved).
    unit_loop_restart: bool,
    /// Open pause dialog (`PauseMenu_Menu` → `DialogMenu`, `Alt+P`).
    pause_dialog: Option<dialog::DialogMenu>,
    /// What the pause was before the dialog was opened (to restore after `OK`).
    pause_was_paused: bool,
    /// Open mine extraction allocation dialog (C++ `AllocMenu`, window
    /// `ALLOCFRM`). Not part of the snapshot/CRC — this is UI; the values live in the unit
    /// fields (`raw_mining`/`fuel_mining`/`gold_mining`).
    alloc_menu: Option<allocmenu::AllocMenu>,
    /// Open X-FER window (C++ `TransferMenu`, `XFERPIC`). Not part of the snapshot/CRC:
    /// the amount goes as order **08/P3** (`transfer_cargo`).
    transfer_menu: Option<transfermenu::TransferMenu>,
    /// Open help window over the game (P7, `HelpMenu`). Not part of the snapshot/CRC.
    help: Option<helpmenu::HelpScreen>,
    /// C++ help mode (`HelpMenu_Menu`, `helpmenu.cpp:315`): cursor
    /// `CURSOR_HELP`, the window opens on a click on an element. Not part of the snapshot/CRC.
    help_mode: Option<helpmenu::HelpMode>,
    /// Visual unit positions in cells (fractional) — drawing only.
    ///
    /// A routed unit is drawn on its simulation position (the simulation itself
    /// walks `x/y` 4-5 pixels per movement-budget window); this map still carries
    /// the fallback position of a unit whose position changed without a walked
    /// route (save/load, transport/state synchronization). These values are not part
    /// of the CRC/snapshot.
    visual_units: std::collections::HashMap<UnitId, (f32, f32)>,
    /// Last known frame target of a unit in cells (fractional): the simulation cell
    /// of a ground/sea unit, the **pixel** position (`unit->x/y / 64`) of an
    /// aircraft — from its changes the fallback visual route is built. UI state, not
    /// part of the snapshot.
    visual_goals: std::collections::HashMap<UnitId, (f32, f32)>,
    /// Queue of route cells the frame still has to pass — the fallback for a
    /// position write the simulation did not walk. A routed unit is drawn on the
    /// simulation position and never uses this queue. Each point stores the movement
    /// direction toward it (`VisualStep.angle`), so that the sprite turns at the turn
    /// cell, not earlier.
    visual_paths: std::collections::HashMap<UnitId, std::collections::VecDeque<VisualStep>>,
    /// Simulation speed of a unit at the previous frame (`UnitInfo::speed`), used by
    /// the fallback route: the difference against the current value is the movement
    /// points the simulation spent since the last frame. Frame-only, not part of the
    /// snapshot/CRC.
    visual_speeds: std::collections::HashMap<UnitId, u16>,
    /// Presentation corpses ([`CorpseVisual`]) — the fallback for a unit removed
    /// while its **frame** route (a save/load/transport jump) was still walking.
    ///
    /// A unit killed while it walks a route is already drawn on the simulation pixel
    /// (the simulation paces the movement and the frame follows it), so the ordinary
    /// combat death needs no record. The walk is finished from here only when the
    /// frame is behind for an un-walked position write. Frame only, not part of the
    /// snapshot/CRC.
    corpse_visuals: std::collections::BTreeMap<UnitId, CorpseVisual>,
    /// Frame-side offset in **pixels** of an explosion effect against the pixel the
    /// simulation stored for it (`UnitsManager_StartExplosion`,
    /// `units_manager.cpp:3991-3994`).
    ///
    /// The oracle deploys the blast on the dying unit's cell and then aligns it with
    /// the unit's `x/y` — the pixel the sprite is drawn at. For a routed unit the
    /// sprite is the simulation pixel, so the offset is zero. The fallback route
    /// (save/load/transport) may still lag the cell, so the blast is drawn at the
    /// corpse instead of jumping ahead. The offset (`frame pixel - simulation pixel`)
    /// follows the walking corpse for the whole animation, so corpse and blast end on
    /// the death pixel together. Frame-only, not part of the snapshot/CRC.
    effect_offsets: std::collections::HashMap<UnitId, (i32, i32)>,
    /// The unit a blast belongs to, remembered by the frame (`effect_offsets`).
    ///
    /// `unit_order::progress_explosion` clears `UnitInfo::parent_unit` half-way
    /// through the animation; the frame keeps the link so the blast stays on the
    /// corpse (which may still be walking to the death pixel) instead of freezing
    /// in mid-air. Frame-only, not part of the snapshot/CRC.
    effect_parents: std::collections::HashMap<UnitId, UnitId>,
    /// The team whose turn closed on the previous frame (`max_core::ClosingTurn`).
    ///
    /// Routed units are drawn on the simulation position in every phase (the
    /// simulation paces them by the movement budget), so the frame keeps the closing
    /// team for one more frame only because the tick that enters the **last** cell
    /// (the halt of an intercept) also ends the closing state: the last cell of the
    /// closing team is drawn on the simulation position as well. Frame only, not part
    /// of the snapshot/CRC.
    closing_visual_team: Option<TeamId>,
    /// Frame-side vision of the local player's team — the live scan coverage
    /// computed from the **visual** anchors, so the radar (the minimap fog and the
    /// unit dots) moves on arrival, not earlier
    /// (`Access_UpdateMapStatus` is called from `UnitInfo::Move` when the sprite
    /// crosses into the cell, `unitinfo.cpp:1787-1816`). The fog closes when the
    /// last scanner leaves (`Access_OnCellHidden`, `access.cpp:576`) — there is no
    /// explored memory. Frame-only: it is not part of the snapshot/CRC, and
    /// `dt = 0` copies the simulation exactly.
    vision: vision::VisionView,
    /// Visual frame clock of units (`FrameAnimation`).
    ///
    /// Three mechanisms: the builder cycle (`ProcessOrderBuild`), the animation of
    /// `ANIMATED` buildings (`ProcessOrderSentry`, e.g. RADAR) and the
    /// `SPINNING_TURRET` radar (`SpinningTurretAdvanceAnimation`, AWAC/SCANNER).
    /// Factory and mine
    /// frames are **not advanced** by time (DOS capture §7.2): they have state
    /// frames, and the visible blinking comes from palette cycles
    /// [`App::color_cycles`]. They are not part of the snapshot/CRC: the simulation does not store
    /// a "frame number" — it stores only `moved`/`image_index`, which C++
    /// uses as a counter. `dt = 0` (QA/headless) — the static C++ frame,
    /// deterministically.
    frame_anims: std::collections::HashMap<UnitId, FrameAnim>,
    /// Flight-bob clock of the hovering air units (`UnitInfo::ShakeAir`).
    ///
    /// `UnitInfo::Animate` shifts the sprite of a `HOVERING` unit by one pixel
    /// every second order tick and the shadow by twice that amount
    /// (`unitinfo.cpp:4636-4678`). The port keeps the C++ 64-step counter from
    /// real `dt`; frame-only, not part of the snapshot/CRC, and `dt = 0`
    /// (QA/headless) leaves the sprite at rest.
    hover_anims: std::collections::HashMap<UnitId, HoverAnim>,
    /// Water-bob clock of the sea units standing on water (`UnitInfo::ShakeWater`).
    ///
    /// `UnitInfo::Animate` shifts the sprite of a `MOBILE_SEA_UNIT`/`SEAMINE` unit
    /// on water by one pixel every 32nd order tick and pulls it back on the next
    /// 32nd (`unitinfo.cpp:4592-4634`). The port keeps the C++ `moved` counter from
    /// real `dt`; frame-only, not part of the snapshot/CRC, and `dt = 0`
    /// (QA/headless) leaves the sprite at rest.
    water_bob_anims: std::collections::HashMap<UnitId, WaterBobAnim>,
    /// Palette cycle clock (`World::InitColorCycles` +
    /// `World::UpdateColorAnimations`): 11 DAC slot ranges that
    /// rotate at 2/6/8/9/10 fps. It is they that make the building beacons blink
    /// and the drill indicator — the sprite frames are not advanced
    /// (`origins/max-original-dasm/formats/unit-animation.md` §7.3). They are not part of the
    /// snapshot/CRC; `dt = 0` (QA/headless) leaves the palette original.
    color_cycles: max_render::palette::ColorCycles,
    /// Whether the palette cycle clock follows the lockstep **turn** instead of
    /// the local frame clock ([`PaletteClockPolicy`]).
    ///
    /// A lockstep match has no shared frame clock: the two clients draw a
    /// different number of frames of the same turn, so a frame-driven palette
    /// phase paints the same water/mine differently on them. The turn counter is
    /// the clock they do share, so the phase of a turn is one step per cycle for
    /// every client (see [`max_render::palette::turn_steps`]). The policy is set
    /// once per session type; `Frame` for a local match, where the palette keeps
    /// animating with real time as in the oracle.
    palette_clock: anim::PaletteClockPolicy,
    /// The lockstep turn the palette clock was last anchored to
    /// ([`App::sync_palette_to_turn`]).
    ///
    /// `None` — the palette has not been anchored yet (a local match or the first
    /// network frame). `Some(turn)` — the palette starts that turn at
    /// [`max_render::palette::turn_steps`] and advances locally between turns.
    palette_turn: Option<i32>,
    /// Snapshot of the system palette with rotated ranges (frame cache).
    ///
    /// `None` — the cycles have not stepped yet (or `dt = 0`): the unchanged
    /// `Assets::system_palette` is drawn.
    cycle_palette: Option<max_render::palette::Palette>,
    /// "Growth" of a just-placed unit (`UnitsManager_ScaleUnit`).
    ///
    /// `scaler_adjust` — a **simulation** field (`UnitInfo::RenderSprite`:
    /// scale `2^-scaler`); here — only the visual transition to the full
    /// size by real `dt`. `dt = 0` (QA/headless) — full size.
    growth_anims: std::collections::HashMap<UnitId, GrowthAnim>,
    /// FLC animation of the selected unit's portrait (`WINDOW_CORNER_FLIC`).
    ///
    /// UI state: not part of the snapshot/CRC. `None` — no unit selected, the type
    /// has no `F_*` resource or the FLC did not load (then the portrait — sprite ×2,
    /// see `panels::draw_portrait`).
    portrait: Option<portrait::PortraitAnim>,
    /// Portrait animation playback — C++ `GameManager_PlayFlic`
    /// (`game_manager.cpp:202`): **stopped by default** (`:3016`), toggled by a
    /// click on the portrait below its 14 px name strip (`:6637-6642`) and by the
    /// `PLAY_OF`/`PAUSE_OF` panel buttons (`:3866-3874`). Frame-only: not part of
    /// the snapshot/CRC.
    portrait_playing: bool,
    /// Opening/closing animation of the left panel cover halves
    /// ([`panel_anim::PanelAnimation`], `MenuLandingSequence`). Started by the
    /// interactive driver ([`App::open_panel`]/[`App::close_panel`]) and advanced
    /// by the real frame time ([`App::advance_panel_animation`]). Frame-only: not
    /// part of the snapshot/CRC, and `dt = 0` leaves it frozen.
    panel_anim: panel_anim::PanelAnimation,
    /// Arrival zoom of the match start ([`landing_anim::LandingAnimation`],
    /// `GameManager_GameSetup`): started by [`App::begin_match_landing_sequence`],
    /// advanced by [`App::advance_landing_animation`]. Frame-only, not in the CRC.
    landing_anim: landing_anim::LandingAnimation,
    /// Game-over data of a finished network match (presentation only).
    ///
    /// The local path builds its record from [`crate::local::LocalGame`] on read
    /// ([`crate::winloss::ResultRecord`]); a network session has no `LocalGame`,
    /// so `run_client_session` stores its own record here and the one
    /// `Screen::GameOver` path paints it. Reset by [`App::adopt_universe`].
    match_result: Option<winloss::ResultRecord>,
    /// User settings (`SETUP`/`PREFERENCES`/`OPTIONS` from
    /// `settings.cpp`). Not part of the snapshot/CRC: only `effects` (frames)
    /// and sound affect the simulation.
    pub(crate) preferences: Preferences,
    /// Campaign mission count of the mission registry
    /// (`MissionManager::GetMissions(MISSION_CATEGORY_CAMPAIGN).size()`).
    ///
    /// The bound of the victory progression (`menu.cpp:518-545`): the drivers record
    /// it once the registry is built (`App::set_campaign_mission_count`), and the
    /// headless mission start does too. Not part of the snapshot/CRC.
    pub(crate) campaign_mission_count: Option<usize>,
    /// 0-based registry position of the campaign mission being played
    /// (`MissionManager::GetMissionIndex`; `game_file_number - 1`).
    ///
    /// Set by the mission start (`menu.cpp:2052-2056`) or reconstructed from the V70
    /// header mission index on a save load (`saveload.cpp:772`); cleared by
    /// [`App::adopt_universe`]. The victory wrap-up advances from it. Not part of the
    /// snapshot/CRC.
    pub(crate) campaign_mission_index: Option<usize>,
    /// Open `Preferences` dialog (panel button, C++ `OptionsMenu`).
    /// Not part of the snapshot/CRC — this is UI.
    pub(crate) preferences_dialog: Option<PreferencesDialog>,
    /// Frame number of the `BLDMRK1..5` construction markers blinking
    /// (`DrawMap_BuildMarkImageIndex`) and seconds until the next one.
    ///
    /// C++ changes the frame every three map redraws
    /// (`DrawMap_BuildMMarkDelayCounter`), the port — by the visual clock
    /// ([`BUILD_MARKER_FRAME_SECONDS`], 10 frames/s, like the builder cycle); at
    /// `dt = 0` (QA/headless) the frame is static and the goldens deterministic.
    pub(crate) build_marker_step: u8,
    pub(crate) build_marker_elapsed: f32,
    /// Selection indicator color — `GameManager_MarkerColor`
    /// (`game_manager.cpp:222`): `0xFF` (white) or `0x00` (black).
    /// Toggled every [`render::UNIT_SELECTOR_BLINK_SECONDS`] (210 ms,
    /// `game_manager.cpp:1189-1192`); at `dt = 0` (QA/headless) — `0xFF`.
    pub(crate) marker_color_index: u8,
    pub(crate) marker_color_elapsed: f32,
    /// Mouse and the "held" LMB for edge camera scrolling
    /// (`GameManager_ProcessInput`/`GameManager_SetGridOffset`). Not part of the
    /// snapshot/CRC — pure input.
    pub(crate) scroll: scroll::ScrollState,
    /// Target of the running zoom-in series (owner decision 2026-12-01): the cell
    /// the camera glides to while the wheel/keys zoom in. Not part of the
    /// snapshot/CRC — presentation only.
    pub(crate) zoom_anchor: Option<ZoomAnchor>,
}

/// Whether the mine drill frames `1..15` are advanced.
///
/// The DOS capture (`origins/max-original-dasm/formats/unit-animation.md` §7.2) showed
/// that when idle the mine body is static; the 16 body frames are **eight clan
/// variants × two state frames** (`UnitInfo::UnitInfo`, `unitinfo.cpp:281-283`),
/// not a drill animation. Frames `16..23` are complex connectors. The visible
/// activity of an active mine is the palette cycle of the drill indicator
/// (`World::InitColorCycles`), so [`render::MINING_DRILL_FRAMES_ENABLED`] stays
/// `false` — see [`crate::render::MINING_DRILL_FRAMES_ENABLED`] for the evidence.
pub use crate::render::MINING_DRILL_FRAMES_ENABLED;

// The `lib` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::lib::*` paths are unchanged.
mod types;
mod visual_types;

// Re-exports of the moved items keep the crate paths unchanged.
pub(crate) use self::anim::is_hovering_unit;
pub(crate) use self::anim::is_water_bobbing_unit;
pub use self::anim::PaletteClockPolicy;
pub(crate) use self::boot::build_world_into;
pub use self::types::fresh_match_seed;
pub use self::types::AppConfig;
pub use self::types::AppDigest;
pub use self::types::AppMode;
pub use self::types::NewGameConfig;
pub use self::types::NewGameReport;
pub use self::types::TickReport;
pub(crate) use self::visual_path::advance_visual_route;
pub(crate) use self::visual_path::draws_on_simulation_position;
pub(crate) use self::visual_path::frame_pixel_anchor;
pub(crate) use self::visual_path::visual_target;
pub use self::visual_types::CorpseVisual;
pub(crate) use self::visual_types::FrameAnim;
pub(crate) use self::visual_types::GrowthAnim;
pub(crate) use self::visual_types::HoverAnim;
pub use self::visual_types::OrderSnapshot;
pub(crate) use self::visual_types::VisualStep;
pub(crate) use self::visual_types::WaterBobAnim;
pub(crate) use self::visual_types::ZoomAnchor;
pub use self::visual_types::BUILDER_ANIM_FRAME_SECONDS;
pub use self::visual_types::BUILD_MARKER_FRAMES;
pub use self::visual_types::BUILD_MARKER_FRAME_SECONDS;
pub use self::visual_types::GROWTH_ANIM_SECONDS;
pub use self::visual_types::GROWTH_ANIM_STEPS;
pub use self::visual_types::ORDER_TICK_SECONDS;
pub use self::visual_types::SENTRY_ANIM_FRAME_SECONDS;
pub use self::visual_types::SPINNING_TURRET_ANIM_FRAME_SECONDS;
pub use self::visual_types::VISUAL_CELLS_PER_SECOND;
pub use self::visual_types::VISUAL_TELEPORT_CELLS;

// The `lib` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::lib::*` paths are unchanged.
mod anim;
mod boot;
mod dialogs;
mod input;
mod menus_build;
mod menus_research;
mod menus_unit;
mod menus_upgrade;
mod menus_windows;
mod selection;
mod sounds;
mod state;
mod visual_path;
mod visuals;
mod world;

// Re-exports of the moved items keep the crate paths unchanged.

// Dispatcher-agnostic surface (`game-universe-stage-c.md` §2): simulation, the
// HUD/menu/UI layers and rendering. The temporary network bridge of §2 is removed
// in §5 — the driver reaches the facade through the `universe` field.

// Local (single-player) surface: constructors and loading on `LocalDispatcher`.
impl App<LocalDispatcher> {
    /// Empty application (no assets; the state — an empty `GameState::new` match).
    pub fn new(config: AppConfig) -> Self {
        Self::with_universe(config, GameUniverse::default)
    }

    /// Loads the save from [`AppConfig::save`].
    ///
    /// # Errors
    ///
    /// The save is not set or cannot be read/parsed as V70.
    pub fn load_game(&mut self) -> Result<()> {
        let save = self
            .config
            .save
            .clone()
            .context("в AppConfig не задан путь к сейву (--demo <save>)")?;

        self.load_save(save)
    }

    /// Loads a V70 save by path.
    ///
    /// Then the state is normalized ([`GameState::from_save`]) and ready for
    /// [`App::tick`]; the tick/command counters are reset.
    pub fn load_save(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let bytes = std::fs::read(path)
            .with_context(|| format!("не удалось прочитать сейв {}", path.display()))?;

        self.load_save_bytes(&bytes)
            .with_context(|| format!("не удалось разобрать сейв {}", path.display()))
    }

    /// Loads a V70 save from bytes (tests and embedded fixtures).
    ///
    /// Stage C3: the load is an install path and replaces the world through
    /// [`App::adopt_universe`] — the same adoption the generator uses, so the
    /// application state around a loaded match is reset exactly like around a
    /// generated one.
    ///
    /// The planet assets are installed from the save header
    /// (`install_save_planet`, `saveload.cpp:796`): the map bytes are the
    /// save's (surface/cargo), the terrain/minimap/music are the header's
    /// `world`. A headless application without assets only records the planet
    /// for a later [`App::init_assets`].
    pub fn load_save_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let save = SaveFile::parse(bytes).map_err(|error| anyhow::anyhow!("{error}"))?;

        // `SaveLoad_LoadFormatV70` (`saveload.cpp:796`): the loader installs the
        // planet of the header (`ResourceManager_InitInGameAssets(world_index)`)
        // before the map is used. The state below (surface/cargo maps included)
        // comes from the save; the terrain/minimap/music follow the header's `world`.
        self.install_save_planet(save.header.world)?;

        // Stage A: the facade owns the state, so a load replaces the universe
        // (`GameUniverse::from_save` counts the load as a state version).
        self.adopt_universe(max_core::universe::GameUniverse::from_save(&save));

        Ok(())
    }

    /// Creates a local match from [`NewGameConfig`] on the planet map from the assets.
    ///
    /// If the assets are not loaded yet or were loaded for another planet, they
    /// are re-read from [`AppConfig`] with `planet = config.planet`: the map
    /// (`.WRL`) is part of the game data, not of the match state.
    pub fn new_game(&mut self, config: &NewGameConfig) -> Result<NewGameReport> {
        let surface = self.ensure_surface(config.planet)?;
        Ok(self.new_game_on_surface(config, &surface))
    }

    /// Creates a local match on a ready surface map.
    ///
    /// The world itself is built by the shared generator ([`build_world_into`],
    /// stage C A3) through the narrow install API ([`App::install_world`]): only
    /// the dispatcher differs between the local and the network constructor.
    pub fn new_game_on_surface(
        &mut self,
        config: &NewGameConfig,
        surface: &SurfaceMap,
    ) -> NewGameReport {
        // `GameManager_InitGame`: the live `enemy_halt` setting. Generation has no
        // armed unit in range (`Access_UpdateMapStatus` reads the flag per unit
        // step), so applying it at adoption is the same world (`adopt_universe`
        // applies it for every install path).
        self.install_world(config, surface, LocalDispatcher)
    }

    /// Headless demo: load a save, run `turns` ticks, return the digest.
    ///
    /// This is exactly the `--demo` scenario, so the test and the CLI check the same code.
    pub fn run_demo(&mut self, save: impl AsRef<Path>, turns: u32) -> Result<AppDigest> {
        self.load_save(save)?;

        for _ in 0..turns {
            self.tick();
        }

        Ok(self.digest())
    }
}

// Network surface: constructing the client after the lobby (stage C §4.2).
impl App<NetworkDispatcher> {
    /// A network client application for `local_team` in `play_mode` (stage C §4.2).
    ///
    /// The universe is still empty: [`App::initialize_game`] replaces it with the
    /// world built from the lobby settings on a [`NetworkDispatcher`] (A3/A4).
    /// Switching the mode is creating another `App<D>`, never mutating an existing
    /// one (ADR §7.8): the local and the network surfaces are different types.
    pub fn new_network(
        config: AppConfig,
        local_team: TeamId,
        play_mode: max_core::enums::PlayMode,
    ) -> Self {
        let mut app = Self::with_universe(config, || {
            GameUniverse::with_dispatcher(NetworkDispatcher::new(local_team, play_mode))
        });
        // Constructor configuration of the empty world (install code, Stage C3): the
        // match itself arrives through `initialize_game` → `App::install_world`.
        // `active_turn_team` is armed there too: `install_world` replaces the
        // universe, so a value written here would not survive the install.
        app.universe.set_player_team(local_team);
        app.universe.set_play_mode(play_mode);
        app
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
