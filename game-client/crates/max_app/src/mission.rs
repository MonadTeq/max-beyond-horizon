//! Headless mission start: mission registry → descriptor → V70 mission file →
//! local match.
//!
//! Stage 1 of the campaign plan (`docs/development/campaign-missions.md`,
//! M4). Oracle: `menu.cpp:2052-2098` — `LoadMission(category, game_file_number - 1)`,
//! `SetNumericValue("game_file_number", …)` and `GameManager_GameLoop(GAME_STATE_10_LOAD_GAME)`;
//! `game_manager.cpp:1929-1961` — the load branch: `mission->GetCategory()`,
//! `mission->GetMission()`, `SaveLoad_Load(filepath, mission_category, …)`, then the
//! turn loop starts (`GAME_STATE_11_TURN_ACTIVE` → `GAME_STATE_8_IN_GAME`).
//!
//! The stage is UI-free. The caller passes the [`MissionRegistry`], the category and
//! the **0-based** mission index (the position inside the category — the same value
//! the C++ `GameSetupMenu` passes as `game_file_number - 1`). No `CargoMenu` /
//! `SelectSite` screen is opened: the mission comes up turn-active through the
//! facade install path (`App::load_save_bytes` → `App::adopt_universe`, stage C3),
//! and nothing outside the install API writes `App.universe`.
//!
//! The mission identity (`mission_category`, `mission_index`) is taken from the V70
//! header by the loader (`saveload.cpp:772`, `1609-1664`; `GameState::load_state`,
//! `game.rs:562-564`) — exactly like the C++ save reconstruction
//! (`SaveLoad_GetSaveFileInfo` → `SaveLoad_TranslateMissionIndexToHashKey`,
//! `saveload.cpp:196`). The registry only selects the file. A header that disagrees
//! with the descriptor is reported as a warning (content damage, like the optional
//! hash check of `mission.cpp:263`) and never zeroes `mission_index`.
//!
//! The story screens of the campaign plan's stage 3 (`menu.cpp:766`,
//! intro/victory/defeat) live in [`crate::story`] (stage 3b): this module only
//! starts the mission, the drivers decide when the story screen comes before the
//! session screen. Campaign **progression** (`last_campaign`/`game_file_number`,
//! stage 3a) starts here — the start records the chosen mission and the registry
//! count (`crate::campaign`), the victory wrap-up advances them.

use std::path::PathBuf;
use std::sync::Arc;

use max_assets::{MissionDescriptor, MissionRegistry};
use max_core::universe::Dispatcher;
use max_core::victory::MissionCategory;

use crate::local::LocalSetup;
use crate::App;

/// Human-readable goal of the current mission — `Mission::GetTitle` +
/// `Mission::GetDescription` (`mission.cpp:433-434`).
///
/// The left panel shows the GOAL button for a single-player mission whose
/// description is not empty, and the click opens a modal with
/// `"{title}\n\n{description}"` (`game_manager.cpp:3898-3916`). Presentation only:
/// the goal never enters `snapshot_bytes`/CRC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionGoal {
    title: String,
    description: String,
}

impl MissionGoal {
    /// Goal of a decoded mission descriptor.
    pub(crate) fn from_descriptor(descriptor: &MissionDescriptor) -> Self {
        Self {
            title: descriptor.title_text().to_owned(),
            description: descriptor.description_text().to_owned(),
        }
    }

    /// `Mission::GetTitle`.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// `Mission::GetDescription`.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// `std::format("{}\n\n{}", title, description)` — the GOAL modal text.
    pub fn text(&self) -> String {
        format!("{}\n\n{}", self.title, self.description)
    }
}

/// What [`App::start_mission_from_registry`] started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionStart {
    /// Resource tag of the descriptor (`SC_C0001`).
    pub tag: String,
    /// Localized title (`en-US`) — the briefing caption of the plan's stage 2.
    pub title: String,
    /// Mission category of the descriptor (the registry bucket). `GameState` keeps
    /// the save header's category; for shipped missions the two are the same, and a
    /// disagreement is only warned about.
    pub category: MissionCategory,
    /// 1-based `mission_index` of the save header — the value `mission_win_loss`
    /// evaluates (`game.rs:562`, `victory.rs:1444`).
    pub mission_index: u16,
    /// Mission file that was loaded.
    pub path: PathBuf,
}

/// A mission choice from the `GameSetupMenu` — the start DTO of the menu layer.
///
/// The menu only collects the choice ([`MissionCategory`] + the 0-based index inside
/// it); the start itself is [`App::start_mission_from_registry`], so the UI never
/// mutates the match (owner condition 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionStartRequest {
    /// Mission category of the list.
    pub category: MissionCategory,
    /// 0-based mission index inside the category (`game_file_number - 1`).
    pub index: usize,
    /// `GameSetupMenu::SetSinglePlayerMode` — the mode the list was opened in
    /// (`menu.cpp:1966`): `true` for `Custom Scenarios` (one human against the
    /// computers), `false` for `Hot Seat Scenarios` (players against players and,
    /// optionally, computers).
    pub single_player: bool,
    /// Setup collected by the scenario screens (`menu_options_menu_loop` +
    /// `menu_choose_player_menu_loop`, `menu.cpp:2061-2087`); `None` — the
    /// category default of the caller ([`App::scenario_setup`]).
    pub setup: Option<Box<LocalSetup>>,
}

impl MissionStartRequest {
    /// The setup to start with: the scenario screens' choice when they ran, else
    /// the mode default of [`App::scenario_setup`] with `player_name` as the
    /// human's name (`menu.cpp:1944`).
    pub fn setup_for(&self, player_name: &str) -> LocalSetup {
        match &self.setup {
            Some(setup) => setup.as_ref().clone(),
            None => LocalSetup {
                player_name: player_name.to_string(),
                ..App::scenario_setup(self.single_player)
            },
        }
    }

    /// [`Self::setup_for`] with the default player name (tests/headless callers).
    pub fn setup_or_default(&self) -> LocalSetup {
        self.setup_for("Player")
    }
}

impl App {
    /// The default setup of a scenario start (`menu_choose_player_menu_loop`,
    /// `menu.cpp:1880-1889`): a single game starts one human (RED) against one
    /// computer (GREEN); a hot-seat scenario starts two humans (RED and GREEN).
    /// BLUE/GRAY are empty in both cases.
    ///
    /// The setup is the mode selector of a `MultiPlayerScenario` load: the V70
    /// loader takes the team types from the menu, not from the file
    /// (`saveload.cpp:977-984`).
    pub fn scenario_setup(single_player: bool) -> LocalSetup {
        let mut setup = LocalSetup::default();

        if !single_player {
            setup.hot_seat = true;
            setup.team_types = crate::setup::hot_seat_default_teams();
        }

        // A direct mission start goes through the same policy as the setup screen:
        // every `Computer` slot is led by `bt-tree`.
        setup.assign_bt_tree_drivers();

        setup
    }

    /// Starts a mission by category and registry index — C++ `LoadMission` followed
    /// by `GAME_STATE_10_LOAD_GAME` (`menu.cpp:2052-2098`).
    ///
    /// `index` is 0-based and is the position inside [`MissionRegistry::missions`];
    /// the C++ menu passes the same value as `game_file_number - 1`. Headless: no
    /// menu is opened and the match starts turn-active.
    ///
    /// # Errors
    ///
    /// There is no mission at `index`; the descriptor has no mission file
    /// (`Custom`/`Hot-seat`/`Multiplayer`, `mission.cpp:272-291`); the file cannot be
    /// read; the file is not a V70 save.
    pub fn start_mission_from_registry(
        &mut self,
        registry: &MissionRegistry,
        category: MissionCategory,
        index: usize,
        setup: &LocalSetup,
    ) -> Result<MissionStart, String> {
        let missions = registry.missions(category);
        let descriptor = missions.get(index).ok_or_else(|| {
            format!(
                "no {category:?} mission at index {index}: the registry has {}",
                missions.len()
            )
        })?;
        let start = self.start_mission_from_descriptor(descriptor, setup)?;

        // `mission_index` is 1-based in the header (`saveload.cpp:772`), while the
        // registry index is the 0-based `game_file_number - 1`; for the shipped
        // missions they match. The header value wins (it is what C++ reconstructs
        // the mission from), so a disagreement is only a warning.
        let expected = u16::try_from(index + 1).unwrap_or(u16::MAX);

        if start.mission_index != expected {
            tracing::warn!(
                "{}: registry index {index} expects mission_index {expected}, the save \
                 header has {}; the win/loss rules use the header",
                descriptor.tag,
                start.mission_index
            );
        }

        // Campaign progression bookkeeping (`menu.cpp:2058`): the chosen mission
        // becomes the persistent `game_file_number`, and the category's mission count
        // lets the victory wrap-up find the end of the list (`menu.cpp:518-545`).
        // The registry position — not the V70 header value — is the mission the C++
        // `MissionManager` keeps loaded (`LoadMission(category, game_file_number - 1)`).
        self.campaign_mission_count = Some(registry.missions(MissionCategory::Campaign).len());
        self.campaign_mission_index = (category == MissionCategory::Campaign).then_some(index);
        self.preferences.game_file_number = i32::try_from(index + 1).unwrap_or(i32::MAX);

        Ok(start)
    }

    /// Starts the mission of an already resolved descriptor.
    ///
    /// Reads the mission file and hands it to [`App::start_local_game_from_save`],
    /// the same loader the save/load window uses — the registry path must not drift
    /// from a direct load (`snapshot_bytes` equality is the stage gate).
    ///
    /// # Errors
    ///
    /// The descriptor has no mission file; the file cannot be read; the file is not
    /// a V70 save.
    pub fn start_mission_from_descriptor(
        &mut self,
        descriptor: &MissionDescriptor,
        setup: &LocalSetup,
    ) -> Result<MissionStart, String> {
        let path = descriptor.mission_path().ok_or_else(|| {
            format!(
                "{}: the {:?} category has no mission file \
                 (`Mission_ProcessMission`, mission.cpp:272-291)",
                descriptor.tag, descriptor.category
            )
        })?;
        let bytes = std::fs::read(path).map_err(|error| {
            format!(
                "{}: cannot read the mission file {}: {error}",
                descriptor.tag,
                path.display()
            )
        })?;

        self.start_local_game_from_save(setup, &bytes)
            .map_err(|error| format!("{}: {error}", descriptor.tag))?;

        // The full load path is `menu.cpp:2052-2098` → `game_manager.cpp:1929-1961`:
        // the world is installed, the loaded team is active and the turn loop runs.
        let category = self.state_ref().mission_category();
        let mission_index = self.state_ref().mission_index();

        // The descriptor the menu loaded owns the goal text (`Mission::GetTitle`/
        // `GetDescription`), even when its header disagrees with the registry
        // position (`mission.cpp:263`-level warning only).
        self.mission_goal = Some(MissionGoal::from_descriptor(descriptor));

        if category != descriptor.category {
            tracing::warn!(
                "{}: the descriptor category {:?} differs from the save header {:?}",
                descriptor.tag,
                descriptor.category,
                category
            );
        }

        tracing::info!(
            "mission start: {} ({:?}) index {mission_index} from {}",
            descriptor.tag,
            descriptor.category,
            path.display()
        );

        Ok(MissionStart {
            tag: descriptor.tag.clone(),
            title: descriptor.title_text().to_owned(),
            category: descriptor.category,
            mission_index,
            path: path.to_path_buf(),
        })
    }
}

impl<D: Dispatcher> App<D> {
    /// The mission goal of the current match (`Mission::GetTitle`/`GetDescription`).
    pub fn mission_goal(&self) -> Option<&MissionGoal> {
        self.mission_goal.as_ref()
    }

    /// Whether the left-panel auxiliary slot shows **GOAL** instead of **CHAT** —
    /// `GameManager_MenuInitButtons` (`game_manager.cpp:7794-7800`): the mission
    /// description is not empty and the match is not a network game.
    pub fn shows_goal_button(&self) -> bool {
        !self.state_ref().network_game()
            && self
                .mission_goal
                .as_ref()
                .is_some_and(|goal| !goal.description.is_empty())
    }

    /// Resolves the goal of the mission named by the V70 header
    /// (`saveload.cpp:772`): category + 1-based index → registry descriptor.
    ///
    /// Called by the save loader after the world is installed. The registry is
    /// built lazily from the loaded `PATCHES.RES` (`MissionManager::GetMission`);
    /// without game data the goal stays unknown and the panel keeps **CHAT**.
    pub(crate) fn refresh_mission_goal(&mut self) {
        if self.mission_registry.is_none() {
            let Some(assets) = self.assets.as_ref() else {
                self.mission_goal = None;
                return;
            };
            let data_dir = self
                .config
                .max_res
                .parent()
                .map(std::path::Path::to_path_buf)
                .unwrap_or_default();

            self.mission_registry = Some(Arc::new(MissionRegistry::from_archive(
                &assets.patches_res,
                data_dir,
            )));
        }

        let category = self.state_ref().mission_category();
        let mission_index = self.state_ref().mission_index();
        let goal = mission_index.checked_sub(1).and_then(|index| {
            self.mission_registry
                .as_deref()?
                .missions(category)
                .get(usize::from(index))
                .map(MissionGoal::from_descriptor)
        });

        self.mission_goal = goal;
    }
}
