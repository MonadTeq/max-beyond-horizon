//! The application transitions and the network session request.
//!
//! Split from `ui::context` under HR-2.2; behaviour-neutral.

use super::*;

/// What a chosen `SaveLoadMenu` slot means to the screen that opened the window.
///
/// The oracle has one `SaveLoadMenu_MenuLoop` used by three menu entries; only the
/// category and the action after the pick differ (`menu.cpp:2603`,
/// `networkmenu.cpp:440-509`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveLoadPurpose {
    /// Start a local match from the chosen V70 file: the main-menu `Load Game`
    /// (`MISSION_CATEGORY_CUSTOM`, `menu.cpp:2603-2619`) and `Load Hot Seat Game`
    /// (`MISSION_CATEGORY_HOT_SEAT`, `menu.cpp:2404-2419`). The setup seeds the
    /// loader; the file's team types decide the turn machine.
    LoadGame(Box<LocalSetup>),
    /// Apply the party of a chosen network save (`.mlt`) to the Multiplayer Setup
    /// Menu — `NetworkMenu::EventLoadButton` (`networkmenu.cpp:440-472`). The
    /// screen returns to the party form; no match is started.
    NetworkParty,
}

/// Network session entry parameters — the result of the menu choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRequest {
    /// `game_id` from Horizon, or the `host:port` of a P2P host for log/status.
    pub game_id: String,
    /// Game password, if it was set/known.
    pub password: Option<String>,
    /// Direct P2P endpoint (a host found by packet-28 discovery); `None` — Horizon.
    pub endpoint: Option<crate::net::DirectEndpoint>,
}

/// The transition the application must execute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transition {
    /// The screen changed/the status updated — just redraw.
    None,
    /// Enter the game: `main.rs` launches the existing `run_network`.
    StartSession(SessionRequest),
    /// Start a local match (M-SP) with these settings.
    StartLocal(Box<LocalSetup>),
    /// Start a local match from a chosen V70 save — the main-menu `Load Game`
    /// (`SaveLoadMenu_MenuLoop(MISSION_CATEGORY_CUSTOM, false)` → `game_file_number`,
    /// then `GameManager_GameLoop(GAME_STATE_10_LOAD_GAME)`, `menu.cpp:2603-2619`)
    /// and `Load Hot Seat Game` (`menu.cpp:2407-2411`). The driver loads the file
    /// with the setup the window was opened with
    /// (`App::start_local_game_from_save`); for `Custom`/`HotSeat` the saved team
    /// types decide the turn machine.
    LoadSave {
        /// The `save<slot>.<ext>` file chosen in the window.
        path: std::path::PathBuf,
        /// Setup the window was opened with (the `Load Game`/`Load Hot Seat Game`
        /// entry); `hot_seat` selects the hot-seat start rules.
        setup: Box<LocalSetup>,
    },
    /// Start a mission of a category through the stage-1 flow
    /// (`App::start_mission_from_registry`): the menu only chose the mission.
    StartMission(Box<MissionStartRequest>),
    /// Exit the session (Esc in the SDL loop).
    LeaveSession,
    /// The campaign story screen (intro/victory/defeat) was closed: the driver
    /// resumes the action it kept aside (enter the already started match, or leave
    /// the session after the game-over screen).
    StoryFinished,
    /// Apply the settings from the `Preferences`/`Setup` dialog (main menu).
    ApplyPreferences(Box<Preferences>),
    /// The `Setup` dialog chose a video setting (`RenderScale`/`AaMode`): the
    /// driver applies it to the running presentation at once (window rebuild /
    /// output-layer anti-aliasing). Presentation only — the simulation, the
    /// session and the screen machine are untouched.
    SetVideo(crate::settings::VideoChoice),
    /// The `Setup` dialog chose a GPU adapter (the Vulkan adapter name, or
    /// `None` for `Auto`): the driver recreates the AA device on it and writes
    /// `display.gpu_adapter` to `settings.jsonc`. Presentation only.
    SetGpuAdapter(Option<String>),
    /// Close the application.
    Quit,
}
