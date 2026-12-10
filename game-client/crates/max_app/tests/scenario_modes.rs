//! Scenario modes: the team types of a `MultiPlayerScenario` mission come from
//! the menu, not from the mission file.
//!
//! Oracle: `SaveLoad_LoadFormatV70` (`saveload.cpp:977-984`) reads the team types
//! of a `MISSION_CATEGORY_MULTI_PLAYER_SCENARIO` load from
//! `menu_team_player_setting`, i.e. from the `ChoosePlayerMenu` that
//! `GameSetupMenu_Menu` opens after the scenario is chosen (`menu.cpp:2061-2087`).
//! The `.mps` file itself marks every team as a human (`TEAM_TYPE_PLAYER`,
//! `1,1,1,1`) because up to four players may play it.
//!
//! Gates:
//! 1. the single-player `Custom Scenarios` entry (`New Game`, Shift+M) opens the
//!    list with `is_single_player = true` and starts one human against the
//!    computers (GREEN);
//! 2. the `Hot Seat Scenarios` entry (`Multiplayer Menu`, Shift+T) opens the same
//!    list in the hot-seat mode, goes through the options and the choose-player
//!    screens, and starts RED and GREEN as humans;
//! 3. teams the menu switches to `NONE` lose their scenario units
//!    (`SaveLoad_TeamClearUnitList`, `saveload.cpp:1006-1029`) and the computer
//!    teams get the `Ai_Init` state (`saveload.cpp:1042-1043`);
//! 4. the derelict team (`PLAYER_TEAM_ALIEN`) is not one of those slots: the loader
//!    walks only the four playing teams (`saveload.cpp:963-1029`), so the units a
//!    scenario places there (`SAVE3.MPS`, `SAVE7.MPS`) survive and both modes start.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use max_app::local::LocalSetup;
use max_app::menu::{self, MainMenuAction};
use max_app::newgame::{self, NewGameAction};
use max_app::qa::QaMenuClient;
use max_app::ui::{InputEvent, Key, Screen, Transition, UiContext};
use max_app::{App, AppConfig};
use max_assets::MissionRegistry;
use max_core::enums::{FileType, UnitType};
use max_core::geo::Point;
use max_core::save::SaveFile;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::victory::MissionCategory;
use max_render::buffer::PixelRect;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn data_dir() -> PathBuf {
    repo_path("origins/max-original")
}

fn patches_res() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../max_assets/tests/data/PATCHES.RES")
}

fn mission_file() -> Vec<u8> {
    std::fs::read(data_dir().join("SAVE1.MPS")).expect("origins/max-original/SAVE1.MPS")
}

/// Headless application with the real game assets (the mission load needs the
/// planet tiles, the AI and the patch data).
fn mission_app() -> Option<App> {
    if original_data::original_data_missing() {
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(data_dir())
        .with_assets_dir(repo_path("tests/fixtures/assets"));

    Some(App::new(config))
}

fn registry() -> Option<MissionRegistry> {
    if original_data::original_data_missing() {
        return None;
    }

    Some(MissionRegistry::open(patches_res(), data_dir()).expect("PATCHES.RES parses"))
}

fn team_kinds(app: &App) -> [TeamKind; 4] {
    std::array::from_fn(|team| app.state_ref().teams()[team].team_type)
}

// ---------------------------------------------------------------------------
// 1. The loader takes the team types from the menu
// ---------------------------------------------------------------------------

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_custom_scenario_is_one_human_against_the_computer() {
    let Some(mut app) = mission_app() else {
        return;
    };
    let bytes = mission_file();
    let save = SaveFile::parse(&bytes).expect("SAVE1.MPS parses as V70");

    // Fixture premise: the file lists four human teams (the scenario supports
    // four players), which used to make every load a hot-seat match.
    assert_eq!(
        save.header.team_type[..4],
        [
            TeamKind::Player,
            TeamKind::Player,
            TeamKind::Player,
            TeamKind::Player,
        ],
        "the scenario file must mark four players"
    );

    app.start_local_game_from_save(&App::scenario_setup(true), &bytes)
        .expect("single-player custom scenario starts");

    let local = app.local().expect("local match");
    assert!(
        !local.is_hot_seat(),
        "a single-player scenario is not a hot-seat match"
    );
    assert_eq!(
        team_kinds(&app),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
        "`ChoosePlayerMenu` defaults: RED human, GREEN computer"
    );
    assert_eq!(app.state_ref().player_team(), TeamId::RED);
    assert_eq!(
        app.state_ref().mission_category(),
        MissionCategory::MultiPlayerScenario,
        "the mission category stays the scenario's"
    );

    // `SaveLoad_TeamClearUnitList` (`saveload.cpp:1006-1029`): the teams the
    // menu left empty have no units in the loaded match.
    for id in app.state_ref().unit_ids_in_order() {
        let Some(unit) = app.state_ref().unit(id) else {
            continue;
        };
        assert!(
            matches!(unit.team, TeamId::RED | TeamId::GREEN),
            "{id:?} of the dropped team {:?} survived the load",
            unit.team
        );
    }

    // `saveload.cpp:1042-1043`: the scenario load runs `Ai_Init()` — the computer
    // team is armed, the queue is empty and the first turn builds its tasks.
    let green = &app.state_ref().ai().players[TeamId::GREEN.0 as usize];
    assert!(green.need_init, "`Ai_Init` must arm the computer team");
    assert_eq!(
        app.state_ref().ai().task_manager.task_count(),
        0,
        "`Ai_Init` starts with an empty task queue"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_hot_seat_scenario_is_players_against_players() {
    let Some(mut app) = mission_app() else {
        return;
    };
    let bytes = mission_file();

    app.start_local_game_from_save(&App::scenario_setup(false), &bytes)
        .expect("hot-seat custom scenario starts");

    let local = app.local().expect("local match");
    assert!(
        local.is_hot_seat(),
        "two human teams make the scenario a hot-seat match"
    );
    assert_eq!(
        team_kinds(&app),
        [
            TeamKind::Player,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ],
        "`ChoosePlayerMenu` hot-seat defaults: RED and GREEN are humans"
    );
    assert_eq!(app.state_ref().player_team(), TeamId::RED);

    // The loaded scenario runs the ordinary hot-seat round machine: closing
    // RED's turn opens the GREEN window, and closing GREEN's turn ends round 1.
    app.local_acknowledge_turn();
    app.local_end_turn();
    assert_eq!(
        app.local_notice().map(|notice| notice.team),
        Some(TeamId::GREEN),
        "RED's End Turn must hand the window to GREEN"
    );
    app.local_acknowledge_turn();
    app.local_end_turn();
    assert_eq!(
        app.state_ref().turn_counter(),
        2,
        "two human turns close the first round"
    );
    assert_eq!(
        app.local_notice().map(|notice| notice.team),
        Some(TeamId::RED),
        "round 2 opens on RED again"
    );
}

// ---------------------------------------------------------------------------
// 2. The menu entries open the scenario list in the right mode
// ---------------------------------------------------------------------------

/// The screen machine driven exactly like `main.rs`.
struct MenuUi {
    ctx: UiContext,
    screen: Screen,
}

impl MenuUi {
    fn new(registry: Arc<MissionRegistry>) -> Self {
        let mut ctx = UiContext::new(Box::new(QaMenuClient), 640, 480);
        ctx.player_name = "Commander".to_string();
        ctx.preferences.player_name = "Commander".to_string();
        ctx.missions = Some(registry);

        Self {
            ctx,
            screen: Screen::MainMenu,
        }
    }

    fn send(&mut self, event: InputEvent) -> Transition {
        self.screen.handle_input(&mut self.ctx, event)
    }

    fn click(&mut self, rect: PixelRect) -> Transition {
        let (x, y) = (rect.ulx + rect.width / 2, rect.uly + rect.height / 2);

        self.send(InputEvent::MouseClick(x, y));
        self.send(InputEvent::MouseRelease(x, y))
    }

    fn key(&mut self, key: Key) -> Transition {
        self.send(InputEvent::Key(key))
    }

    fn form(&self) -> &max_app::gamesetupmenu::MissionSelectForm {
        match &self.screen {
            Screen::MissionSelect(form) => form,
            other => panic!("expected MissionSelect, got {other:?}"),
        }
    }
}

fn hot_seat_scenarios_button() -> PixelRect {
    menu::MULTIPLAYER_BUTTONS
        .iter()
        .find(|button| button.action == menu::MultiplayerAction::HotSeatScenarios)
        .expect("Hot Seat Scenarios button")
        .rect
}

fn custom_scenarios_button() -> PixelRect {
    newgame::NEW_GAME_BUTTONS
        .iter()
        .find(|button| button.action == NewGameAction::MultiplayerScenario)
        .expect("Custom Scenarios button")
        .rect
}

/// `Multiplayer Menu` → `Hot Seat Scenarios` → the list (`menu.cpp:2424`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_hot_seat_scenarios_entry_opens_the_list_in_the_hot_seat_mode() {
    let Some(registry) = registry() else {
        return;
    };
    let mut ui = MenuUi::new(Arc::new(registry));

    ui.click(menu::main_menu_rect(MainMenuAction::Join).expect("Multiplayer Game"));
    assert!(matches!(ui.screen, Screen::MultiplayerMenu));

    ui.click(hot_seat_scenarios_button());
    assert!(
        matches!(ui.screen, Screen::MissionSelect(_)),
        "Hot Seat Scenarios must open `GameSetupMenu`"
    );

    let form = ui.form();
    assert_eq!(form.category, MissionCategory::MultiPlayerScenario);
    assert!(
        !form.single_player,
        "the list is opened with is_single_player = false"
    );
    assert_eq!(form.title(), "Multiplayer Scenarios");
}

/// `New Game` → `Custom Scenarios` → the list (`menu.cpp:2247`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_custom_scenarios_entry_opens_the_list_in_the_single_player_mode() {
    let Some(registry) = registry() else {
        return;
    };
    let mut ui = MenuUi::new(Arc::new(registry));

    ui.click(menu::main_menu_rect(MainMenuAction::Create).expect("New Game"));
    ui.click(custom_scenarios_button());
    assert!(matches!(ui.screen, Screen::MissionSelect(_)));

    let form = ui.form();
    assert_eq!(form.category, MissionCategory::MultiPlayerScenario);
    assert!(form.single_player);
    assert_eq!(form.title(), "Custom Scenarios");
}

/// A hot-seat scenario goes through the options and the choose-player screens
/// and starts the mission with the chosen setup (`menu.cpp:2061-2093`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_hot_seat_scenario_asks_for_the_players_and_starts_the_mission() {
    let Some(registry) = registry() else {
        return;
    };
    let registry = Arc::new(registry);
    let mut ui = MenuUi::new(Arc::clone(&registry));

    ui.click(menu::main_menu_rect(MainMenuAction::Join).expect("Multiplayer Game"));
    ui.click(hot_seat_scenarios_button());

    // `Start`/Enter on the selected scenario: the player screens come next, not
    // the match.
    assert_eq!(ui.key(Key::Enter), Transition::None);
    let Screen::LocalSetup(form) = &ui.screen else {
        panic!("expected the scenario setup screens, got {:?}", ui.screen);
    };
    assert!(
        form.scenario_active(),
        "the setup form must know the mission"
    );
    assert_eq!(form.screen, max_app::setup::SetupScreen::Options);

    // Options → Players (the Planet screen is skipped: the mission has its map).
    assert_eq!(ui.key(Key::Enter), Transition::None);
    let Screen::LocalSetup(form) = &ui.screen else {
        panic!("expected the players screen");
    };
    assert_eq!(form.screen, max_app::setup::SetupScreen::Players);
    assert!(form.hot_seat);
    assert_eq!(
        form.setup.team_types,
        [
            TeamKind::Player,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ]
    );

    // `Done` starts the mission with this setup.
    let Transition::StartMission(request) = ui.key(Key::Enter) else {
        panic!("the players screen must emit StartMission");
    };
    assert_eq!(request.category, MissionCategory::MultiPlayerScenario);
    assert!(!request.single_player);
    let setup = request.setup_for("Commander");
    assert_eq!(setup.player_name, "Commander");
    assert!(setup.is_hot_seat());

    let mut app = mission_app().expect("game data");
    app.start_mission_from_registry(&registry, request.category, request.index, &setup)
        .expect("the chosen scenario starts");
    assert!(app.local().expect("local match").is_hot_seat());
}

/// `Custom Scenarios` starts the mission immediately with the single-player
/// default: one human against the computers.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_custom_scenario_starts_one_human_against_the_computer() {
    let Some(registry) = registry() else {
        return;
    };
    let registry = Arc::new(registry);
    let mut ui = MenuUi::new(Arc::clone(&registry));

    ui.click(menu::main_menu_rect(MainMenuAction::Create).expect("New Game"));
    ui.click(custom_scenarios_button());

    let Transition::StartMission(request) = ui.key(Key::Enter) else {
        panic!("Custom Scenarios must start the mission directly");
    };
    assert!(request.single_player);
    assert!(
        request.setup.is_none(),
        "the single-player default setup is used"
    );

    let setup = request.setup_for("Commander");
    let mut app = mission_app().expect("game data");
    app.start_mission_from_registry(&registry, request.category, request.index, &setup)
        .expect("the chosen scenario starts");

    let local = app.local().expect("local match");
    assert!(!local.is_hot_seat());
    assert_eq!(team_kinds(&app)[1], TeamKind::Computer);
}

/// Helper the tests above keep explicit: the mode defaults are the oracle's
/// `menu_choose_player_menu_loop` values (`menu.cpp:1880-1889`).
#[test]
fn scenario_setup_defaults_match_menu_choose_player_menu_loop() {
    let single = App::scenario_setup(true);
    assert!(!single.hot_seat);
    assert_eq!(
        single.team_types,
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ]
    );

    let hot_seat: LocalSetup = App::scenario_setup(false);
    assert!(hot_seat.hot_seat);
    assert_eq!(
        hot_seat.team_types,
        [
            TeamKind::Player,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ]
    );
}

// ---------------------------------------------------------------------------
// 3. The derelict team (`PLAYER_TEAM_ALIEN`) keeps its units
// ---------------------------------------------------------------------------

/// A `.mps`-shaped V70 save that also carries a derelict-team unit.
///
/// `SAVE3.MPS` (28 objects) and `SAVE7.MPS` (59) are the shipped scenarios that
/// place `PLAYER_TEAM_ALIEN` debris beside the four player slots; the fixture
/// reproduces that header and state without the licensed files, so the
/// regression runs on any checkout.
fn scenario_with_derelict_units() -> Vec<u8> {
    let map = GameUniverse::default().snapshot().map().clone();
    let mut universe = GameUniverse::with_setup(map, [TeamKind::Player; 4]);
    universe.set_player_team(TeamId::RED);
    universe
        .spawn_unit(UnitType::Tank, TeamId::ALIEN, Point::new(50, 50), 0)
        .expect("derelict unit spawns");

    // The `.mps` header: the multi-player scenario category (the team types in it
    // are irrelevant — the loader takes them from the menu, `saveload.cpp:977-984`).
    let mut meta = universe.snapshot().save_meta().clone();
    meta.save_game_type = FileType::MultiScenario;
    universe.set_save_meta(meta);

    universe
        .snapshot()
        .to_save_bytes()
        .expect("V70 scenario bytes")
}

/// `SaveLoad_LoadFormatV70` (`saveload.cpp:963-1029`) walks only
/// `PLAYER_TEAM_RED..PLAYER_TEAM_MAX - 1`: a unit of the derelict team never takes
/// the `TEAM_TYPE_NONE` clearing branch, and indexing the four-slot `team_types`
/// with the unit's team must not leave the array.
#[test]
fn a_scenario_with_the_derelict_team_starts_in_both_modes() {
    let bytes = scenario_with_derelict_units();
    let parsed = SaveFile::parse(&bytes).expect("the scenario parses as V70");
    let derelict_units = derelict_unit_count(&parsed);
    assert!(derelict_units > 0, "fixture premise: derelict units exist");

    for single_player in [true, false] {
        let mut app = App::new(AppConfig::default());
        app.start_local_game_from_save(&App::scenario_setup(single_player), &bytes)
            .unwrap_or_else(|error| {
                panic!("single_player = {single_player}: the scenario must start: {error}")
            });

        assert_scenario_teams(&app, single_player, derelict_units);
    }
}

/// The shipped scenarios that place derelict units — the original crash:
/// `New Game` → `Custom Scenarios` → `SAVE3.MPS`/`SAVE7.MPS` → `Done`.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_shipped_scenarios_with_the_derelict_team_start_in_both_modes() {
    if original_data::original_data_missing() {
        return;
    }

    for name in ["SAVE3.MPS", "SAVE7.MPS"] {
        let bytes = std::fs::read(data_dir().join(name)).expect(name);
        let parsed = SaveFile::parse(&bytes).expect("the scenario parses as V70");
        let derelict_units = derelict_unit_count(&parsed);
        assert!(derelict_units > 0, "{name} must carry derelict units");

        for single_player in [true, false] {
            let mut app = App::new(AppConfig::default());
            app.start_local_game_from_save(&App::scenario_setup(single_player), &bytes)
                .unwrap_or_else(|error| panic!("{name}, single_player = {single_player}: {error}"));

            assert_scenario_teams(&app, single_player, derelict_units);
        }
    }
}

/// Number of units the save places on `PLAYER_TEAM_ALIEN`.
fn derelict_unit_count(save: &SaveFile) -> usize {
    save.units
        .iter()
        .filter(|unit| unit.info.team == TeamId::ALIEN)
        .count()
}

/// The start state both scenarios must reach: the menu's team types, no units on
/// the switched-off slots and every derelict unit kept.
fn assert_scenario_teams(app: &App, single_player: bool, derelict_units: usize) {
    let local = app.local().expect("the scenario starts a local match");
    assert_eq!(
        local.is_hot_seat(),
        !single_player,
        "one human is a single game, two humans are hot-seat"
    );
    assert_eq!(
        team_kinds(app),
        if single_player {
            [
                TeamKind::Player,
                TeamKind::Computer,
                TeamKind::None,
                TeamKind::None,
            ]
        } else {
            [
                TeamKind::Player,
                TeamKind::Player,
                TeamKind::None,
                TeamKind::None,
            ]
        }
    );

    let state = app.state_ref();
    let mut alive = [0usize; 5];
    for id in state.unit_ids_in_order() {
        if let Some(unit) = state.unit(id) {
            alive[usize::from(unit.team.0)] += 1;
        }
    }
    assert_eq!(
        alive[usize::from(TeamId::ALIEN.0)],
        derelict_units,
        "the derelict team keeps every unit through the load"
    );
    assert_eq!(
        alive[usize::from(TeamId::BLUE.0)],
        0,
        "BLUE is switched off"
    );
    assert_eq!(
        alive[usize::from(TeamId::GRAY.0)],
        0,
        "GRAY is switched off"
    );
}
