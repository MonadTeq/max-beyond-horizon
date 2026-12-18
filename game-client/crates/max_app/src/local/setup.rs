//! Local game setup: player slots, teams and the starting world.
//!
//! Split from `local` under HR-2.2; behaviour-neutral.

use super::*;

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
/// turn-based (see `docs/architecture/client/plan-modes.md`).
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
    /// (`docs/architecture/ai-plugin-design.md` §6.3).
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
    ///
    /// At match start `Random` is resolved to a concrete `1..=8` clan and the
    /// running match keeps the resolved settings in `LocalGame::setup`.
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
    /// QA-only: allow a match with **no human slots** (an all-AI observation match).
    ///
    /// The Players screen never sets this flag; the QA driver sets it with `ai_only on`
    /// after placing `Computer` slots. Every participating slot must then be a
    /// computer slot with an external driver. It is match configuration, not part of
    /// the snapshot/CRC or the V70 save.
    pub qa_all_ai: bool,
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
            qa_all_ai: false,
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

    /// The fixed AI driver policy: every `Computer` slot is `plugin.bt-tree`, and every
    /// other slot carries no driver (owner decision 2026-12-14,
    /// `docs/analysis/bt-tree-difficulty-strategy-oracle.md` §3).
    ///
    /// The builtin no-driver state stays the engine fallback (`SlotDriver::Builtin`)
    /// when a driver is refused or fails, but the setup paths no longer offer it as a
    /// choice.
    pub fn assign_bt_tree_drivers(&mut self) {
        let team_types = self.team_types;

        for (index, kind) in team_types.iter().enumerate() {
            let driver = match kind {
                TeamKind::Computer => Some(max_drivers::DriverId::new(max_drivers::BT_DRIVER_ID)),
                _ => None,
            };

            self.set_team_driver(TeamId(index as u8), driver);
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
            // QA all-AI match (`ai_only on`): every playing slot is a computer slot
            // with an external driver. The UI never offers this setup.
            let all_computers = self.playing_teams().iter().all(|team| {
                self.team_types
                    .get(usize::from(team.0))
                    .is_some_and(|kind| *kind == TeamKind::Computer)
            });

            if self.qa_all_ai && all_computers {
                return Ok(());
            }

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

        if !self.team_types.contains(&TeamKind::Computer) {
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
            // Without this flag an empty `human_teams` falls back to the legacy
            // `player_team` typing, which would make RED a human slot.
            no_humans: self.qa_all_ai,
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
