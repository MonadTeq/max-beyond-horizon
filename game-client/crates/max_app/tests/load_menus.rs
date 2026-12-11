//! The three load/scenario buttons of the menus by the oracle
//! (`docs/analysis/network-screens-oracle.md` §14):
//!
//! 1. the main menu `Load Game` — `SaveLoadMenu_MenuLoop(MISSION_CATEGORY_CUSTOM,
//!    false)` (`menu.cpp:2603-2619`), a pick starts the local match
//!    ([`Transition::LoadSave`]);
//! 2. the `NetworkMenu` `Load` — `SaveLoadMenu_MenuLoop(MISSION_CATEGORY_MULTI,
//!    false)` (`networkmenu.cpp:440-472`), a pick applies the save to the lobby
//!    party (packet 37);
//! 3. the `NetworkMenu` `Scenarios` — `GameSetupMenu_Menu(MULTIPLAYER_SCENARIO,
//!    false, false)` (`networkmenu.cpp:474-509`), a pick applies the scenario to
//!    the lobby party.
//!
//! The screens are driven by the same `InputEvent`s as the player's mouse and
//! keyboard; the network flows never start a match.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use max_app::networkmenu::{self, NetworkMenuForm};
use max_app::qa::QaMenuClient;
use max_app::saveload::{SaveLoadMenu, SaveLoadMode};
use max_app::ui::{InputEvent, Key, SaveLoadPurpose, Screen, Transition, UiContext};
use max_assets::{MissionRegistry, ResArchive};
use max_core::save::SaveFile;
use max_core::victory::MissionCategory;
use max_net::WireName;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn patches_res() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../max_assets/tests/data/PATCHES.RES")
}

fn network_fixture() -> PathBuf {
    repo_path("qa/saves/mlt-host-guest.mlt")
}

fn temp_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU32 = AtomicU32::new(0);

    let dir = std::env::temp_dir().join(format!(
        "max_app_load_menus_{tag}_{}_{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn context() -> UiContext {
    let mut ctx = UiContext::new(Box::new(QaMenuClient), 640, 480);
    // The screen machine only: no packet-28 round and no live host lobby.
    ctx.discovery_port = 0;
    ctx.live_transport = false;

    ctx
}

fn key(screen: &mut Screen, ctx: &mut UiContext, key: Key) -> Transition {
    screen.handle_input(ctx, InputEvent::Key(key))
}

/// A complete GNW click: the press arms the button, the release over it acts.
fn click(screen: &mut Screen, ctx: &mut UiContext, x: i32, y: i32) -> Transition {
    let _ = screen.handle_input(ctx, InputEvent::MouseClick(x, y));
    screen.handle_input(ctx, InputEvent::MouseRelease(x, y))
}

fn host_screen() -> Screen {
    Screen::NetworkMenu(Box::new(NetworkMenuForm::host(
        "Commander",
        0,
        networkmenu::default_party_settings(),
    )))
}

fn save_load_screen(
    fixture: &Path,
    category: MissionCategory,
    origin: Screen,
    purpose: SaveLoadPurpose,
) -> Screen {
    let mut menu = SaveLoadMenu::new(SaveLoadMode::Load, category, temp_dir("slots"));
    menu.slots[0].in_use = true;
    menu.slots[0].path = fixture.to_path_buf();
    menu.selected = Some(0);
    Screen::SaveLoad {
        menu: Box::new(menu),
        origin: Box::new(origin),
        purpose,
    }
}

fn load_fixture(path: &Path) -> SaveFile {
    let bytes = std::fs::read(path).expect("the V70 fixture is readable");
    SaveFile::parse(&bytes).expect("the V70 fixture parses")
}

/// `Shift+L` opens the load-only `SaveLoadMenu` for the single-player category
/// (`menu.cpp:2603-2606`); `Cancel` returns to the main menu.
#[test]
fn the_main_menu_load_game_opens_the_custom_load_window() {
    let mut ctx = context();
    let mut screen = Screen::MainMenu;

    let _ = key(&mut screen, &mut ctx, Key::Char('l'));

    let Screen::SaveLoad { menu, purpose, .. } = &screen else {
        panic!("Load Game must open SaveLoad, got {screen:?}");
    };
    assert_eq!(menu.mode, SaveLoadMode::Load);
    assert_eq!(menu.category, MissionCategory::Custom);
    assert_eq!(menu.mode.title(), "Load Menu");
    assert!(matches!(
        purpose,
        SaveLoadPurpose::LoadGame(setup) if !setup.hot_seat
    ));

    let _ = key(&mut screen, &mut ctx, Key::Escape);
    assert_eq!(screen, Screen::MainMenu);
}

/// The main-menu `Load Game` pick sets `game_file_number` and starts the local
/// match through `GameManager_GameLoop(GAME_STATE_10_LOAD_GAME)`
/// (`menu.cpp:2608-2611`): the screen machine returns the file and the custom
/// setup, the driver loads it.
#[test]
fn a_chosen_main_menu_load_returns_the_custom_setup() {
    let mut ctx = context();
    let mut screen = Screen::MainMenu;

    let _ = key(&mut screen, &mut ctx, Key::Char('l'));
    if let Screen::SaveLoad { menu, .. } = &mut screen {
        menu.slots[0].in_use = true;
        menu.slots[0].path = PathBuf::from("save1.dta");
        menu.selected = Some(0);
    }

    let transition = key(&mut screen, &mut ctx, Key::Enter);

    assert_eq!(
        transition,
        Transition::LoadSave {
            path: PathBuf::from("save1.dta"),
            setup: Box::default(),
        }
    );
}

/// `EventLoadButton` (`networkmenu.cpp:440-446`) opens the window over the
/// `MISSION_CATEGORY_MULTI` slots; `Cancel` returns to the lobby.
#[test]
fn the_network_menu_load_opens_the_multiplayer_load_window() {
    let mut ctx = context();
    let mut screen = host_screen();

    let _ = click(&mut screen, &mut ctx, 566, 283);

    let Screen::SaveLoad {
        menu,
        origin,
        purpose,
    } = &screen
    else {
        panic!("the Load button must open SaveLoad, got {screen:?}");
    };
    assert_eq!(menu.mode, SaveLoadMode::Load);
    assert_eq!(menu.category, MissionCategory::Multiplayer);
    assert!(matches!(purpose, SaveLoadPurpose::NetworkParty));
    assert!(matches!(origin.as_ref(), Screen::NetworkMenu(_)));

    let _ = key(&mut screen, &mut ctx, Key::Escape);
    assert!(matches!(screen, Screen::NetworkMenu(_)));
}

/// A chosen network save replaces the party block (`EventLoadButton` →
/// `UpdateSaveSettings`, `networkmenu.cpp:448-463`): the INI options, the default
/// team names, the RNG seed and the team clans of the save; the screen returns to
/// the lobby and no match is started.
#[test]
fn a_chosen_network_save_applies_the_party_and_returns_to_the_lobby() {
    let fixture = network_fixture();
    let save = load_fixture(&fixture);
    let mut ctx = context();
    let mut screen = save_load_screen(
        &fixture,
        MissionCategory::Multiplayer,
        host_screen(),
        SaveLoadPurpose::NetworkParty,
    );

    let transition = key(&mut screen, &mut ctx, Key::Enter);

    assert_eq!(transition, Transition::None, "the lobby party is updated");
    let Screen::NetworkMenu(form) = &screen else {
        panic!("the window returns to the Multiplayer Setup Menu");
    };
    assert!(form.settings.is_multi_scenario);
    assert!(form.settings.is_map_changed);
    assert_eq!(form.settings.mission_category, MissionCategory::Multiplayer);
    assert_eq!(form.settings.multi_scenario_id, Some(1));
    assert_eq!(form.settings.rng_seed, save.header.rng_seed);
    assert_eq!(
        form.settings.world_name,
        WireName::from(save.header.save_name())
    );
    assert_eq!(form.settings.ini_timer, save.ini_options.turn_timer);
    assert_eq!(
        form.settings.ini_world_index, save.ini_options.world,
        "the load takes every INI option of the file"
    );

    for (team, name) in form.settings.default_team_names.iter().enumerate() {
        let expected = save.header.team_name(team);

        if expected.is_empty() {
            assert!(
                name.as_str().is_empty() || name.as_str() == networkmenu::NO_NAME,
                "team {team}: {name:?}"
            );
        } else {
            assert_eq!(*name, WireName::from(expected.as_str()));
        }
    }

    for (team, seat) in form.slots.iter().enumerate() {
        assert_eq!(
            seat.clan,
            Some(u8::from(save.header.team_clan[team])),
            "team {team} keeps the saved clan"
        );
    }
    assert_eq!(
        form.clan,
        u8::from(save.header.team_clan[0]),
        "the local jar takes the clan of the saved team"
    );
}

/// `EventScenarioButton` (`networkmenu.cpp:474-477`) opens the
/// `MISSION_CATEGORY_MULTI_PLAYER_SCENARIO` list in the multiplayer mode; `Cancel`
/// returns to the lobby.
#[test]
fn the_network_menu_scenarios_opens_the_multiplayer_list() {
    let mut ctx = context();
    let mut screen = host_screen();

    let _ = click(&mut screen, &mut ctx, 566, 319);

    let Screen::NetworkScenario {
        screen: origin,
        form,
    } = &screen
    else {
        panic!("the Scenarios button must open the list, got {screen:?}");
    };
    assert_eq!(form.category, MissionCategory::MultiPlayerScenario);
    assert!(!form.single_player);
    assert!(matches!(origin.as_ref(), Screen::NetworkMenu(_)));

    let _ = key(&mut screen, &mut ctx, Key::Escape);
    assert!(matches!(screen, Screen::NetworkMenu(_)));
}

/// A scenario pick applies the `.mps` party to the lobby
/// (`networkmenu.cpp:482-500`): the scenario's own party values, the current mode
/// and timers kept (`:487-490`), the mission hashes for packet 37.
#[test]
fn a_chosen_scenario_applies_the_party_and_keeps_the_party_mode() {
    // The MPS entries of PATCHES.RES are resolved against a data directory. The
    // committed network fixture stands in for the scenario file: the party
    // application reads only the V70 header and INI options.
    let fixture = network_fixture();
    let bytes = std::fs::read(&fixture).expect("the V70 fixture is readable");
    let data_dir = temp_dir("scenarios");
    let archive = ResArchive::open(patches_res()).expect("PATCHES.RES");

    // The mission names are the descriptor fields, independent of the files.
    let empty = MissionRegistry::from_archive(&archive, temp_dir("empty"));
    let names: Vec<String> = empty
        .missions(MissionCategory::MultiPlayerScenario)
        .iter()
        .filter_map(|mission| mission.mission_name.clone())
        .collect();
    assert!(!names.is_empty(), "PATCHES.RES declares MPS missions");

    for name in &names {
        std::fs::write(data_dir.join(name), &bytes).expect("scenario file");
    }

    let mut ctx = context();
    ctx.missions = Some(Arc::new(MissionRegistry::from_archive(&archive, &data_dir)));

    let mut form = NetworkMenuForm::host("Commander", 0, networkmenu::default_party_settings());
    // `EventScenarioButton` restores these three party values after the file
    // options are read (`networkmenu.cpp:487-490`).
    form.settings.ini_play_mode = 1;
    form.settings.ini_timer = 77;
    form.settings.ini_endturn = 33;

    let mut screen = Screen::NetworkMenu(Box::new(form));
    let _ = click(&mut screen, &mut ctx, 566, 319);
    assert!(matches!(screen, Screen::NetworkScenario { .. }));

    let transition = key(&mut screen, &mut ctx, Key::Enter);

    assert_eq!(transition, Transition::None);
    let Screen::NetworkMenu(form) = &screen else {
        panic!("the scenario pick returns to the lobby");
    };
    let expected = load_fixture(&fixture);
    assert!(form.settings.is_multi_scenario);
    assert_eq!(
        form.settings.mission_category,
        MissionCategory::MultiPlayerScenario
    );
    assert_eq!(form.settings.multi_scenario_id, Some(1));
    assert_eq!(form.settings.world_name, WireName::from("Scenario #1"));
    assert_eq!(
        form.settings.mission_hashes,
        empty.missions(MissionCategory::MultiPlayerScenario)[0].hash
    );
    assert_eq!(
        form.settings.ini_play_mode, 1,
        "the scenario keeps the party mode"
    );
    assert_eq!(form.settings.ini_timer, 77, "and the party turn timer");
    assert_eq!(form.settings.ini_endturn, 33, "and the end-turn timer");
    assert_eq!(
        form.settings.ini_start_gold, expected.ini_options.start_gold,
        "the other options come from the scenario file"
    );
    assert_eq!(form.settings.rng_seed, expected.header.rng_seed);
}
