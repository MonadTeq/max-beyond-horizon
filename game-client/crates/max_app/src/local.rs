//! M-SP: local match (1 human + 1–3 computers) without the network.
//!
//! # What this is a port of
//!
//! The loop repeats `GameManager_GameLoop` + `GameManager_TeamTurnTurnBased`
//! (`origins/max-cpp-port/src/game_manager.cpp:463`):
//!
//! 1. a round goes over the teams `RED → GREEN → BLUE → GRAY`; `None` and
//!    `Eliminated` teams are skipped;
//! 2. at the start of a team's turn `GameManager_ManageEconomy(team)` is called
//!    ([`max_core::GameState::manage_economy`]) and `GameManager_ProgressBuildState`
//!    (in max_core only the economy exists so far — production is P3/TODO);
//! 3. a computer team: `Ai_BeginTurn(team)` and the turn runs for the
//!    `settings["endturn"]` window — **the main trigger is the timer**, 1:1 with
//!    `GameManager_HandleTurnTimer` (`game_manager.cpp:893-916`): the value comes
//!    from the same source as the oracle (`Settings::GetNumericValue("endturn")`
//!    → `Preferences`, default 45 at `settings.cpp:118`), at least 15 s in real
//!    time and at least 45 s in Turn Based (`GameManager_UpdateGui`,
//!    `game_manager.cpp:2470-2474`). In a non-turn-based game the AI does not
//!    close its own turn: `AiPlayer::CheckEndTurn` calls `GameManager_RefreshOrders`
//!    only for `PLAY_MODE_TURN_BASED`/`GAME_STATE_9_END_TURN`/demo
//!    (`aiplayer.cpp:2843-2848`), so the expiry of the timer ends the turn.
//!    **Fallback:** when there is no setting (`End Turn: None`, `endturn <= 0`)
//!    the oracle `end_turn_retry_counter > 120` trigger is used instead — it is
//!    also the trigger in Turn Based, where the AI does close its own turn;
//! 4. a human team: wait for input; **End Turn** sends packet `06` and
//!    closes the turn;
//! 5. after the last team of the round — `GameState::finish_turn()`
//!    (`GameManager_TeamTurnFinish`): victory/defeat conditions, flag reset,
//!    `turn_counter += 1`.
//!
//! # Layer split (refactor #6)
//!
//! Steps 1, 2, 3 and 5 are the **deterministic** team-turn machine and live in
//! [`max_core::GameState`]: [`max_core::GameState::begin_round`] resets the round
//! cursor, `next_team` performs one step, `end_round` closes the round
//! (`finish_turn` + the next round). The machine is driven **only by the facade**
//! ([`max_core::universe::GameUniverse::end_local_turn`] /
//! [`max_core::universe::GameUniverse::begin_local_round`]), which reports every
//! step as [`max_core::universe::GameEvent::Turn`] with the pre-transition peek
//! values (`previous_player_team`, `status`). This module only consumes the
//! notices: the hot-seat «Begin turn» window, the autosave, the HUD log, the camera
//! focus, the turn timer and [`LocalPhase`] — it never writes simulation fields
//! itself and never calls `next_team`.
//!
//! Turn timer — `settings["timer"]` (`GameManager_UpdateTurnTimer`); `0` —
//! no limit. Pause (`PauseMenu`) stops both the ticks and the timer.
//!
//! Victory/defeat — [`max_core::victory::evaluate_status`]
//! (`WinLoss_EvaluateStatus`) at the moment the round is closed; the screen is drawn from it
//! [`crate::winloss`].

use max_core::enums::{GameStateType, PlayMode, WinLossState};
use max_core::game::TurnEvent;
use max_core::geo::Point;
use max_core::setup::{ResourceLevel, TeamStart};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameEvent;
use max_core::victory::{MissionCategory, WinLossStatus};

use crate::hotseat::TurnNotice;
use crate::presentation::SIMULATION_HZ;
use crate::{App, NewGameConfig};

// The `local` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::local::*` paths are unchanged.
mod clock;
mod game;
mod save;
mod setup;
mod turn;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::game::LocalGame;
pub use self::game::LocalOutcome;
pub use self::game::LocalPhase;
pub use self::game::LocalUpdate;
pub(crate) use self::save::file_type_for_mission;
pub use self::save::LocalSave;
pub use self::setup::planet_for_world;
pub use self::setup::LocalSetup;

/// How many game teams are in a match (`PLAYER_TEAM_COUNT`).
pub const LOCAL_TEAM_COUNT: usize = 4;

/// Lower bound of the AI turn window in real time, seconds.
///
/// `GameManager_HandleTurnTimer` (`game_manager.cpp:897-905`): below 15 the
/// value is raised to 15 while a computer team has not finished its turn.
/// Reads as the "min 15 s" of `settings["endturn"]`; the default of the
/// setting is 45 (`settings.cpp:118`).
pub const ENDTURN_MIN_SECONDS: u32 = 15;

/// Lower bound of the AI turn window in Turn Based, seconds.
///
/// `GameManager_UpdateGui` for `TEAM_TYPE_COMPUTER` (`game_manager.cpp:2470-2474`):
/// `settings["endturn"]`, raised to 45. There the timer is shown in the panel
/// (`00:45` in QA) and the AI closes the turn itself before it expires.
pub const ENDTURN_TURN_BASED_MIN_SECONDS: u32 = 45;

/// Tick limit of one AI turn — a guard against a "hung" AI.
///
/// The **main** end-of-turn trigger is the `settings["endturn"]` timer
/// ([`ENDTURN_MIN_SECONDS`]); `end_turn_retry_counter > 120`
/// (`AiPlayer::CheckEndTurn`) is the oracle trigger in Turn Based and the
/// **fallback** when the setting is absent (`End Turn: None`, `endturn <= 0`).
/// A match with live tasks can keep the counter from ever reaching 120
/// (`tasks_pending`), so the emergency `force ENDTURN` from the concurrent
/// `Ai_CheckEndTurn` branch stays as the last-resort guard: after this many
/// ticks the turn is closed forcibly.
///
/// The guard is sized for the visual movement tempo
/// (`max_core::MOVEMENT_CELLS_PER_SECOND`): 12 000 ticks are 200 s at 60 Hz —
/// 800 walked cells, which is more than seven full crossings of the 112-cell map
/// (1 680 ticks). The `settings["endturn"]` window (at least 15 s, 45 s in Turn
/// Based) is the real bound of a normal AI turn, so the guard never fires on a
/// walking unit; it only catches an AI that keeps creating tasks.
pub const LOCAL_AI_TICK_LIMIT: u32 = 12_000;

/// Starting positions of the teams: the four quarters of the 112×112 map.
///
/// In C++ the positions come from the mission (`UnitsManager_TeamMissionSupplies`);
/// a generated custom match has no mission, so the map quarters are taken,
/// and `setup::find_valid_starting_position` moves them to the nearest land.
pub const START_POSITIONS: [Point; LOCAL_TEAM_COUNT] = [
    Point::new(22, 22),
    Point::new(88, 88),
    Point::new(88, 22),
    Point::new(22, 88),
];

/// Team name for logs/the screen (`menu_team_names`).
pub fn team_name(team: TeamId) -> &'static str {
    match team.0 {
        0 => "Red",
        1 => "Green",
        2 => "Blue",
        3 => "Gray",
        _ => "Alien",
    }
}

/// Turn-start report — `GameManager_ReportNewUnitsMessage`
/// (`game_manager.cpp:8103-8181`).
///
/// C++ counts the constructions completed by `GameManager_SpawnNewUnits`
/// (`:8076-8094` — every `build_time <= build_rate` except the bulldozer), walks
/// `unit_type` **down** from `UNIT_END - 1` and *prepends* every chunk, so the
/// lowest type ends up first. A chunk is `_(c64e/8d3e/9df3)` `a new %s` for one
/// unit or `_(5e9c/6fe5/2488)` `%i new %s` for several (`:8123-8135`); the second
/// chunk is glued with `_(e3ee)` ` and `, the rest with `_(0a07)` `, `
/// (`:8137-8151`). Then comes `_(a8bd)` ` is` / `_(2cd0)` ` are` and
/// `_(e3cd)`/`_(9753)` ` available this turn.` (`:8155-8174`), the first character
/// is uppercased, and `_(9733)` `Begin turn %i.\n` is prepended (`:8176-8180`) —
/// with no production the message is just `Begin turn %i.`.
///
/// The port's names are the canon UFN ([`crate::buildmenu::unit_name`]) and their
/// plural ([`crate::unit_names::unit_plural_name`]).
pub fn new_units_message(turn: i32, events: &[max_core::ProductionEvent]) -> String {
    // `counts[(*it).GetConstructedUnitType()]` — a factory spawn and a finished
    // building are the same entry for the report; the bulldozer is skipped in C++
    // and has its own event kind here (`RubbleCleared`).
    let mut counts: Vec<(max_core::enums::UnitType, u32)> = Vec::new();

    for event in events {
        if !matches!(
            event.kind,
            max_core::ProductionEventKind::Spawned | max_core::ProductionEventKind::BuildingDone
        ) {
            continue;
        }

        match counts
            .iter_mut()
            .find(|(unit_type, _)| *unit_type == event.unit_type)
        {
            Some((_, count)) => *count += 1,
            None => counts.push((event.unit_type, 1)),
        }
    }

    // `for (unit_type = UNIT_END - 1; unit_type >= 0; --unit_type)`.
    counts.sort_by_key(|(unit_type, _)| std::cmp::Reverse(*unit_type as u16));

    let total: u32 = counts.iter().map(|(_, count)| *count).sum();
    let mut message = String::new();

    if total > 0 {
        let mut chunks: Vec<String> = counts
            .iter()
            .map(|(unit_type, count)| {
                if *count > 1 {
                    format!(
                        "{count} new {}",
                        crate::unit_names::unit_plural_name(*unit_type)
                    )
                } else {
                    format!("a new {}", crate::buildmenu::unit_name(*unit_type))
                }
            })
            .collect();

        // C++ prepends the chunks while walking the types downwards.
        chunks.reverse();

        for (index, chunk) in chunks.iter().enumerate() {
            if index == 0 {
                message.push_str(chunk);
            } else if index + 1 == chunks.len() {
                message.push_str(" and ");
                message.push_str(chunk);
            } else {
                message.push_str(", ");
                message.push_str(chunk);
            }
        }

        message.push_str(if total == 1 { " is" } else { " are" });
        message.push_str(" available this turn.");

        // `message[0] = toupper(message[0])` (`:8156`).
        if let Some(first) = message.chars().next() {
            let upper: String = first.to_uppercase().collect();
            message.replace_range(..first.len_utf8(), &upper);
        }
    }

    format!("Begin turn {turn}.\n{message}")
}

/// The voice of the turn-start announcement — `GameManager_ReportNewUnitsMessage`
/// (`game_manager.cpp:8155-8173`).
///
/// C++ sets `flag` when any reported unit type has `BuildMenu_GetTurnsToBuild > 1`
/// (`:8116-8118`); only with `flag` does it call `PlayVoice(V_M215, V_F217)` for a
/// single new unit (`:8162-8164`) or `PlayVoice(V_M206, V_F207)` for several
/// (`:8170-8172`), i.e. the spoken form of «Begin turn N. A new %s is available this
/// turn.» / «%i new %s are available this turn.». `PlayVoice` picks one of the
/// male/female variants at random; the port plays the first id of the range — audio
/// is presentation only and never enters the snapshot.
pub fn turn_announcement_voice(
    state: max_core::universe::StateRef<'_>,
    team: TeamId,
    events: &[max_core::ProductionEvent],
) -> Option<crate::sfx::Sfx> {
    let mut count = 0usize;
    let mut long_build = false;

    for event in events {
        if !matches!(
            event.kind,
            max_core::ProductionEventKind::Spawned | max_core::ProductionEventKind::BuildingDone
        ) {
            continue;
        }

        count += 1;

        if state.turns_to_build(team, event.unit_type) > 1 {
            long_build = true;
        }
    }

    if !long_build || count == 0 {
        return None;
    }

    Some(if count == 1 {
        crate::sfx::Sfx::TurnNewUnit
    } else {
        crate::sfx::Sfx::TurnNewUnits
    })
}

// The local-match accessors are plain field reads on the dispatcher-agnostic
// `App` state (stage C §4.2: the UI path is generic over the dispatcher); the turn
// machine itself stays on `App<LocalDispatcher>` (guardrail 6).
impl<D: max_core::universe::Dispatcher> App<D> {
    /// Current local match.
    pub fn local(&self) -> Option<&LocalGame> {
        self.local.as_ref()
    }

    /// Editable local match.
    pub fn local_mut(&mut self) -> Option<&mut LocalGame> {
        self.local.as_mut()
    }

    /// Whether a local match is in progress.
    pub fn local_active(&self) -> bool {
        self.local.is_some()
    }
}
impl App {}

// ---------------------------------------------------------------------------
// Local match saving
// ---------------------------------------------------------------------------

/// The magic of the local session container (`M.A.X. Local Session`).
pub const LOCAL_SAVE_MAGIC: [u8; 4] = *b"MXLS";
/// Container version.
///
/// `2` — added the `LocalSetup::hot_seat` flag (M-HS); `3` — team clans;
/// `4` — team names renamed in game (`LocalGame::team_names`).
/// Version 1 files are rejected; the container is local and survives only one
/// build.
pub const LOCAL_SAVE_VERSION: u16 = 4;
/// Local match quick-save file name.
pub const LOCAL_SAVE_FILE: &str = "max-local.mxs";

impl App {
    /// Starts a local match **from a V70 save** (`SaveLoad_Load` + the local loop).
    ///
    /// Loading V70 in local mode: the state from the file, `network_game = false`,
    /// the teams and `player_team` — from the save, the game mode and timers — from the setup
    /// screen. After loading the usual M-SP loop runs (AI turns, End Turn).
    ///
    /// Also the loader of a **mission** start (`GAME_STATE_10_LOAD_GAME`,
    /// `game_manager.cpp:1929-1961`): the mission identity (`mission_category`,
    /// `mission_index`) comes from the save header, not from the setup — see
    /// [`crate::mission::MissionStart`] and [`App::start_mission_from_registry`].
    pub fn start_local_game_from_save(
        &mut self,
        setup: &LocalSetup,
        bytes: &[u8],
    ) -> Result<(), String> {
        self.load_save_bytes(bytes)
            .map_err(|error| format!("V70 load: {error:#}"))?;

        // `SaveLoad_Load` (`saveload.cpp:920-934`): the file's `IniPreferences`
        // are applied to the player settings — `effects` controls the frames again.
        let saved_preferences = self.state_ref().save_meta().ini_preferences;
        self.preferences.apply_ini(saved_preferences);
        // `SaveLoad_Load` (`saveload.cpp:1175-1176`): the timers from the file become
        // `settings["timer"]`/`["endturn"]` again.
        let saved_timer = self.state_ref().save_meta().ini_options.turn_timer.max(0);
        let saved_endturn = self.state_ref().save_meta().ini_options.endturn.max(0);
        self.preferences.turn_timer = saved_timer;
        self.preferences.endturn = saved_endturn;
        // Install tail of a loaded match (Stage C3): the world was installed by
        // `load_save_bytes` → `App::adopt_universe`; the writes below are install
        // code, not UI, and run once before `local_resume_round`. The saved
        // preferences are applied first because `enemy_halt` is a live setting,
        // not a save field (`saveload.cpp:1175` writes only the timers).
        let enemy_halt = self.preferences.enemy_halt;
        self.universe.set_enemy_halt(enemy_halt);

        let play_mode = setup.effective_play_mode();
        let saved_team_types: [TeamKind; LOCAL_TEAM_COUNT] = std::array::from_fn(|index| {
            self.state_ref()
                .teams()
                .get(index)
                .map(|team| team.team_type)
                .unwrap_or(TeamKind::None)
        });

        // The mission category of the loaded file (`SaveLoad_TranslateSaveFileCategory`,
        // `saveload.cpp:1609-1664`) — read before the facade is mutably borrowed below.
        let saved_category = self.state_ref().mission_category();

        // `SaveLoad_LoadFormatV70` (`saveload.cpp:977-984`): a `MultiPlayerScenario`
        // file lists its teams as four humans, because the scenario supports up to
        // four players; the actual players are the `menu_team_player_setting`
        // values of the menu that opened it (`ChoosePlayerMenu`). A single-player
        // custom scenario is therefore one human against the computers, a hot-seat
        // one — two humans (plus computers, if chosen). Every other category takes
        // the team types from the file itself.
        let scenario = saved_category == MissionCategory::MultiPlayerScenario;

        // Playing teams; the save's `player_team` is the human fallback.
        let mut team_types = [TeamKind::None; LOCAL_TEAM_COUNT];
        for (index, slot) in team_types.iter_mut().enumerate() {
            let file_kind = saved_team_types[index];

            *slot = match file_kind {
                // The file has no such team: the menu cannot make it play
                // (`saveload.cpp:968-1033` leaves a `NONE` slot empty).
                TeamKind::None | TeamKind::Eliminated => TeamKind::None,
                _ if scenario => match setup.team_types[index] {
                    TeamKind::Player => TeamKind::Player,
                    TeamKind::None => TeamKind::None,
                    _ => TeamKind::Computer,
                },
                TeamKind::Player => TeamKind::Player,
                _ => TeamKind::Computer,
            };
        }

        let saved_player_team = self.state_ref().player_team();
        let human = team_types
            .iter()
            .position(|kind| *kind == TeamKind::Player)
            .map(|index| TeamId(index as u8));

        if let Some(human) = human {
            // C++ `GameManager_PlayerTeam = team` for the first human
            // (`saveload.cpp:980-983`); for the hot-seat turn machine the first
            // human is the entry team.
            if scenario {
                self.universe.set_player_team(human);
            }
        } else {
            let player = setup.human_team().unwrap_or(saved_player_team);
            team_types[player.0 as usize] = TeamKind::Player;
            self.universe.set_player_team(player);
        }

        // `saveload.cpp:1006-1029`: a team the menu switched to `NONE` loses its
        // units (`SaveLoad_TeamClearUnitList` → `UnitsManager_DestroyUnit`).
        // C++ walks only `PLAYER_TEAM_RED..PLAYER_TEAM_MAX - 1`, so the derelict
        // team (`PLAYER_TEAM_ALIEN`, slot 4) is never cleared: a scenario places
        // its debris there (`SAVE3.MPS`, `SAVE7.MPS`) and the menu does not list
        // the slot. `team_types` covers the four playing teams only — a unit of
        // any other slot survives the load.
        if scenario {
            let cleared: Vec<UnitId> = self
                .state_ref()
                .unit_ids_in_order()
                .into_iter()
                .filter(|id| {
                    self.state_ref().unit(*id).is_some_and(|unit| {
                        team_types
                            .get(usize::from(unit.team.0))
                            .is_some_and(|kind| *kind == TeamKind::None)
                    })
                })
                .collect();

            for id in cleared {
                self.universe.destroy_unit(id);
            }
        }

        let universe = &mut self.universe;
        universe.set_network_game(false);
        universe.set_play_mode(play_mode);
        universe.set_victory_type(setup.victory_type);
        universe.set_victory_limit(setup.victory_limit);
        for (index, kind) in team_types.iter().enumerate() {
            if scenario || *kind == TeamKind::Computer {
                if let Some(info) = universe.team_mut(TeamId(index as u8)) {
                    info.team_type = *kind;
                }
            }
        }

        if scenario {
            // `saveload.cpp:1042-1043`: a scenario load runs `Ai_Init()` — the file
            // has no AI players for its human slots, so the computer teams start
            // from the clean `Ai_Init` state (task queue empty, `need_init` set —
            // the first `Ai_BeginTurn` builds their tasks) with the weight tables of
            // the chosen difficulty.
            universe.ai_mut().settings.opponent = setup.opponent;
            universe.ai_init();
        } else {
            // `SaveLoad_Load` → `Ai_FileLoad` (`saveload.cpp:1046`, `ai.cpp:164`):
            // the AI players keep the state the file restored (`GameState::load_state`
            // — strategy, spotted units, info/mine maps, target), and only the
            // `Ai_Init` part of the file load runs here: the task queue is emptied,
            // `need_init` stays set so the first `Ai_BeginTurn` rebuilds the tasks of
            // the mission's starting base (`aiplayer.cpp:2242`), and the weight tables
            // follow the setup's opponent (`saveload.cpp:810-821` restores the
            // pre-load settings for missions).
            //
            // `Ai_SetupStrategy` (`ai.cpp:116`) is deliberately **not** called: C++
            // runs it only in `GameManager_InitGame` (`game_manager.cpp:3098`). On a
            // loaded match it would re-roll the team clan and call
            // `ResourceManager_InitClanUnitValues` (`aiplayer.cpp:1186`), which clears
            // the loaded team complexes (`resource_manager.cpp:1291`) — the AI then
            // has no building/resource managers and never builds.
            universe.ai_file_load(setup.opponent);
        }

        let mut loaded = setup.clone();
        loaded.team_types = team_types;
        loaded.timer = saved_timer as u32;
        loaded.endturn = saved_endturn as u32;
        // A save with several human teams is played as hot-seat.
        loaded.hot_seat = loaded.is_hot_seat();

        universe.set_mission_category(match saved_category {
            // The port-only M-HS behavior: a *custom* save with several human
            // teams is played as hot-seat (`GameManager_HumanPlayerCount > 1`).
            MissionCategory::Custom if loaded.is_hot_seat() => MissionCategory::HotSeat,
            // `GAME_STATE_10_LOAD_GAME` (`game_manager.cpp:1929-1936`): the mission
            // category is the loaded mission's, not the setup screen's — C++ calls
            // `SaveLoad_Load(filepath, mission->GetCategory(), …)` and the loader
            // stores the header category (`game.rs:562-564`). A mission keeps its
            // category, so `mission_win_loss` runs the mission script instead of the
            // generic rules.
            category => category,
        });
        // `mission_index` is deliberately **not** written here: the 1-based value
        // from the save header (`saveload.cpp:772`, `game.rs:562`) is what the
        // mission rules receive (`victory.rs:1444`); zeroing it would silently fall
        // back to the generic `mission_index == 0` rules.
        // P3: if the screen settings overrode the mode/victory from the file, we bring
        // `SaveMeta` to the same form — otherwise a repeated save would "drift"
        // relative to the just loaded one.
        {
            let universe = &mut self.universe;
            let snapshot = universe.snapshot();
            let mission_category = snapshot.mission_category();
            let play_mode = snapshot.play_mode();
            let victory_type = snapshot.victory_type();
            let victory_limit = snapshot.victory_limit();
            let meta = universe.save_meta_mut();
            // The header type follows the loaded category: `SaveLoad_Save` writes the
            // mission category (`saveload.cpp:391-396`), so a re-save of a loaded
            // mission keeps its own file type instead of becoming a custom game.
            meta.save_game_type = file_type_for_mission(mission_category);
            meta.ini_options.play_mode = play_mode;
            meta.ini_options.victory_type = victory_type;
            meta.ini_options.victory_limit = victory_limit;
            meta.ini_options.opponent = max_core::enums::Opponent::try_from(setup.opponent)
                .unwrap_or(max_core::enums::Opponent::Average);
            meta.opponent = meta.ini_options.opponent;
        }

        let mut local = LocalGame::new(loaded);
        local.phase = LocalPhase::Advancing;
        self.local = Some(local);
        // Campaign progression: a campaign save resumes the mission its V70 header
        // names (`saveload.cpp:772`, 1-based). A registry start overrides this with
        // the descriptor position right after the load (`menu.cpp:2052-2056`).
        self.campaign_mission_index =
            if self.state_ref().mission_category() == MissionCategory::Campaign {
                Some(usize::from(
                    self.state_ref().mission_index().saturating_sub(1),
                ))
            } else {
                None
            };
        // The left-panel GOAL button follows the loaded mission descriptor
        // (`Mission::GetTitle`/`GetDescription`).
        self.refresh_mission_goal();
        self.hud.clear();
        self.hud.push_log("Local game loaded from a V70 save");
        // `GAME_STATE_10_LOAD_GAME` resumes at the saved active team without
        // re-running its economy (`game_manager.cpp:458-464`).
        self.local_resume_round();

        Ok(())
    }

    /// Saves the local match into the bytes of the `MXLS` container.
    pub fn local_save_bytes(&self) -> Option<Vec<u8>> {
        LocalSave::capture(self).map(|save| save.encode())
    }

    /// Writes the local match to a file (`.mxs`).
    pub fn write_local_save(&self, path: impl AsRef<std::path::Path>) -> Result<usize, String> {
        let bytes = self
            .local_save_bytes()
            .ok_or_else(|| "no local game in progress".to_string())?;
        std::fs::write(path.as_ref(), &bytes)
            .map_err(|error| format!("write {}: {error}", path.as_ref().display()))?;
        Ok(bytes.len())
    }

    /// Reading and checking the local save container.
    pub fn read_local_save(path: impl AsRef<std::path::Path>) -> Result<LocalSave, String> {
        let bytes = std::fs::read(path.as_ref())
            .map_err(|error| format!("read {}: {error}", path.as_ref().display()))?;
        LocalSave::decode(&bytes)
    }
}

/// Command channel of a session — the dispatcher capability (SDL/UI Stage C2).
///
/// The channel is a property of the dispatcher, not a per-call flag: the session
/// input, the menus and the build screens ask the application for it instead of
/// carrying an `online`/`offline` argument (`Dispatcher::advances_turns` decides).
///
/// * [`Self::Local`] — `LocalDispatcher` (`advances_turns = true`): the order is
///   applied through `apply_now` and is ticked in the same frame; save/load are
///   available;
/// * [`Self::Lockstep`] — `NetworkDispatcher` (`advances_turns = false`): the order
///   stays in [`crate::hud::HudState::pending`] until the session driver drains it
///   (`net::flush_hud_orders` → `submit`) and the simulation applies it on a tick;
///   saving is available (the local file is written without packet 16) and loading
///   is refused, exactly as in the original (`saveloadmenu.cpp:459-467`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionChannel {
    /// A local match: immediate application (`apply_now` + the same frame's tick).
    Local,
    /// A lockstep match: queued for the session driver (`hud.pending` → `submit`).
    Lockstep,
}

impl SessionChannel {
    /// The order is applied in the frame that produced it (`apply_now`).
    pub const fn is_local(self) -> bool {
        matches!(self, Self::Local)
    }

    /// The order is queued for the session driver (`hud.pending` → `submit`).
    pub const fn is_lockstep(self) -> bool {
        matches!(self, Self::Lockstep)
    }
}

/// Local-match operations the shared session input/render path reads (stage C §4.2).
///
/// The session input and the session frame are generic over the dispatcher because
/// after the lobby the sink receives `App<NetworkDispatcher>` (§4.2). Guardrail 6
/// keeps the local turn machine (`begin_local_round`/`resume_local_round`/
/// `end_local_turn`) on `App<LocalDispatcher>`, so it is reached through this
/// trait; a network application has no `LocalGame` and answers exactly what the
/// inherent methods answer for `App::local == None`.
///
/// SDL/UI Stage C (C1/C2): the trait also carries the three phases of the single
/// session step ([`crate::session::session_step`]), so the step has no
/// online/offline switch — the dispatcher decides.
pub trait SessionLocal {
    fn local_notice(&self) -> Option<&TurnNotice>;
    fn local_input_blocked(&self) -> bool;
    fn local_acknowledge_turn(&mut self) -> bool;
    fn local_toggle_pause(&mut self) -> bool;
    fn local_end_turn(&mut self);
    fn load_game_slot(&mut self, slot: i32) -> Result<std::path::PathBuf, String>;

    /// The command channel of this session (C2) — the dispatcher capability.
    fn session_channel(&self) -> SessionChannel;

    /// Phase 2 of [`crate::session::session_step`]: route this frame's orders
    /// through the session channel.
    ///
    /// A local match applies them (`apply_now`); a lockstep match hands the queue
    /// to the session driver (`net::flush_hud_orders` → `submit`).
    fn session_orders(&mut self);

    /// Phase 3 of [`crate::session::session_step`]: one clock step of the session.
    ///
    /// The local match runs its phase machine (AI turns, timers); a lockstep match
    /// runs exactly one [`crate::App::tick`].
    fn session_tick(&mut self, dt: f32) -> LocalUpdate;
}

impl SessionLocal for App<max_core::universe::LocalDispatcher> {
    fn local_notice(&self) -> Option<&TurnNotice> {
        self.local.as_ref().and_then(|local| local.notice())
    }

    fn local_input_blocked(&self) -> bool {
        self.local
            .as_ref()
            .is_some_and(|local| local.input_blocked())
    }

    fn local_acknowledge_turn(&mut self) -> bool {
        self.local_acknowledge_turn()
    }

    fn local_toggle_pause(&mut self) -> bool {
        self.local_toggle_pause()
    }

    fn local_end_turn(&mut self) {
        self.local_end_turn();
    }

    fn load_game_slot(&mut self, slot: i32) -> Result<std::path::PathBuf, String> {
        self.load_game_slot(slot)
    }

    /// `LocalDispatcher::advances_turns = true`: orders apply in the frame and are
    /// ticked right away.
    fn session_channel(&self) -> SessionChannel {
        SessionChannel::Local
    }

    /// The local handlers already applied every order through `apply_now` in the
    /// frame that produced it; the step drains a leftover queue so the frame's
    /// tick sees every command (`flush_orders` is the same immediate channel).
    fn session_orders(&mut self) {
        let _ = self.flush_orders();
    }

    fn session_tick(&mut self, dt: f32) -> LocalUpdate {
        self.local_clock(dt)
    }
}

impl SessionLocal for App<crate::net::NetworkDispatcher> {
    fn local_notice(&self) -> Option<&TurnNotice> {
        None
    }

    fn local_input_blocked(&self) -> bool {
        false
    }

    fn local_acknowledge_turn(&mut self) -> bool {
        false
    }

    fn local_toggle_pause(&mut self) -> bool {
        false
    }

    fn local_end_turn(&mut self) {}

    fn load_game_slot(&mut self, _slot: i32) -> Result<std::path::PathBuf, String> {
        Err("Load requires a local game (Single Player or Hot Seat)".to_string())
    }

    /// `NetworkDispatcher::advances_turns = false`: orders queue for the driver.
    fn session_channel(&self) -> SessionChannel {
        SessionChannel::Lockstep
    }

    /// Hands the orders collected by the input of this frame to the facade
    /// (`submit(Broadcast)`); the following tick queues them and the driver
    /// broadcasts the outgoing DTOs.
    fn session_orders(&mut self) {
        self.flush_hud_orders();
    }

    /// One simulation tick — `GameManager_ProcessTick` of the lockstep driver.
    ///
    /// The turn timer is the lockstep counterpart of `GameManager_SyncTurnTimer`
    /// (`game_manager.cpp:5033-5061`): the clock of the round counts down on the
    /// fixed session frames and, at zero, raises the same end-turn request the
    /// End Turn button does (`GameManager_RequestMenuExit`).
    fn session_tick(&mut self, dt: f32) -> LocalUpdate {
        if dt > 0.0 && self.advance_network_turn_timer(dt) {
            // The party Turn Time of the **local human's** turn ran out: the same
            // end-turn request the End Turn button raises (`GameManager_RequestMenuExit`,
            // `game_manager.cpp:5048-5051`). One line, so a playtest can prove that
            // the human clock is the party setting (and that it closes the turn).
            if self.state_ref().active_turn_team() == self.state_ref().player_team() {
                tracing::info!(
                    "network turn timer expired: team {} turn={} after {} s \
                     (party settings[\"timer\"])",
                    self.state_ref().player_team().0,
                    self.state_ref().turn_counter(),
                    self.network_turn_timer_party_limit()
                );
            }
            self.hud_mut().request_end_turn();
        }

        let _ = self.tick();

        LocalUpdate::default()
    }
}
