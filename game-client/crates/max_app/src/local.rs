//! M-SP: local match (1 human + 1–3 computers) without the network.
//!
//! # What this is a port of
//!
//! The loop repeats `GameManager_GameLoop` + `GameManager_TeamTurnTurnBased`
//! (`max-cpp-port/src/game_manager.cpp:463`):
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

/// Local match parameters — what the setup screen returns.
///
/// Default values — `settings.cpp` (`timer=180`, `endturn=45`,
/// `start_gold=150`, `victory_type=0`, `victory_limit=50`, `opponent=1`,
/// resource levels `1/1/1/0`).
///
/// The game mode is the owner's decision (2026-12-03): a fresh match is
/// [`PlayMode::TurnBased`], while the `Setup` dialog keeps both radio items, so
/// `Simultaneous Moves` remains selectable. The C++ settings default is `1`
/// (`play_mode`, `settings.cpp:120` — simultaneous); the port deliberately starts
/// turn-based (see `max-brh-docs/architecture/client/plan-modes.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalSetup {
    /// Human name (the player team).
    pub player_name: String,
    /// Planet `0..=23` (`settings["world"]`).
    pub world: i64,
    /// AI difficulty (`settings["opponent"]`, 0..=5).
    pub opponent: u8,
    /// Seconds per human turn (0 — no timer).
    pub timer: u32,
    /// Seconds to finish the AI turn (`settings["endturn"]`).
    pub endturn: u32,
    /// Game mode (`settings["play_mode"]`).
    pub play_mode: max_core::enums::PlayMode,
    /// Starting credits (`settings["start_gold"]`, 0..=250).
    pub start_gold: u32,
    /// Raw material level (`raw_resource` 0–2).
    pub raw: u8,
    /// Fuel level.
    pub fuel: u8,
    /// Gold level.
    pub gold: u8,
    /// Alien debris level.
    pub derelicts: u8,
    /// Victory condition (`victory_type`).
    pub victory_type: max_core::enums::VictoryType,
    /// Victory limit (`victory_limit`).
    pub victory_limit: i32,
    /// Who controls whom: 4 slots (`menu_team_player_setting`).
    pub team_types: [TeamKind; LOCAL_TEAM_COUNT],
    /// M-AI (F1): which **driver** leads a `Computer` slot
    /// (`max-brh-docs/architecture/ai-plugin-design.md` §6.3).
    ///
    /// `None` (the default) — the port's own AI, exactly as before the modular-AI
    /// layer existed (gate G1). `Some(id)` — an external order source from
    /// `max_drivers` (F1 ships the deterministic `plugin.scripted-demo`); the engine
    /// then reports `TurnEvent::Driver` for the slot and runs no `Ai_BeginTurn`.
    ///
    /// Not part of the V70 save and not part of the `MXLS` container: the assignment
    /// is match configuration (like the seed), and a loaded local match starts with
    /// the built-in AI for every computer slot (documented in the design doc).
    pub team_drivers: [Option<max_drivers::DriverId>; LOCAL_TEAM_COUNT],
    /// Clan of each team (`menu_team_clan_setting`); `Random` — 0.
    pub team_clans: [max_core::enums::TeamClan; LOCAL_TEAM_COUNT],
    /// M-HS: **hot-seat** match (`MISSION_CATEGORY_HOT_SEAT`).
    ///
    /// In C++ the mode is set not by a match setting but by the chosen menu item:
    /// `menu_custom_game_menu(is_single_player)` (`menu.cpp:2115`) loads
    /// a mission of the `MISSION_CATEGORY_HOT_SEAT` category, and the rules of
    /// `ChoosePlayerMenu` (how many humans are allowed) and the team names depend on it. Here the
    /// flag is stored next to `team_types`, so that the same rules can be checked
    /// without the UI (`LocalSetup::validate`).
    pub hot_seat: bool,
    /// Map generation seed (`Remote_RngSeed`).
    pub seed: u32,
    /// Landing points chosen in the site select phase (`GameManager_SelectSite`).
    ///
    /// `None` — the team did not go through the selection (AI or the old path):
    /// [`START_POSITIONS`] and `setup::find_valid_starting_position` are used.
    pub start_positions: [Option<Point>; LOCAL_TEAM_COUNT],
    /// Loadout after mobilization (`CargoMenu`): the free `SC_L0001` plus
    /// the purchased units. `None` — [`max_core::deploy::DEFAULT_MISSION_LOADOUT`].
    pub team_loadouts: [Option<Vec<max_core::deploy::TeamSupply>>; LOCAL_TEAM_COUNT],
    /// The unspent starting deposit after mobilization
    /// (`TeamMissionSupplies::team_gold`, `cargomenu.cpp:430-459`).
    /// `None` — `start_gold`.
    ///
    /// Ledger of the start phases only: the deposit is burned at landing
    /// (`max_core::deploy::deploy_team_supplies`) and never becomes match gold.
    pub team_gold: [Option<u32>; LOCAL_TEAM_COUNT],
    /// Attribute upgrades purchased in `CargoMenu`
    /// (`unitvalues_actual` → `TeamUnits.current_values` before landing).
    pub team_upgrades: [Option<Vec<(max_core::enums::UnitType, max_core::unit_values::UnitValues)>>;
        LOCAL_TEAM_COUNT],
    /// The team's `stats_gold_spent_on_upgrades` (`CargoMenu::CommitUpgradeChanges`).
    pub team_gold_spent: [Option<u32>; LOCAL_TEAM_COUNT],
}

impl Default for LocalSetup {
    fn default() -> Self {
        Self {
            player_name: "Player".to_string(),
            world: 0,
            opponent: max_core::enums::Opponent::Average as u8,
            timer: 180,
            endturn: 45,
            play_mode: max_core::enums::PlayMode::TurnBased,
            start_gold: 150,
            raw: 1,
            fuel: 1,
            gold: 1,
            derelicts: 0,
            victory_type: max_core::enums::VictoryType::Duration,
            victory_limit: 50,
            // `menu_choose_player_menu_loop`: RED — human, GREEN — computer,
            // BLUE/GRAY — empty.
            team_types: [
                TeamKind::Player,
                TeamKind::Computer,
                TeamKind::None,
                TeamKind::None,
            ],
            team_drivers: std::array::from_fn(|_| None),
            team_clans: [max_core::enums::TeamClan::Random; LOCAL_TEAM_COUNT],
            hot_seat: false,
            seed: 0,
            start_positions: [None; LOCAL_TEAM_COUNT],
            team_loadouts: std::array::from_fn(|_| None),
            team_gold: [None; LOCAL_TEAM_COUNT],
            team_upgrades: std::array::from_fn(|_| None),
            team_gold_spent: [None; LOCAL_TEAM_COUNT],
        }
    }
}

impl LocalSetup {
    /// The human team (the first `Player`); `None` — an invalid setup.
    pub fn human_team(&self) -> Option<TeamId> {
        self.team_types
            .iter()
            .position(|kind| *kind == TeamKind::Player)
            .map(|index| TeamId(index as u8))
    }

    /// All human teams in slot order (`GameManager_UpdateHumanPlayerCount`).
    pub fn human_teams(&self) -> Vec<TeamId> {
        crate::hotseat::human_teams(&self.team_types)
    }

    /// How many humans play (`GameManager_HumanPlayerCount`).
    pub fn human_count(&self) -> usize {
        self.team_types
            .iter()
            .filter(|kind| **kind == TeamKind::Player)
            .count()
    }

    /// Hot-seat match: more than one human
    /// (`GameManager_HumanPlayerCount > 1`, `game_manager.cpp:3276`).
    ///
    /// It is this count that makes C++ enable turn-based, show the
    /// «Begin turn» window and take the names `Red Team`/`Green Team`/…
    pub fn is_hot_seat(&self) -> bool {
        self.human_count() > 1
    }

    /// The setup was made via `Hot Seat Game`
    /// (`menu_custom_game_menu(false)`), even if there are fewer than two humans yet.
    ///
    /// Needed by the `ChoosePlayerMenu::EventDone` rules: hot-seat requires two
    /// humans, a single game — one human and a computer.
    pub fn hot_seat_settings(&self) -> bool {
        self.hot_seat || self.is_hot_seat()
    }

    /// Game mode taking `GameManager_UpdateHumanPlayerCount` into account: hot-seat is always
    /// turn-based (`GameManager_PlayMode = PLAY_MODE_TURN_BASED`), the
    /// "Simultaneous Moves" setting does not apply in it.
    pub fn effective_play_mode(&self) -> PlayMode {
        if self.is_hot_seat() {
            PlayMode::TurnBased
        } else {
            self.play_mode
        }
    }

    /// Team name in the match (`menu_team_name_setting`).
    ///
    /// In a single game the human gets `player_name` (`menu.cpp:1944`), in
    /// hot-seat all teams are called `Red Team`/`Green Team`/… — the player name
    /// there is one for all and is not substituted.
    pub fn display_name(&self, team: TeamId) -> String {
        if !self.is_hot_seat() && Some(team) == self.human_team() {
            self.player_name.clone()
        } else {
            crate::hotseat::team_display_name(team).to_string()
        }
    }

    /// Computer teams in slot order.
    pub fn ai_teams(&self) -> Vec<TeamId> {
        self.team_types
            .iter()
            .enumerate()
            .filter(|(_, kind)| **kind == TeamKind::Computer)
            .map(|(index, _)| TeamId(index as u8))
            .collect()
    }

    /// Playing teams (not `None`) in slot order.
    pub fn playing_teams(&self) -> Vec<TeamId> {
        self.team_types
            .iter()
            .enumerate()
            .filter(|(_, kind)| **kind != TeamKind::None)
            .map(|(index, _)| TeamId(index as u8))
            .collect()
    }

    /// The driver configured for `team`, if any (`ai-plugin-design.md` §6.3).
    pub fn driver_for(&self, team: TeamId) -> Option<&max_drivers::DriverId> {
        self.team_drivers
            .get(usize::from(team.0))
            .and_then(|driver| driver.as_ref())
    }

    /// Drivers of all slots in slot order (empty slots are skipped).
    pub fn drivers(&self) -> Vec<(TeamId, max_drivers::DriverId)> {
        self.team_drivers
            .iter()
            .enumerate()
            .filter_map(|(index, driver)| {
                driver.clone().map(|driver| (TeamId(index as u8), driver))
            })
            .collect()
    }

    /// Assigns (or clears) the driver of `team`.
    pub fn set_team_driver(&mut self, team: TeamId, driver: Option<max_drivers::DriverId>) {
        if let Some(slot) = self.team_drivers.get_mut(usize::from(team.0)) {
            *slot = driver;
        }
    }

    /// Setup validation by `ChoosePlayerMenu::EventDone` (`chooseplayermenu.cpp:212`).
    ///
    /// Single game (`is_single_player = true`): at least two participants
    /// (human + computer), while «Human» on another slot in the UI copies
    /// the flag — there are never two humans there.
    ///
    /// Hot-seat (`is_single_player = false`): `human_player_count < 2` —
    /// error `_(06ec)`; computers in the mix are allowed (in C++ `EventDone`
    /// counts humans and computers separately, and `GameManager_UpdateHumanPlayerCount`
    /// simply force-enables turn-based).
    pub fn validate(&self) -> Result<(), String> {
        let humans = self.human_count();
        let playing = self.playing_teams().len();

        // M-AI (F1): a driver leads a computer slot only — a human or an empty slot
        // has no order source to drive (`ai-plugin-design.md` §6.3).
        for (team, driver) in self.drivers() {
            let kind = self
                .team_types
                .get(usize::from(team.0))
                .copied()
                .unwrap_or(TeamKind::None);

            if kind != TeamKind::Computer {
                return Err(format!(
                    "driver {driver:?} needs a computer slot ({team:?} is {kind:?})"
                ));
            }

            if !crate::drivers::driver_id_known(&driver) {
                return Err(format!("unknown driver {driver:?}"));
            }
        }

        if playing < 2 {
            return Err(crate::hotseat::MSG_TWO_PLAYERS.to_string());
        }

        if humans == 0 {
            return Err("There must be at least one human player.".to_string());
        }

        if self.hot_seat_settings() {
            if humans < 2 {
                return Err(crate::hotseat::MSG_TWO_HUMANS.to_string());
            }

            return Ok(());
        }

        if humans > 1 {
            return Err("single player game allows only one human team".to_string());
        }

        if !self
            .team_types
            .iter()
            .any(|kind| *kind == TeamKind::Computer)
        {
            return Err("There must be at least one computer opponent.".to_string());
        }

        Ok(())
    }

    /// `NewGameConfig` for [`App::start_local_game`].
    ///
    /// If the start phases have already run (mobilization and/or site selection), their
    /// result goes into [`NewGameConfig::deployments`]: landing points — from
    /// [`Self::start_positions`], the deposit ledger — from [`Self::team_gold`],
    /// loadout — from [`Self::team_loadouts`]. The deposit itself burns at landing;
    /// without the phases the behavior is the former (one `SC_L0001` loadout and
    /// `start_gold` as the deposit for all).
    pub fn new_game_config(&self) -> NewGameConfig {
        let level = |value: u8| ResourceLevel::new(value).unwrap_or(ResourceLevel::NORMAL);
        let human = self.human_team().unwrap_or(TeamId::RED);
        let phases_ran = self.start_positions.iter().any(Option::is_some)
            || self.team_loadouts.iter().any(Option::is_some)
            || self.team_gold.iter().any(Option::is_some)
            || self.team_upgrades.iter().any(Option::is_some);
        let teams: Vec<TeamStart> = self
            .playing_teams()
            .into_iter()
            .map(|team| {
                let index = team.0 as usize % LOCAL_TEAM_COUNT;

                TeamStart::new(
                    team,
                    self.start_positions[index].unwrap_or(START_POSITIONS[index]),
                )
            })
            .collect();
        let deployments = if phases_ran {
            teams
                .iter()
                .map(|start| {
                    let index = start.team.0 as usize % LOCAL_TEAM_COUNT;

                    max_core::deploy::TeamDeployment {
                        team: start.team,
                        position: start.position,
                        gold: self.team_gold[index].unwrap_or(self.start_gold),
                        supplies: self.team_loadouts[index]
                            .clone()
                            .unwrap_or_else(|| max_core::deploy::DEFAULT_MISSION_LOADOUT.to_vec()),
                        upgrades: self.team_upgrades[index].clone().unwrap_or_default(),
                        gold_spent_on_upgrades: self.team_gold_spent[index].unwrap_or(0),
                    }
                })
                .collect()
        } else {
            Vec::new()
        };

        NewGameConfig {
            planet: planet_for_world(self.world),
            seed: self.seed,
            raw: level(self.raw),
            fuel: level(self.fuel),
            gold: level(self.gold),
            derelicts: level(self.derelicts),
            teams,
            player_team: human,
            human_teams: self.human_teams(),
            start_gold: self.start_gold,
            clans: self.team_clans,
            deployments,
            // `Ai_SetupStrategy` runs inside the world generator (before the landing),
            // so the difficulty and the victory settings of the match travel with
            // the config; the per-slot forced strategy has no menu field yet
            // (`menu_team_strategy_setting` is still read from the defaults).
            opponent: self.opponent,
            team_strategy: [None; max_core::game::PLAYER_TEAM_COUNT],
            victory_type: self.victory_type,
            victory_limit: self.victory_limit,
        }
    }
}

/// Planet by index `0..=23` (like `Planet::try_from`, with clamping).
pub fn planet_for_world(world: i64) -> max_core::enums::Planet {
    max_core::enums::Planet::try_from(world.clamp(0, 23) as u8)
        .unwrap_or(max_core::enums::Planet::Snowcrab)
}

/// Local match phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalPhase {
    /// Human turn: waiting for input (or the timer).
    PlayerTurn,
    /// Computer turn of `team`.
    AiTurn(TeamId),
    /// The round is over, a transition is in progress (`finish_turn`/the next team).
    Advancing,
    /// The match is over (victory/defeat).
    Finished,
}

impl LocalPhase {
    /// Phase caption for the status line.
    pub fn caption(self) -> String {
        match self {
            Self::PlayerTurn => "Your turn".to_string(),
            Self::AiTurn(team) => format!("Computer turn: {}", team_name(team)),
            Self::Advancing => "Next turn".to_string(),
            Self::Finished => "Game over".to_string(),
        }
    }
}
/// Match result — data of the victory/defeat screen.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalOutcome {
    /// Whether the human team won (`menu_wrap_up_game`: `is_winner`).
    pub victory: bool,
    /// The team on whose turn the round closed (`GameManager_PlayerTeam`).
    ///
    /// In a single game this is the only human; in hot-seat — the one who moved
    /// last (C++ also passes `GameManager_PlayerTeam` to the screen).
    pub team: TeamId,
    /// `WinLoss_EvaluateStatus` at the moment the round is closed.
    pub status: WinLossStatus,
    /// The turn number at which the match ended.
    pub turn_counter: i32,
    /// Human team name (for the screen title).
    pub player_name: String,
}

/// Local match state.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalGame {
    /// Settings the match was started with.
    pub setup: LocalSetup,
    /// Phase.
    pub phase: LocalPhase,
    /// The team that is moving now.
    pub active_team: TeamId,
    /// Remaining turn timer, seconds (`GameManager_TurnTimerValue`).
    pub timer_left: f32,
    /// Pause (`PauseMenu`): ticks and the timer are stopped.
    pub paused: bool,
    /// Ticks in the current AI turn.
    pub ai_ticks: u32,
    /// Length of the current AI turn window, simulation ticks; `0` — no window.
    ///
    /// `settings["endturn"]` read at the AI turn start (the oracle reads it in
    /// `GameManager_HandleTurnTimer`/`GameManager_UpdateGui`, i.e. at the turn
    /// change) and converted at the fixed 60 Hz step. The window is the **main**
    /// end-of-turn trigger in real time; `0` means the setting is absent and the
    /// `end_turn_retry_counter` fallback closes the turn.
    pub ai_window_ticks: u32,
    /// Match result.
    pub outcome: Option<LocalOutcome>,
    /// M-HS: human teams in slot order (`GameManager_UpdateHumanPlayerCount`).
    pub human_teams: Vec<TeamId>,
    /// M-HS: the turn-transition window (`GameManager_UpdateGuiControl`); while it is
    /// open, the turn timer is stopped and input accepts only confirmation.
    pub notice: Option<TurnNotice>,
    /// Team names renamed by the player in game (`Preferences` →
    /// «Player Name»). C++ `OptionsMenu` in `PREFSPIC` edits
    /// `menu_team_name_setting[team]` (`optionsmenu.cpp:177,552`), not only
    /// the global `player_name`; `None` — the default name from
    /// [`LocalSetup::display_name`]. Not part of the simulation CRC: it is a UI
    /// name (like `Settings` in C++).
    pub team_names: [Option<String>; LOCAL_TEAM_COUNT],
    /// Camera kept for a team that has already played (`CTInfo::camera_position`).
    ///
    /// C++ stores the view of the team that is handing the turn over
    /// (`GameManager_GuiSwitchTeam`, `game_manager.cpp:5220-5240`) and restores it
    /// when that human takes the turn again
    /// (`GameManager_UpdatePanelButtons` → `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, …)`,
    /// `:3750`). The world state of the port is a single viewport, so this is the
    /// only per-team presentation state; it is not part of the snapshot/CRC.
    /// A pixel center is kept (the port camera scrolls smoothly, C++ keeps a grid).
    pub camera_positions: [Option<(i32, i32)>; LOCAL_TEAM_COUNT],
    /// Selection kept for a team that has already played
    /// (`CTInfo::selected_unit`).
    ///
    /// C++ stores the selected unit of the team that is handing the turn over
    /// (`GameManager_GuiSwitchTeam`, `game_manager.cpp:5225`) and restores it when
    /// that human takes the turn again (`GameManager_UpdatePanelButtons`,
    /// `:3752-3753`). A single human keeps the selection across the AI turn. UI
    /// state: not part of the snapshot/CRC.
    pub selected_units: [Option<UnitId>; LOCAL_TEAM_COUNT],
}

impl LocalGame {
    /// A new match by the settings.
    pub fn new(setup: LocalSetup) -> Self {
        let human = setup.human_team().unwrap_or(TeamId::RED);
        let human_teams = setup.human_teams();

        Self {
            timer_left: setup.timer as f32,
            setup,
            phase: LocalPhase::PlayerTurn,
            active_team: human,
            paused: false,
            ai_ticks: 0,
            ai_window_ticks: 0,
            outcome: None,
            human_teams,
            notice: None,
            team_names: std::array::from_fn(|_| None),
            camera_positions: [None; LOCAL_TEAM_COUNT],
            selected_units: [None; LOCAL_TEAM_COUNT],
        }
    }

    /// Remembers the camera of `team` — `GameManager_GuiSwitchTeam`
    /// (`game_manager.cpp:5227-5228`): `team_info->camera_position = GameManager_MapViewCenter`.
    pub fn remember_camera(&mut self, team: TeamId, center: (i32, i32)) {
        if let Some(slot) = self.camera_positions.get_mut(usize::from(team.0)) {
            *slot = Some(center);
        }
    }

    /// Camera saved for `team`, if that team has already handed a turn over.
    pub fn camera_position(&self, team: TeamId) -> Option<(i32, i32)> {
        self.camera_positions
            .get(usize::from(team.0))
            .copied()
            .flatten()
    }

    /// Remembers the selected unit of `team` — `GameManager_GuiSwitchTeam`
    /// (`game_manager.cpp:5225`): `team_info->selected_unit = GameManager_SelectedUnit`.
    pub fn remember_selection(&mut self, team: TeamId, selected: Option<UnitId>) {
        if let Some(slot) = self.selected_units.get_mut(usize::from(team.0)) {
            *slot = selected;
        }
    }

    /// Selection saved for `team`, if that team has already handed a turn over.
    pub fn selection(&self, team: TeamId) -> Option<UnitId> {
        self.selected_units
            .get(usize::from(team.0))
            .copied()
            .flatten()
    }

    /// Team name in game: the rename from Preferences or
    /// [`LocalSetup::display_name`] (`menu_team_name_setting` C++).
    pub fn display_name(&self, team: TeamId) -> String {
        self.team_names
            .get(usize::from(team.0))
            .and_then(|name| name.clone())
            .unwrap_or_else(|| self.setup.display_name(team))
    }

    /// Renames a team (`OptionsMenu` `PREFSPIC` → `player_name`).
    ///
    /// In a single game the human team name coincides with `player_name`
    /// (`menu.cpp:1944`), so `setup.player_name` is updated too — otherwise
    /// the name would diverge between the victory screen and the V70 save.
    pub fn rename_team(&mut self, team: TeamId, name: impl Into<String>) {
        let name = name.into();

        if let Some(slot) = self.team_names.get_mut(usize::from(team.0)) {
            *slot = Some(name.clone());
        }

        if !self.is_hot_seat() && Some(team) == self.setup.human_team() {
            self.setup.player_name = name;
        }
    }

    /// The match is over.
    pub fn finished(&self) -> bool {
        self.outcome.is_some()
    }

    /// Whether the human won (for the screen).
    pub fn victory(&self) -> bool {
        self.outcome.as_ref().is_some_and(|outcome| outcome.victory)
    }

    /// Hot-seat match (`GameManager_HumanPlayerCount > 1`).
    pub fn is_hot_seat(&self) -> bool {
        self.human_teams.len() > 1
    }

    /// The turn-transition window is open.
    pub fn notice(&self) -> Option<&TurnNotice> {
        self.notice.as_ref()
    }

    /// Confirmation of the turn-transition window (`DialogMenu`: a click on `OK`, Enter, Esc).
    ///
    /// Returns `true` if the window actually closed.
    pub fn dismiss_notice(&mut self) -> bool {
        self.notice.take().is_some()
    }

    /// The human turn is in progress (`LocalPhase::PlayerTurn`).
    pub fn is_human_turn(&self) -> bool {
        self.phase == LocalPhase::PlayerTurn
    }

    /// Order input is blocked: AI turn, transition or the open transition window.
    ///
    /// In C++ during the computer turn the map is not redrawn
    /// (`game_manager.cpp:1179`) and orders to foreign/inactive teams are
    /// discarded (`GameManager_ActiveTurnTeam`), and while `DialogMenu` is open,
    /// the loop sits in `Run()` at all.
    pub fn input_blocked(&self) -> bool {
        self.notice.is_some() || self.phase != LocalPhase::PlayerTurn
    }

    /// Phase caption taking the team into account (hot-seat: whose turn).
    pub fn phase_caption(&self) -> String {
        match self.phase {
            LocalPhase::PlayerTurn => {
                if self.is_hot_seat() {
                    format!(
                        "{}'s turn",
                        crate::hotseat::team_display_name(self.active_team)
                    )
                } else {
                    "Your turn".to_string()
                }
            }
            LocalPhase::AiTurn(team) => format!("Computer turn: {}", team_name(team)),
            LocalPhase::Advancing => "Next turn".to_string(),
            LocalPhase::Finished => "Game over".to_string(),
        }
    }

    /// Match status line (phase, turn, timer).
    pub fn status_line(&self, turn_counter: i32) -> String {
        let timer = if self.setup.timer == 0 {
            String::new()
        } else if self.phase == LocalPhase::PlayerTurn {
            format!(" · {}s", self.timer_left.ceil().max(0.0) as i32)
        } else {
            String::new()
        };

        let paused = if self.paused { " · PAUSED" } else { "" };
        let notice = match self.notice.as_ref() {
            Some(notice) => format!(" · {} begins turn", team_name(notice.team)),
            None => String::new(),
        };

        format!(
            "LOCAL · turn {} · {}{}{}{} · LMB select/move · RMB select/cancel · End Turn",
            turn_counter,
            self.phase_caption(),
            timer,
            notice,
            paused
        )
    }
}

/// What [`App::local_update`] did per call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LocalUpdate {
    /// The simulation tick ran.
    pub ticked: bool,
    /// A turn was closed (human or AI).
    pub turn_closed: bool,
    /// The computer turn started.
    pub ai_started: bool,
    /// The match ended in this call.
    pub finished: bool,
}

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
impl App {
    /// Starts a local match (`menu_custom_game_menu` → `GameManager_InitGame`).
    ///
    /// Sets `team_types` from the settings (`TeamKind`), `network_game = false`
    /// (`Remote_IsNetworkGame`), the game mode, timers and the victory condition, then
    /// chooses AI strategies (`Ai_SetupStrategy` for each computer
    /// team — `GameManager_InitGame`) and passes the first turn.
    pub fn start_local_game(&mut self, setup: &LocalSetup) -> Result<(), String> {
        self.start_local_game_inner(setup, None)
    }

    /// [`Self::start_local_game`] with an injected transport for the LLM adapters.
    ///
    /// The integration gate and the smoke run inject a mock/replayable transport here;
    /// a regular launch uses the built-in one (`None`). Everything else — providers,
    /// fallback, budgeting — is the ordinary match start.
    pub fn start_local_game_with_llm_transport(
        &mut self,
        setup: &LocalSetup,
        transport: std::sync::Arc<dyn max_ai_llm::HttpTransport>,
    ) -> Result<(), String> {
        self.start_local_game_inner(setup, Some(transport))
    }

    fn start_local_game_inner(
        &mut self,
        setup: &LocalSetup,
        llm_transport: Option<std::sync::Arc<dyn max_ai_llm::HttpTransport>>,
    ) -> Result<(), String> {
        setup.validate()?;

        // `GameConfigMenu` `Done` writes the same `settings["timer"]`/`["endturn"]`
        // (`gameconfigmenu.cpp:134-141,273-274`) that `OptionsMenu` shows and edits;
        // afterwards the match reads them at every turn start
        // (`GameManager_UpdateGui`, `game_manager.cpp:2416-2471`).
        self.preferences.turn_timer = setup.timer.min(i32::MAX as u32) as i32;
        self.preferences.endturn = setup.endturn.min(i32::MAX as u32) as i32;
        // The name also comes from the settings (`settings["player_name"]`,
        // `menu.cpp:1944`): the field on the setup screen writes it back the same
        // way as `GameConfigMenu` — into `settings`.
        if !setup.player_name.is_empty() {
            self.preferences.player_name = setup.player_name.clone();
        }

        let human = setup.human_team().unwrap_or(TeamId::RED);
        let config = setup.new_game_config();
        let report = self
            .new_game(&config)
            .map_err(|error| format!("local game: {error:#}"))?;

        let universe = &mut self.universe;

        // Install tail of the local match (Stage C3): the world was already installed
        // by `new_game` → `App::install_world` → `App::adopt_universe`, which applies
        // the live `enemy_halt` setting; the fields below are the match configuration
        // (install code, not UI — no command is routed here).
        // `Remote_IsNetworkGame = false` — a local match, not lockstep.
        universe.set_network_game(false);
        // `GameManager_UpdateHumanPlayerCount`: hot-seat is always turn-based.
        universe.set_play_mode(setup.effective_play_mode());
        universe.set_victory_type(setup.victory_type);
        universe.set_victory_limit(setup.victory_limit);
        // `menu_custom_game_menu`: `MISSION_CATEGORY_CUSTOM` / `MISSION_CATEGORY_HOT_SEAT`.
        universe.set_mission_category(if setup.is_hot_seat() {
            MissionCategory::HotSeat
        } else {
            MissionCategory::Custom
        });
        universe.set_mission_index(0);
        universe.set_player_team(human);
        // `GameManager_InitGame`: `GameManager_PlayerTeam = PLAYER_TEAM_ALIEN`
        // (or the first computer team). In hot-seat it follows that the
        // «Begin turn» window is shown to the first human team too —
        // `GameManager_PlayerTeam != team` (`game_manager.cpp:3076`, `:2440`).
        if setup.is_hot_seat() {
            universe.set_player_team(TeamId::ALIEN);
        }
        universe.set_active_turn_team(human);
        universe.set_game_state(GameStateType::InGame);
        universe.set_turn_counter(1);
        // `new_game` sets `Player` only for the first team; in hot-seat there are
        // several humans (`GameManager_InitGame`: each team's type from the settings).
        for team in setup.human_teams() {
            if let Some(info) = universe.team_mut(team) {
                info.team_type = TeamKind::Player;
            }
        }
        if let Some(info) = universe.team_mut(human) {
            info.team_type = TeamKind::Player;
        }
        for index in 0..LOCAL_TEAM_COUNT {
            if let Some(info) = universe.team_mut(TeamId(index as u8)) {
                info.team_clan = setup.team_clans[index];
            }
        }
        universe.ai_mut().settings.opponent = setup.opponent;
        universe.ai_mut().all_visible = false;

        // M-AI (F1): install the slot drivers before the first turn starts. A slot
        // without a driver (or with a refused one) keeps `SlotDriver::Builtin`, so a
        // default match is the previous port bit for bit (gate G1).
        self.driver_host.shutdown_all();
        let providers = self.slot_providers.clone();
        let installations = crate::drivers::install_local_drivers_with(
            universe,
            &mut self.driver_host,
            setup,
            providers.as_ref(),
            llm_transport,
            self.bt_tree,
        );
        let mut refused: Vec<(TeamId, max_drivers::DriverId, max_drivers::DriverError)> =
            Vec::new();
        for (team, outcome) in installations {
            if let Err(error) = outcome {
                if let Some(driver) = setup.driver_for(team) {
                    refused.push((team, driver.clone(), error));
                }
            }
        }
        let installed_log = crate::drivers::installation_log_line(setup);

        // `Ai_Init` + `Ai_SetupStrategy` no longer run here: the world generator does
        // it before the landing (`build_world_into`), because
        // `RollTeamMissionSupplies` (`aiplayer.cpp:1305`) spends the starting deposit
        // on the pre-deployment purchases. `Ai_SetupStrategy` is idempotent, so the
        // application cannot roll a second strategy over the already landed units.

        let local = LocalGame::new(setup.clone());

        tracing::info!(
            "local game: planet={:?} teams={} aliens={} units={} player={:?} humans={:?} ai={:?} mode={:?} hot_seat={}",
            report.planet,
            report.teams,
            report.aliens,
            report.units,
            human,
            setup.human_teams(),
            setup.ai_teams(),
            setup.play_mode,
            setup.is_hot_seat()
        );

        self.local = Some(local);
        // P3: match settings for the V70 write (`SaveFormatHeader`/`IniOptions`),
        // plus the player's current `IniPreferences` (7 × `signed int`).
        let meta =
            crate::saveload::save_meta_for_local_game_with(setup, &self.preferences.to_ini());
        self.universe.set_save_meta(meta);
        self.hud.clear();
        self.close_unit_menu();
        if setup.is_hot_seat() {
            self.hud.push_log(format!(
                "Hot seat: {} human players, {} computer(s)",
                setup.human_count(),
                setup.ai_teams().len()
            ));
        } else {
            self.hud.push_log(format!(
                "Local game: {} vs {} computer(s)",
                setup.player_name,
                setup.ai_teams().len()
            ));
        }
        // M-AI (F1): the driver report of the match start (§4.5: a refused/fallen-back
        // driver is a visible event, not a silent substitution).
        if let Some(line) = installed_log {
            self.hud.push_log(line);
        }
        for (team, driver, error) in refused {
            self.hud
                .push_log(crate::drivers::refusal_log_line(team, &driver, &error));
        }
        self.local_begin_round();

        Ok(())
    }

    /// Continues a local match from a save container (see
    /// [`max_app::session_save`]).
    pub fn set_local_game(&mut self, local: LocalGame) {
        self.local = Some(local);
    }

    /// Exit to the menu: the local match is forgotten.
    ///
    /// `menu.cpp:518-545`: the C++ wrap-up runs the campaign progression after the
    /// victory/story screens and before the main menu returns, so a won campaign
    /// mission is advanced here, while the match result is still available
    /// ([`crate::campaign`]).
    pub fn leave_local_game(&mut self) {
        self.advance_campaign_after_victory();
        self.local = None;
        // M-AI (F1): release the drivers of the finished match (an adapter may hold
        // threads/connections — `PlayerDriver::shutdown`, `ai-plugin-design.md` §4.1).
        self.driver_host.shutdown_all();
        self.close_build_menu();
        self.close_build_site();
        self.close_research_menu();
        self.close_unit_menu();
        self.close_help();
        self.hud.clear();
        // The persistent unit sound belongs to the finished match
        // (`SoundManager::FreeAllSamples`, `sound_manager.cpp:613-628`); the next
        // `present_combat_audio` stops the loop voice.
        self.unit_sfx.reset();
        self.unit_loop = None;
        self.unit_loop_restart = false;
    }

    /// `GameManager_TeamTurnTurnBased` round entry: the deterministic round
    /// cursor is reset and the machine advances to the first playing team — both
    /// inside the facade ([`max_core::universe::GameUniverse::begin_local_round`]).
    /// The application only sets the [`LocalPhase`] and consumes the notices.
    fn local_begin_round(&mut self) {
        {
            let mut local = self.local.take().expect("local game must exist");
            local.phase = LocalPhase::Advancing;
            self.local = Some(local);
        }
        self.universe.begin_local_round();
        self.local_next_team(true);
    }

    /// Round entry of a **loaded** match — `GAME_STATE_10_LOAD_GAME`
    /// (`game_manager.cpp:458-480`).
    ///
    /// The facade resumes at the saved `active_turn_team` and skips the economy of
    /// that team ([`max_core::universe::GameUniverse::resume_local_round`]): it was
    /// already applied before the save. C++ starts exactly one team here and breaks
    /// out of the turn loop (`:476-480`), so the application does not run the round
    /// machine beyond that first notice.
    ///
    /// If the saved active slot is not a playing team any more (a team
    /// `TEAM_TYPE_NONE`/`TEAM_TYPE_ELIMINATED`, or a slot after the last playing
    /// one), C++ never enters the loop body and the game loop falls through; a local
    /// match in the port cannot exit that way, so it falls back to the normal round
    /// entry — the only path that can make progress (economy applied once, there is
    /// no saved turn to duplicate).
    fn local_resume_round(&mut self) {
        {
            let mut local = self.local.take().expect("local game must exist");
            local.phase = LocalPhase::Advancing;
            self.local = Some(local);
        }
        if !self.universe.resume_local_round() {
            self.universe.begin_local_round();
        }
        // `GameManager_UpdateGui` skips `GameManager_ProgressBuildState` for
        // `GAME_STATE_10_LOAD_GAME` (`game_manager.cpp:2450`), so the loaded turn
        // has no `GameManager_ReportNewUnitsMessage` window.
        self.local_next_team(false);
    }

    /// Consumes [`max_core::universe::GameEvent::Turn`] notices until a team has to
    /// act (a human turn or a computer turn) or the match is over.
    ///
    /// The deterministic transitions are performed by the facade
    /// (`GameUniverse::end_local_turn` / `begin_local_round`); this layer only
    /// reacts to the notices: the hot-seat «Begin turn» window, the autosave, the
    /// HUD log, the camera focus, the turn timer and [`LocalPhase`].
    ///
    /// The two values the UI needs *before* the step (`previous_player_team`,
    /// `WinLoss_Status`) are peeked by the facade and carried in
    /// [`max_core::universe::TurnNotice`] — in C++ `GameLoop` evaluates
    /// `WinLoss_Status` before `GameManager_TeamTurnFinish`, and
    /// `GameManager_UpdateGui` compares `GameManager_PlayerTeam` before switching
    /// it to the new human team (`local.rs:790-804` before the move).
    ///
    /// The cursor is the dedicated [`App::turn_events`] position in the shared
    /// event buffer (owner decision 6): draining turn notices does not consume the
    /// combat sounds of the other cursor.
    fn local_next_team(&mut self, announce: bool) {
        if self.local.is_none() {
            return;
        }

        // Separate field borrows: the cursor and the facade are disjoint fields.
        let events = self.turn_events.drain(&mut self.universe);

        for event in events {
            let GameEvent::Turn(notice) = event else {
                // Stage A: the local match still reads its UI reports from the
                // state (`local_finish_round`); other stream events have no
                // application-side consumer here.
                continue;
            };

            match notice.event {
                TurnEvent::Human(team) => {
                    self.local_start_human_turn(team, notice.previous_player_team, announce);
                    return;
                }
                TurnEvent::Computer(team) => {
                    self.local_start_ai_turn(team);
                    return;
                }
                TurnEvent::Driver(team) => {
                    self.local_start_driver_turn(team);
                    return;
                }
                TurnEvent::RoundClosed => self.local_finish_round(),
                TurnEvent::GameOver => {
                    // `GameOver` is only reported by the closing step, so the
                    // pre-step status is the one C++ passes to the screen.
                    let status = notice
                        .status
                        .unwrap_or_else(|| self.state_ref().evaluate_status());
                    self.local_game_over(status);
                    return;
                }
            }
        }
    }

    /// Closes `team`'s turn through the facade and consumes the resulting notices.
    ///
    /// The whole transition — `06` (immediately), `enter_end_turn`, the team-turn
    /// machine and the next-turn entry — is one facade operation
    /// ([`max_core::universe::GameUniverse::end_local_turn`]); `next_team` is not
    /// called from the application any more (stage-A task §6 item 3).
    ///
    /// P4 profiling: `GameManager_TeamTurnFinish` runs inside the facade, so the
    /// `finish_turn` scope covers the whole facade transition. The peek that only
    /// the closing step is measured is exact: `upcoming_team()` does not change
    /// before the machine runs (the 06 apply does not move the round cursor).
    fn local_close_turn(&mut self, team: TeamId) {
        let closing = self.state_ref().upcoming_team().is_none();
        let turn_counter = self.state_ref().turn_counter();
        let _profile = closing.then(|| crate::profile::finish_turn_scope(turn_counter));

        // `GameManager_GuiSwitchTeam` (`game_manager.cpp:5220-5240`), called by
        // `GameManager_TeamTurnTurnBased` after the human turn (`:492`): the view is
        // stored per team, so a hot-seat player returns to the same place. A single
        // human never reads it back — the camera simply stays where the player left it,
        // exactly like C++ (a normal turn start does not call `UpdatePanelButtons`).
        if self
            .local
            .as_ref()
            .is_some_and(|local| local.human_teams.contains(&team))
        {
            let center = self.viewport.center();
            let selected = self.hud.selected;

            if let Some(local) = self.local.as_mut() {
                local.remember_camera(team, center);
                local.remember_selection(team, selected);
            }
        }

        // `GameManager_TurnTimerValue == 0` at the close: the turn limit is off
        // (`settings["timer"] == 0`) or the clock has run out. It is the one clock
        // fact the simulation reads (`GroundPath::Execute`, `groundpath.cpp:415-423`):
        // at a blocked route cell a unit re-routes while the clock runs and drops the
        // route once it is zero.
        let timer_zero = self
            .local
            .as_ref()
            .is_some_and(|local| local.setup.timer == 0 || local.timer_left <= 0.0);

        if timer_zero {
            self.universe.end_local_turn_timed_out(team);
        } else {
            self.universe.end_local_turn(team);
        }

        self.local_next_team(true);
    }

    /// Reports the production/research events of the team turn start —
    /// `GameManager_ReportNewUnitsMessage` (`game_manager.cpp:8103-8181`) and
    /// `ResearchMenu_NewTurn` (`ProgressBuildState`). Only the local player's
    /// events are reported, so the journal is not flooded with foreign factories.
    ///
    /// `announce` — the `GameManager_ProgressBuildState` step ran for this turn
    /// (it is skipped for `GAME_STATE_10_LOAD_GAME`); when it did, the original
    /// shows the «Begin turn N.» window over the map, even with no production.
    fn report_turn_start_events(&mut self, team: TeamId, announce: bool) {
        let player = self.state_ref().player_team();

        if team != player {
            // Foreign team's economy: drop the reports (C++ messages only for the
            // local player), the state has already advanced.
            let _ = self.universe.take_production_events();
            let _ = self.universe.take_research_events();
            return;
        }

        let production = self.universe.take_production_events();

        if announce {
            // `GameManager_ReportNewUnitsMessage`: the modeless `MESSAGE_BOX_INFO`
            // window at the top of the map area (`MessageManager_DrawMessage`).
            let message = new_units_message(self.state_ref().turn_counter(), &production);
            // `save_to_log = true` (`game_manager.cpp:8180`): the same text also
            // lands in the team message log.
            self.hud.push_log(message.replace('\n', " "));
            self.hud.set_hint(message);

            // The announcement is voiced only when a reported unit has a build time
            // above one turn (`flag`, `game_manager.cpp:8116-8118`): `V_M215..V_F217`
            // for a single unit (`:8158-8164`), `V_M206..V_F207` for several
            // (`:8166-8172`). Without such a unit the oracle stays silent.
            if let Some(voice) = turn_announcement_voice(self.state_ref(), player, &production) {
                self.play_sfx(voice);
            }
        }

        // The first shortage of the turn also goes to the top message window as a
        // `MESSAGE_BOX_WARNING` (white text on the red tint, `MESSAGE_BOX_WARNING`,
        // `message_manager.cpp:50-54`): it names exactly what is missing for the
        // disabled building/construction.
        let mut warning: Option<String> = None;

        for event in &production {
            let name = crate::buildmenu::unit_name(event.unit_type);

            let shortage = match event.kind {
                max_core::ProductionEventKind::Spawned => {
                    self.hud.push_log(format!("{name} ready"));
                    None
                }
                max_core::ProductionEventKind::BuildingDone => {
                    self.hud.push_log(format!("{name} built"));
                    None
                }
                max_core::ProductionEventKind::PausedNoMaterials
                | max_core::ProductionEventKind::PausedNoResources => {
                    self.hud
                        .push_log("Production paused: not enough raw materials");
                    Some("raw materials")
                }
                max_core::ProductionEventKind::PausedNoPower => {
                    self.hud.push_log("Production paused: not enough power");
                    Some("power")
                }
                max_core::ProductionEventKind::PausedNoFuel => {
                    self.hud.push_log("Production paused: not enough fuel");
                    Some("fuel")
                }
                max_core::ProductionEventKind::PausedNoWorkers => {
                    self.hud.push_log("Production paused: not enough workers");
                    Some("workers")
                }
                max_core::ProductionEventKind::PausedNoGold => {
                    self.hud.push_log("Production paused: not enough gold");
                    Some("gold")
                }
                max_core::ProductionEventKind::NoSpawnCell => {
                    self.hud
                        .push_log("Production: no free cell near the factory");
                    None
                }
                max_core::ProductionEventKind::RubbleCleared => {
                    self.hud.push_log("Rubble cleared");
                    None
                }
            };

            if let Some(missing) = shortage {
                // `ComposeIndustryMessage`/`DrawResourceMessage` wording
                // (`_(b441)` + `_(b215)`): what is missing and which building stopped.
                warning.get_or_insert_with(|| {
                    format!("Adjustments made:\nMore {missing} needed, {name} turned off.")
                });
            }
        }

        if let Some(warning) = warning {
            self.hud
                .set_hint_styled(warning, crate::panels::MessageBoxStyle::Warning);
        }

        for event in self.universe.take_research_events() {
            if event.team == player {
                self.hud.push_log(format!(
                    "Research complete: {:?} level {}",
                    event.topic, event.level
                ));
            }
        }
    }

    /// Human team turn start (`GameManager_UpdateGui`, `TEAM_TYPE_PLAYER`): the
    /// timer, the hot-seat «Begin turn» window, the per-team selection and
    /// camera restore, and the HUD log.
    fn local_start_human_turn(
        &mut self,
        team: TeamId,
        previous_player_team: TeamId,
        announce: bool,
    ) {
        let (setup_timer, hot_seat) = self
            .local
            .as_ref()
            .map(|local| (local.setup.timer, local.is_hot_seat()))
            .unwrap_or((0, false));
        let timer_left = if setup_timer == 0 {
            0.0
        } else {
            // C++: `ini_timer_setting == 0 && player is computer → 45`,
            // for a human 0 means "no timer".
            setup_timer as f32
        };

        // `GameManager_UpdateGui`: the «Begin turn» window is shown if
        // the human team changed (`GameManager_PlayerTeam != team`)
        // and there is more than one human (`GameManager_HumanPlayerCount`).
        let notice = (hot_seat && previous_player_team != team).then(|| TurnNotice::new(team));

        {
            let mut local = self.local.take().expect("local game");
            local.phase = LocalPhase::PlayerTurn;
            local.active_team = team;
            local.timer_left = timer_left;
            local.ai_ticks = 0;
            local.ai_window_ticks = 0;
            local.notice = notice;
            self.local = Some(local);
        }

        // `GameManager_GuiSwitchTeam` stores the selection per human team and
        // `GameManager_UpdatePanelButtons` restores it when that team plays again
        // (`game_manager.cpp:5225`, `:3752-3753`). A single human therefore keeps
        // the selected unit across the AI turn; a hot-seat player returns to
        // their own selection, never to the previous player's.
        if previous_player_team != team {
            self.hud.clear_interaction();

            let restored = self
                .local
                .as_ref()
                .and_then(|local| local.selection(team))
                .filter(|selected| {
                    self.state_ref()
                        .unit(*selected)
                        .is_some_and(|unit| unit.hits > 0)
                });

            if let Some(selected) = restored {
                self.select_unit(Some(selected));
            }

            // The power message (`ProductionManager::DrawResourceMessage`)
            // is re-established after the turn change: `clear_interaction`
            // removes `hint` together with the selection.
            if let Some(message) = self.state_ref().industry_message().map(str::to_owned) {
                self.hud
                    .set_hint_styled(message, crate::panels::MessageBoxStyle::Notice);
            }
            // The command popup belongs to the previous selection
            // (`GameManager_DeinitPopupButtons` on the turn change).
            self.close_unit_menu();
        }

        // A unit that did not survive the other teams' turns cannot stay
        // selected (the oracle's pointer would be null).
        if self
            .hud
            .selected
            .is_some_and(|selected| self.state_ref().unit(selected).is_none())
        {
            self.select_unit(None);
        }
        // The camera is **not** re-centred on a turn start. C++ calls
        // `GameManager_UpdatePanelButtons` only for `GAME_STATE_10_LOAD_GAME`
        // (`game_manager.cpp:2415-2419`) and, for a human team change, from
        // `GameManager_UpdateGuiControl` (`:2312`) — which restores the team's saved
        // `camera_position` (`:3750`). The previous port called `focus_player()` on
        // every human turn, so the view jumped to the mine at the start of each turn
        // (manual-run defect 1). In hot-seat the incoming player's stored view is
        // restored; a single human keeps the current camera untouched.
        if previous_player_team != team {
            if let Some(center) = self
                .local
                .as_ref()
                .and_then(|local| local.camera_position(team))
            {
                self.viewport.center_on_world(center.0, center.1);
            } else {
                // The first turn of this hot-seat human: C++ restores the team's
                // site-select `camera_position` (`game_manager.cpp:6721-6723`) — for
                // this port the same place is the team's own base
                // (`GameManager_GetFirstRelevantUnit`). Never the previous player's view.
                self.focus_team(team);
            }
        }

        if let Some(notice) = notice {
            self.hud.push_log(crate::hotseat::notice_log_line(&notice));
        } else {
            self.hud.push_log(if hot_seat {
                format!(
                    "Turn {}: {} moves",
                    self.state_ref().turn_counter(),
                    team_name(team)
                )
            } else {
                format!("Turn {}: your move", self.state_ref().turn_counter())
            });
        }

        self.report_turn_start_events(team, announce);
    }

    /// The AI turn window in seconds — `settings["endturn"]`, read live from the
    /// same source as the oracle.
    ///
    /// The oracle reads `ResourceManager_GetSettings()->GetNumericValue("endturn")`
    /// (`game_manager.cpp:894`, `:2470`); that object is the settings file the
    /// `Preferences`/`Options` dialogs edit, so here it is [`Preferences`]
    /// (default 45, `settings.cpp:118`). Two oracle floors apply:
    ///
    /// * real time (`Simultaneous Moves`/`Unknown`) — `GameManager_HandleTurnTimer`
    ///   (`game_manager.cpp:897-905`): at least 15 s while a computer team has not
    ///   finished its turn;
    /// * `Turn Based` — `GameManager_UpdateGui` for `TEAM_TYPE_COMPUTER`
    ///   (`game_manager.cpp:2470-2474`): at least 45 s.
    ///
    /// `None` — the setting is absent (`End Turn: None`, `endturn <= 0`): the
    /// caller must not invent a timer and keeps the oracle
    /// `end_turn_retry_counter` trigger instead (the documented fallback).
    ///
    /// [`Preferences`]: crate::preferences::Preferences
    fn local_endturn_seconds(&self) -> Option<u32> {
        let setting = self.preferences.endturn;

        if setting <= 0 {
            return None;
        }

        let floor = if self.state_ref().play_mode() == PlayMode::TurnBased {
            ENDTURN_TURN_BASED_MIN_SECONDS
        } else {
            ENDTURN_MIN_SECONDS
        };

        Some((setting as u32).max(floor))
    }

    /// Computer team turn start (`GameManager_UpdateGui`, `TEAM_TYPE_COMPUTER`):
    /// the core already ran `Ai_BeginTurn(team)`, the application starts the AI
    /// timer and the [`LocalPhase::AiTurn`].
    fn local_start_ai_turn(&mut self, team: TeamId) {
        // `settings["endturn"]` from the live Preferences (not the frozen
        // `LocalSetup` copy): `GameManager_UpdateGui`/`GameManager_HandleTurnTimer`
        // read the settings object on every turn change.
        let endturn = self.local_endturn_seconds();
        let mut local = self.local.take().expect("local game");
        local.phase = LocalPhase::AiTurn(team);
        local.active_team = team;
        local.ai_ticks = 0;
        // `GameManager_UpdateGui` for `TEAM_TYPE_COMPUTER`:
        // `ini_timer_setting = settings["endturn"]; if (< 45) = 45;` — the AI turn
        // timer starts from this value (the panel shows it with the same
        // `GameManager_DrawTurnTimer`), so it is visible also during the
        // computer turn (in QA — 00:45). In real time the window is the
        // `GameManager_HandleTurnTimer` value (min 15 s) and it is the one that
        // closes the turn; `None` (no setting) leaves the window at 0 and the
        // counter fallback closes the turn.
        local.ai_window_ticks = endturn
            .map(|seconds| seconds.saturating_mul(SIMULATION_HZ))
            .unwrap_or(0);
        local.timer_left = endturn.unwrap_or(0) as f32;
        self.local = Some(local);
        self.hud.push_log(format!(
            "Turn {}: {} (computer)",
            self.state_ref().turn_counter(),
            team_name(team)
        ));

        self.report_turn_start_events(team, true);
    }

    /// Driver team turn start (`TurnEvent::Driver`, `ai-plugin-design.md` §4.3).
    ///
    /// The slot is a computer slot led from outside: the phase, the timer window and
    /// the production reports are exactly the computer turn's, and the driver is told
    /// that its turn started ([`crate::drivers::begin_driver_turn`] →
    /// `DriverPhase::TurnStart`) — the one point where a turn-based driver begins to
    /// think.
    fn local_start_driver_turn(&mut self, team: TeamId) {
        self.local_start_ai_turn(team);
        crate::drivers::begin_driver_turn(self, team);

        let name = self
            .local
            .as_ref()
            .map(|local| local.display_name(team))
            .unwrap_or_else(|| team_name(team).to_string());
        self.hud.push_log(crate::drivers::turn_log_line(
            &self.driver_host,
            team,
            &name,
        ));
    }

    /// One frame of a driver-led turn (`ai-plugin-design.md` §4.1–4.5).
    ///
    /// The order of the steps is the human turn's: orders first (the driver's batch
    /// enters the same `hud.pending` queue a click fills, then `flush_orders`), then
    /// the simulation step, then the turn close through the ordinary local machine
    /// (`local_close_turn` → packet 06 + the team-turn machine).
    fn local_driver_clock(&mut self, team: TeamId, dt: f32) -> LocalUpdate {
        let mut update = LocalUpdate::default();

        let step = crate::drivers::poll_driver_turn(self, team);
        let _ = self.flush_orders();

        if step.builtin_for_turn || step.builtin_for_match {
            // The fallback ladder (§4.5): the port's own AI plays this turn.
            if step.builtin_for_match {
                self.universe
                    .set_slot_driver(team, max_core::game::SlotDriver::Builtin);
                self.driver_host.retire(team);
                self.hud.push_log(format!(
                    "{}: driver failed — built-in AI plays the rest of the match",
                    team_name(team)
                ));
                // The slot is the port's own AI from now on: an ordinary computer turn.
                self.universe.ai_begin_turn(team);
            } else {
                self.hud.push_log(format!(
                    "{}: driver failed — built-in AI plays this turn",
                    team_name(team)
                ));
                // `BuiltinForTurn`: `Ai_BeginTurn` for this turn **and** the permission
                // for `Ai_CheckEndTurn` to close it; the next turn is the driver's
                // again (`GameState::begin_builtin_fallback`, §4.5 item 2).
                self.universe.begin_builtin_fallback(team);
            }
        }

        let _report = self.tick();
        self.follow_selected_unit();
        self.update_visual_units(dt);
        update.ticked = true;

        if let Some(local) = self.local.as_mut() {
            local.ai_ticks += 1;
        }

        if step.close_turn {
            update.turn_closed = true;
            crate::drivers::end_driver_turn(self, team);

            if let Some(local) = self.local.as_mut() {
                local.phase = LocalPhase::Advancing;
            }

            // `GameManager_RefreshOrders` for the driver's turn: `06` immediately, then
            // the team-turn machine — the same facade entry the human's End Turn and
            // the AI turn close use.
            self.local_close_turn(team);

            update.ai_started = matches!(
                self.local.as_ref().map(|local| local.phase),
                Some(LocalPhase::AiTurn(_))
            );
        }

        update
    }

    /// `GameManager_TeamTurnFinish`, non-final branch: the production/research
    /// reports of the closed round, the next round entry, the autosave.
    ///
    /// The core already ran `finish_turn` (victory check, `finished_turn` reset,
    /// score graph, `turn_counter += 1`, production/research turns) and entered
    /// the next round; the caller continues with [`Self::local_next_team`].
    ///
    /// The production/research event queues are UI/QA reports (they are not part
    /// of the snapshot/CRC): taking them is the application's consumption of the
    /// core's report, not a simulation transition.
    fn local_finish_round(&mut self) {
        // Production/research events are reported at the **team turn start**
        // (`GameManager_ProgressBuildState` → `GameManager_ReportNewUnitsMessage`),
        // i.e. in `local_start_human_turn`/`local_start_ai_turn`: the new round's
        // first team has already run its economy by the time `RoundClosed` is
        // consumed here, so draining the buffers now would misattribute them.

        // `ProductionManager::DrawResourceMessage` (`production_manager.cpp:792-804`):
        // «Adjustments made: …» over the map (`MESSAGE_BOX_NOTICE`).
        // The message lives in the state until the end of the round and is re-established
        // on entering the human turn (the turn change clears `hint`).
        if let Some(message) = self.state_ref().industry_message().map(str::to_owned) {
            self.hud
                .set_hint_styled(message, crate::panels::MessageBoxStyle::Notice);
        }

        {
            let mut local = self.local.take().expect("local game");
            local.phase = LocalPhase::Advancing;
            self.local = Some(local);
        }

        self.hud
            .push_log(format!("Turn {} begins", self.state_ref().turn_counter()));
        // C++ `GameManager_UpdateGui(team, …, enable_autosave = true)` for the first
        // team of the round: autosave (slot 10) with `SETUP.auto_save` enabled.
        self.autosave();
    }

    /// `GameManager_TeamTurnFinish`, final branch: the round close reported the
    /// end of the match (`menu_check_end_game_conditions`); the screen data is
    /// assembled from the `WinLoss_Status` evaluated **before** the close.
    fn local_game_over(&mut self, status: WinLossStatus) {
        let player_team = self.state_ref().player_team();
        let is_winner = if status.team_status[player_team.0 as usize] == WinLossState::Generic {
            status.team_rank[player_team.0 as usize] == 1
        } else {
            status.team_status[player_team.0 as usize] == WinLossState::Won
        };
        // `finish_turn` does not advance the counter when the game is over.
        let turn_counter = self.state_ref().turn_counter();

        let mut local = self.local.take().expect("local game");
        local.phase = LocalPhase::Finished;
        local.notice = None;
        local.outcome = Some(LocalOutcome {
            victory: is_winner,
            team: player_team,
            status,
            turn_counter,
            player_name: local.display_name(player_team),
        });
        self.local = Some(local);
        self.hud.push_log(if is_winner {
            "Game over: you win"
        } else {
            "Game over: you lose"
        });
    }

    /// Human End Turn: packet `06` (`GameManager_RefreshOrders` →
    /// `Remote_SendNetPacket_06`) and the transition to the next team of the round.
    ///
    /// While the turn-transition window is open (`notice`), the turn is not closed: first
    /// the player confirms «Begin turn» (`DialogMenu::Run` in C++ loops).
    pub fn local_end_turn(&mut self) {
        let Some(local) = self.local.as_ref() else {
            return;
        };

        if local.phase != LocalPhase::PlayerTurn || local.notice.is_some() {
            return;
        }

        let team = local.active_team;

        self.hud.push_log(format!("{} ended turn", team_name(team)));

        if let Some(local) = self.local.as_mut() {
            local.phase = LocalPhase::Advancing;
        }

        // `GameManager_RefreshOrders`: the team's turn is over, the phase becomes
        // `GAME_STATE_9_END_TURN` and the machine advances. Both happen inside the
        // facade: `06` is applied immediately (not queued — the simultaneous mode
        // needs a synchronous `finished_turn`), then `enter_end_turn` + the turn
        // machine (stage-A task §6 item 2/3).
        self.local_close_turn(team);
    }

    /// Confirmation of the M-HS turn-transition window (`DialogMenu`: a click on `OK`,
    /// Enter or Esc). Returns `true` if the window was open.
    ///
    /// After closing, the real team turn begins: the timer
    /// (`GameManager_UpdateTurnTimer`) starts only now — exactly as in
    /// `GameManager_UpdateGui`, where the window is shown before `IsTurnTimerActive`.
    pub fn local_acknowledge_turn(&mut self) -> bool {
        let Some(local) = self.local.as_mut() else {
            return false;
        };

        if !local.dismiss_notice() {
            return false;
        }

        let team = local.active_team;
        self.hud
            .push_log(format!("{}: begin turn", team_name(team)));
        true
    }

    /// The turn-transition window, if it is open.
    pub fn local_notice(&self) -> Option<&TurnNotice> {
        self.local.as_ref().and_then(|local| local.notice())
    }

    /// Orders/selection are blocked (AI turn, transition, transition window).
    pub fn local_input_blocked(&self) -> bool {
        self.local
            .as_ref()
            .is_some_and(|local| local.input_blocked())
    }

    /// Pause/resume. Returns the new state (`true` — paused).
    pub fn local_toggle_pause(&mut self) -> bool {
        let Some(local) = self.local.as_mut() else {
            return false;
        };
        local.paused = !local.paused;
        let paused = local.paused;
        self.hud.push_log(if paused { "Paused" } else { "Resumed" });
        paused
    }

    /// One frame of the local match: the shared session step with the local clock.
    ///
    /// SDL/UI Stage C1: a local match runs the same `poll input → order → tick →
    /// render` skeleton as the lockstep driver ([`crate::session::session_step`]).
    /// The SDL screen owns the frame around this call (`run_ui` polls the window
    /// input before — menus and the session share one event queue — and draws
    /// after), so the step runs with the headless frame; the order stage is
    /// [`SessionLocal::session_orders`] and the clock is [`Self::local_clock`].
    /// The return value is the local-match report of the clock.
    pub fn local_update(&mut self, dt: f32) -> LocalUpdate {
        match crate::session::session_step(self, dt, &mut crate::session::HeadlessFrame) {
            crate::session::StepOutcome::Continue(update) => update,
            // A headless frame never asks to leave; kept exhaustive for the step.
            crate::session::StepOutcome::Leave => LocalUpdate::default(),
        }
    }

    /// The clock of a local session — phase 3 of the shared session step.
    ///
    /// `dt` — seconds since the last frame (the turn timer and the visible unit movement).
    /// Simulation determinism does not depend on `dt`: ticks go one per frame,
    /// as in `GameManager_ProcessTick`.
    ///
    /// While the turn-transition window is open (M-HS), the simulation does not tick (in C++
    /// the loop sits in `DialogMenu::Run()`), but the visual route of the already moved units
    /// finishes — otherwise movement would break on the turn change.
    fn local_clock(&mut self, dt: f32) -> LocalUpdate {
        let mut update = LocalUpdate::default();

        let Some(local) = self.local.as_ref() else {
            return update;
        };
        // `OptionsMenu::Run` in C++ blocks the game loop: while the `Preferences`
        // dialog is open, the simulation and the turn timer are stopped.
        if self.preferences_dialog.is_some() {
            return update;
        }
        let paused = local.paused;
        let phase = local.phase;
        let notice_open = local.notice.is_some();

        if paused {
            return update;
        }
        if phase == LocalPhase::Finished || notice_open {
            self.update_visual_units(dt);
            return update;
        }
        // P4: frame time of the local match (`MAX_TICK_PROFILE=1`). `dt` does not
        // affect the simulation — still one tick per frame.
        let _profile = crate::profile::local_update_scope();

        // Edge camera scrolling (`Preferences`: `click_scroll`/`quick_scroll`)
        // goes in the same frame as the game: `GameManager_ProcessInput` →
        // `GameManager_ScrollMainMapView`.
        self.update_scroll(dt);

        match phase {
            LocalPhase::PlayerTurn => {
                // One simulation step through the single application clock
                // (`App::tick`): the facade tick, the combat sounds of this tick
                // (`UnitInfo::PrepareFire`/`StartExplosion`) and the
                // `AutoSelectNext` hook are shared with the network loop (SDL/UI
                // Stage B, B3 — no inline duplicate of the tick sequence).
                let _report = self.tick();
                self.follow_selected_unit();
                self.update_visual_units(dt);
                update.ticked = true;

                let timer = self
                    .local
                    .as_ref()
                    .map(|local| local.setup.timer)
                    .unwrap_or(0);
                if timer > 0 {
                    let mut expired = false;
                    if let Some(local) = self.local.as_mut() {
                        local.timer_left -= dt.max(0.0);
                        expired = local.timer_left <= 0.0;
                    }
                    if expired {
                        self.hud.push_log("Turn timer expired");
                        self.local_end_turn();
                        update.turn_closed = true;
                    }
                }
            }
            LocalPhase::AiTurn(team) => {
                // M-AI (F1): a slot led by an external driver has its own frame —
                // orders from the driver, then the same tick and turn close.
                if self.driver_host.has_driver(team) {
                    return self.local_driver_clock(team, dt);
                }

                // The same `App::tick` clock as the human turn (B3).
                let _report = self.tick();
                self.follow_selected_unit();
                self.update_visual_units(dt);
                update.ticked = true;

                let timed_out = {
                    let local = self.local.as_ref().expect("local game");
                    local.ai_ticks + 1 >= LOCAL_AI_TICK_LIMIT
                };

                // The end-of-turn rule, 1:1 with the oracle:
                //
                // * Turn Based — the AI closes its own turn:
                //   `AiPlayer::CheckEndTurn` ticks `end_turn_retry_counter`
                //   (`GameState::tick` → `ai_check_end_turn`) and at `> 120`
                //   `GameManager_RefreshOrders` sets `finished_turn`
                //   (`aiplayer.cpp:2838-2848`). The timer (`max(endturn, 45)`) is
                //   displayed but never expires first: 121 ticks ≈ 2 s at the
                //   60 Hz step, far below 45 s.
                // * real time (`Simultaneous Moves`/`Unknown`) — the same
                //   `CheckEndTurn` does **not** close the turn: `RefreshOrders`
                //   runs only for `PLAY_MODE_TURN_BASED`, `GAME_STATE_9_END_TURN`
                //   or the demo (`aiplayer.cpp:2843-2848`), so the AI acts until
                //   the `settings["endturn"]` timer expires
                //   (`GameManager_HandleTurnTimer`, `game_manager.cpp:893-916`;
                //   min 15 s, default 45 s).
                // * no setting (`End Turn: None`, `endturn <= 0`) — the counter
                //   stays the **fallback** trigger in both modes.
                let play_mode = self.state_ref().play_mode();
                // The window was frozen at the turn start (`ai_window_ticks`), the
                // moment the oracle reads `settings["endturn"]`; `0` — no setting.
                let (ticks_done, window_ticks) = {
                    let local = self.local.as_ref().expect("local game");
                    (local.ai_ticks, local.ai_window_ticks)
                };
                let timer_armed = window_ticks > 0;
                // One `local_update` call is one simulation step (`dt = 1/60` in
                // the window, one step per QA frame): the window is measured in
                // ticks so that both clocks agree — `seconds × 60` ticks.
                let timer_expired = timer_armed && ticks_done + 1 >= window_ticks;

                let counter_finished = self
                    .state_ref()
                    .ai()
                    .players
                    .get(team.0 as usize)
                    .map(|player| player.end_turn_retry_counter > 120)
                    .unwrap_or(true)
                    || self.state_ref().teams()[team.0 as usize].finished_turn;

                let finished = if play_mode == PlayMode::TurnBased || !timer_armed {
                    // Turn Based: the oracle trigger; no setting: the fallback.
                    counter_finished
                } else {
                    // Real time with the setting: the timer is the only trigger.
                    timer_expired
                };

                if let Some(local) = self.local.as_mut() {
                    local.ai_ticks += 1;
                    // `GameManager_SyncTurnTimer` (`game_manager.cpp:5033-5063`):
                    // `GameManager_TurnTimerValue` decreases by whole seconds. The
                    // panel value is derived from the frozen tick budget, so the
                    // QA driver (one tick per frame, `dt = 0`) and the fixed-step
                    // window show the same clock.
                    local.timer_left = if timer_armed {
                        window_ticks.saturating_sub(local.ai_ticks) as f32 / SIMULATION_HZ as f32
                    } else {
                        0.0
                    };
                }

                if finished && timer_armed && play_mode != PlayMode::TurnBased {
                    tracing::debug!(
                        "AI turn closed by the endturn timer: team={team:?} ticks={} window={}",
                        ticks_done + 1,
                        window_ticks,
                    );
                }

                if timed_out {
                    self.hud.push_log(format!(
                        "{}: force end turn ({} ticks)",
                        team_name(team),
                        LOCAL_AI_TICK_LIMIT
                    ));
                    // Diagnostics of a "hung" turn: `orders_pending`/
                    // `tasks_pending` explain why `Ai_CheckEndTurn` was not
                    // called (a projectile/explosion in `Destroy`, a moving unit).
                    tracing::warn!(
                        "AI turn timeout: team={team:?} orders_pending={} \
                         tasks_pending={} counter={} finished_turn={}",
                        self.state_ref().orders_pending(),
                        self.state_ref().ai().players[team.0 as usize].tasks_pending,
                        self.state_ref().ai().players[team.0 as usize].end_turn_retry_counter,
                        self.state_ref().teams()[team.0 as usize].finished_turn,
                    );
                }

                if finished || timed_out {
                    update.turn_closed = true;

                    if let Some(local) = self.local.as_mut() {
                        local.phase = LocalPhase::Advancing;
                    }

                    // `GameManager_RefreshOrders` for the AI turn: `06` immediately,
                    // `GAME_STATE_9_END_TURN` and the machine — all inside the
                    // facade (same path as the human End Turn, stage-A task §6 item 3).
                    self.local_close_turn(team);

                    let started_ai = matches!(
                        self.local.as_ref().map(|local| local.phase),
                        Some(LocalPhase::AiTurn(_))
                    );
                    update.ai_started = started_ai;
                }
            }
            LocalPhase::Advancing => {
                // The turn close (`max_core::ClosingTurn`): while the closing team's
                // units still walk, the simulation keeps ticking — the oracle's
                // `while (Access_AreTaskEventsPending()) GameManager_ProgressTurn();`
                // (`game_manager.cpp:488-490`). The movement budget already paces the
                // route in every phase (4-5 pixels per pass), so the walk is drawn
                // pixel by pixel and the team-turn machine advances the turn on the
                // tick the walk ends.
                if self.universe.turn_close_pending() {
                    let _report = self.tick();
                    update.ticked = true;
                }
                // The visual route also runs in the transition phase between
                // teams, until the turn-transition window opens.
                self.update_visual_units(dt);
                // A pure consumer in stage A: the machine has already run inside
                // the facade, so this only applies notices that are still unread.
                self.local_next_team(true);
                update.ai_started = matches!(
                    self.local.as_ref().map(|local| local.phase),
                    Some(LocalPhase::AiTurn(_))
                );
            }
            LocalPhase::Finished => {}
        }

        update.finished = self
            .local
            .as_ref()
            .is_some_and(|local| local.phase == LocalPhase::Finished);
        update
    }
}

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

/// Local match save container: settings + phase + state snapshot.
///
/// # Why not V70
///
/// V70 **is readable** (`max_core::save::SaveFile::parse` → `GameState::from_save`,
/// including in a local match — [`App::start_local_game_from_save`]), but
/// there is no `GameState → SaveFile` write in the port: V70 stores an object tree
/// (`SaveUnit` + `HeatMap` + `AiPlayerState` + hashes) that `GameState`
/// does not have in that form. The `MXLS` container stores `GameState::snapshot_bytes()`
/// (the canonical digest of the whole simulation) and the match metadata; it checks
/// the save integrity (snapshot CRC), but restoring the simulation from it
/// requires a state deserializer — an open item (`max-brh-docs/plan-modes.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalSave {
    /// Match settings.
    pub setup: LocalSetup,
    /// Phase.
    pub phase: LocalPhase,
    /// Active team.
    pub active_team: TeamId,
    /// Remaining timer in milliseconds.
    pub timer_left_ms: u32,
    /// Pause.
    pub paused: bool,
    /// Round cursor of the deterministic turn machine
    /// (`GameState::round_team`). Kept in the container byte layout for
    /// compatibility; the simulation value lives in `max_core`.
    pub round_team: u8,
    /// Ticks in the current AI turn.
    pub ai_ticks: u32,
    /// The match is over.
    pub finished: bool,
    /// Human victory.
    pub victory: bool,
    /// Turn number.
    pub turn_counter: i32,
    /// State snapshot (`GameState::snapshot_bytes`).
    pub snapshot: Vec<u8>,
    /// Snapshot CRC16 (`max_core::crc::crc16`).
    pub snapshot_crc: u16,
    /// Team names from Preferences (`LocalGame::team_names`).
    pub team_names: [Option<String>; LOCAL_TEAM_COUNT],
}

impl LocalSave {
    /// Assembles the container from the current application state.
    pub fn capture(app: &App) -> Option<Self> {
        let local = app.local()?;
        let snapshot = app.state_ref().snapshot_bytes();
        let snapshot_crc = max_core::crc::crc16(&snapshot);

        Some(Self {
            setup: local.setup.clone(),
            phase: local.phase,
            active_team: local.active_team,
            timer_left_ms: (local.timer_left.max(0.0) * 1000.0) as u32,
            paused: local.paused,
            round_team: app.state_ref().round_team().min(u8::MAX as usize) as u8,
            ai_ticks: local.ai_ticks,
            finished: local.finished(),
            victory: local.victory(),
            turn_counter: app.state_ref().turn_counter(),
            snapshot,
            snapshot_crc,
            team_names: local.team_names.clone(),
        })
    }

    /// Serializes the container into bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(64 + self.snapshot.len());

        out.extend_from_slice(&LOCAL_SAVE_MAGIC);
        out.extend_from_slice(&LOCAL_SAVE_VERSION.to_le_bytes());

        // setup
        put_string(&mut out, &self.setup.player_name);
        out.extend_from_slice(&(self.setup.world as i32).to_le_bytes());
        out.push(self.setup.opponent);
        out.extend_from_slice(&self.setup.timer.to_le_bytes());
        out.extend_from_slice(&self.setup.endturn.to_le_bytes());
        out.push(self.setup.play_mode as u8);
        out.extend_from_slice(&self.setup.start_gold.to_le_bytes());
        out.extend_from_slice(&[
            self.setup.raw,
            self.setup.fuel,
            self.setup.gold,
            self.setup.derelicts,
        ]);
        out.push(self.setup.victory_type as u8);
        out.extend_from_slice(&self.setup.victory_limit.to_le_bytes());
        out.extend(self.setup.team_types.iter().map(|kind| *kind as u8));
        out.extend(self.setup.team_clans.iter().map(|clan| *clan as u8));
        out.push(u8::from(self.setup.hot_seat));
        out.extend_from_slice(&self.setup.seed.to_le_bytes());
        // v4: team names (`LocalGame::team_names`).
        for name in &self.team_names {
            match name {
                Some(name) => {
                    out.push(1);
                    put_string(&mut out, name);
                }
                None => out.push(0),
            }
        }

        // phase
        match self.phase {
            LocalPhase::PlayerTurn => out.push(0),
            LocalPhase::AiTurn(team) => {
                out.push(1);
                out.push(team.0);
            }
            LocalPhase::Advancing => out.push(2),
            LocalPhase::Finished => out.push(3),
        }
        out.push(self.active_team.0);
        out.extend_from_slice(&self.timer_left_ms.to_le_bytes());
        out.push(u8::from(self.paused));
        out.push(self.round_team);
        out.extend_from_slice(&self.ai_ticks.to_le_bytes());
        out.push(u8::from(self.finished));
        out.push(u8::from(self.victory));
        out.extend_from_slice(&self.turn_counter.to_le_bytes());

        out.extend_from_slice(&self.snapshot_crc.to_le_bytes());
        out.extend_from_slice(&(self.snapshot.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.snapshot);

        out
    }

    /// Parses the container and checks the snapshot CRC.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut reader = SaveReader::new(bytes);

        let magic = reader.bytes(4)?;
        if magic != LOCAL_SAVE_MAGIC {
            return Err("not a local session save (bad magic)".to_string());
        }
        let version = reader.u16()?;
        if version < 2 || version > LOCAL_SAVE_VERSION {
            return Err(format!("unsupported local save version {version}"));
        }

        let player_name = reader.string()?;
        let world = i64::from(reader.i32()?);
        let opponent = reader.u8()?;
        let timer = reader.u32()?;
        let endturn = reader.u32()?;
        let play_mode_raw = reader.u8()?;
        let play_mode = max_core::enums::PlayMode::try_from(play_mode_raw)
            .unwrap_or(max_core::enums::PlayMode::TurnBased);
        let start_gold = reader.u32()?;
        let raw = reader.u8()?;
        let fuel = reader.u8()?;
        let gold = reader.u8()?;
        let derelicts = reader.u8()?;
        let victory_type_raw = reader.u8()?;
        let victory_type = max_core::enums::VictoryType::try_from(victory_type_raw)
            .unwrap_or(max_core::enums::VictoryType::Duration);
        let victory_limit = reader.i32()?;
        let mut team_types = [TeamKind::None; LOCAL_TEAM_COUNT];
        for slot in team_types.iter_mut() {
            *slot = match reader.u8()? {
                0 => TeamKind::None,
                1 => TeamKind::Player,
                2 => TeamKind::Computer,
                3 => TeamKind::Remote,
                _ => TeamKind::Eliminated,
            };
        }
        let mut team_clans = [max_core::enums::TeamClan::Random; LOCAL_TEAM_COUNT];
        if version >= 3 {
            for slot in team_clans.iter_mut() {
                *slot = max_core::enums::TeamClan::try_from(reader.u8()?)
                    .unwrap_or(max_core::enums::TeamClan::Random);
            }
        }
        let hot_seat = reader.u8()? != 0;
        let seed = reader.u32()?;
        let mut team_names: [Option<String>; LOCAL_TEAM_COUNT] = std::array::from_fn(|_| None);
        if version >= 4 {
            for slot in team_names.iter_mut() {
                if reader.u8()? != 0 {
                    *slot = Some(reader.string()?);
                }
            }
        }

        let phase = match reader.u8()? {
            0 => LocalPhase::PlayerTurn,
            1 => LocalPhase::AiTurn(TeamId(reader.u8()?)),
            2 => LocalPhase::Advancing,
            _ => LocalPhase::Finished,
        };
        let active_team = TeamId(reader.u8()?);
        let timer_left_ms = reader.u32()?;
        let paused = reader.u8()? != 0;
        let round_team = reader.u8()?;
        let ai_ticks = reader.u32()?;
        let finished = reader.u8()? != 0;
        let victory = reader.u8()? != 0;
        let turn_counter = reader.i32()?;

        let snapshot_crc = reader.u16()?;
        let snapshot_len = reader.u32()? as usize;
        let snapshot = reader.bytes(snapshot_len)?.to_vec();

        if max_core::crc::crc16(&snapshot) != snapshot_crc {
            return Err("local save is corrupt (snapshot CRC mismatch)".to_string());
        }

        Ok(Self {
            setup: LocalSetup {
                player_name,
                world,
                opponent,
                timer,
                endturn,
                play_mode,
                start_gold,
                raw,
                fuel,
                gold,
                derelicts,
                victory_type,
                victory_limit,
                team_types,
                team_clans,
                // M-AI (F1): the `MXLS` container predates the driver assignment and
                // is not changed by it — a loaded local match starts with the
                // built-in AI for every computer slot (`ai-plugin-design.md` §6.3).
                team_drivers: std::array::from_fn(|_| None),
                hot_seat,
                seed,
                start_positions: [None; LOCAL_TEAM_COUNT],
                team_loadouts: std::array::from_fn(|_| None),
                team_gold: [None; LOCAL_TEAM_COUNT],
                team_upgrades: std::array::from_fn(|_| None),
                team_gold_spent: [None; LOCAL_TEAM_COUNT],
            },
            phase,
            active_team,
            timer_left_ms,
            paused,
            round_team,
            ai_ticks,
            finished,
            victory,
            turn_counter,
            snapshot,
            snapshot_crc,
            team_names,
        })
    }

    /// Remaining timer in seconds.
    pub fn timer_left(&self) -> f32 {
        self.timer_left_ms as f32 / 1000.0
    }
}

fn put_string(out: &mut Vec<u8>, value: &str) {
    let bytes = value.as_bytes();
    out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(bytes);
}

/// Minimal little-endian container reader.
struct SaveReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> SaveReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn bytes(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self.pos + count;
        if end > self.data.len() {
            return Err("local save is truncated".to_string());
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.bytes(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, String> {
        let bytes = self.bytes(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes = self.bytes(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn i32(&mut self) -> Result<i32, String> {
        Ok(self.u32()? as i32)
    }

    fn string(&mut self) -> Result<String, String> {
        let len = usize::from(self.u16()?);
        let bytes = self.bytes(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| "local save has non-UTF-8 name".to_string())
    }
}

/// Save-header file type of a mission category — the inverse of
/// [`MissionCategory::from_file_type`] (`SaveLoad_TranslateSaveFileCategory`,
/// `saveload.cpp:1609-1664`).
///
/// `Debug`/`Text` have no mission category of their own (both load as `Custom`),
/// so the function is defined only on the categories that can appear in
/// `GameState`. `SaveLoad_Save` writes the category itself (`saveload.cpp:391-396`);
/// for V70 that byte is the file type of the original save.
fn file_type_for_mission(category: MissionCategory) -> max_core::enums::FileType {
    use max_core::enums::FileType;

    match category {
        MissionCategory::Custom => FileType::Custom,
        MissionCategory::Training => FileType::Tutorial,
        MissionCategory::Campaign => FileType::Campaign,
        MissionCategory::HotSeat => FileType::HotSeat,
        MissionCategory::Multiplayer => FileType::Multiplayer,
        MissionCategory::Demo => FileType::Demo,
        MissionCategory::Scenario => FileType::Scenario,
        MissionCategory::MultiPlayerScenario => FileType::MultiScenario,
    }
}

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

        // Playing teams — from the save; the save's `player_team` — human.
        let mut team_types = [TeamKind::None; LOCAL_TEAM_COUNT];
        for (index, slot) in team_types.iter_mut().enumerate() {
            *slot = match saved_team_types[index] {
                TeamKind::None | TeamKind::Eliminated => TeamKind::None,
                TeamKind::Player => TeamKind::Player,
                _ => TeamKind::Computer,
            };
        }

        let saved_player_team = self.state_ref().player_team();
        if !team_types.contains(&TeamKind::Player) {
            let player = setup.human_team().unwrap_or(saved_player_team);
            team_types[player.0 as usize] = TeamKind::Player;
            self.universe.set_player_team(player);
        }

        // The mission category of the loaded file (`SaveLoad_TranslateSaveFileCategory`,
        // `saveload.cpp:1609-1664`) — read before the facade is mutably borrowed below.
        let saved_category = self.state_ref().mission_category();

        let universe = &mut self.universe;
        universe.set_network_game(false);
        universe.set_play_mode(play_mode);
        universe.set_victory_type(setup.victory_type);
        universe.set_victory_limit(setup.victory_limit);
        for (index, kind) in team_types.iter().enumerate() {
            if *kind == TeamKind::Computer {
                if let Some(info) = universe.team_mut(TeamId(index as u8)) {
                    info.team_type = TeamKind::Computer;
                }
            }
        }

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
///   save/load are unavailable (packet 16 is not ported).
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
    fn session_tick(&mut self, _dt: f32) -> LocalUpdate {
        let _ = self.tick();

        LocalUpdate::default()
    }
}
