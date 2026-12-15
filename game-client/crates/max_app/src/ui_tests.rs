#[path = "../tests/support/original_data.rs"]
mod original_data;

use super::*;

use std::cell::RefCell;
use std::rc::Rc;

use max_core::enums::TeamClan;
use max_net::GameStatus;

use crate::AppConfig;

#[derive(Default)]
struct MockLog {
    list_calls: usize,
    create_calls: usize,
    last_params: Option<CreateGameParams>,
}

struct MockClient {
    log: Rc<RefCell<MockLog>>,
    games: Vec<GameInfo>,
    created: Option<GameInfo>,
    list_error: Option<String>,
    create_error: Option<String>,
}

impl MockClient {
    fn new(games: Vec<GameInfo>, created: Option<GameInfo>) -> (Self, Rc<RefCell<MockLog>>) {
        let log = Rc::new(RefCell::new(MockLog::default()));
        let client = Self {
            log: Rc::clone(&log),
            games,
            created,
            list_error: None,
            create_error: None,
        };

        (client, log)
    }
}

impl MenuClient for MockClient {
    fn list_games(&mut self) -> Result<Vec<GameInfo>, String> {
        self.log.borrow_mut().list_calls += 1;
        self.list_error
            .clone()
            .map_or_else(|| Ok(self.games.clone()), Err)
    }

    fn create_game(&mut self, params: CreateGameParams) -> Result<GameInfo, String> {
        self.log.borrow_mut().create_calls += 1;
        self.log.borrow_mut().last_params = Some(params);
        self.create_error.clone().map_or_else(
            || {
                self.created
                    .clone()
                    .ok_or_else(|| "mock: no created game".to_string())
            },
            Err,
        )
    }
}

fn game(id: &str, name: &str) -> GameInfo {
    GameInfo {
        id: id.to_string(),
        name: name.to_string(),
        world: 3,
        status: GameStatus::Running,
        port: 31554,
        players: 1,
        min_players: 2,
        password_protected: false,
    }
}

/// Backend that counts `play` calls (sound in tests without a device).
#[derive(Debug)]
struct CountingBackend {
    calls: std::sync::Arc<std::sync::Mutex<usize>>,
}

impl crate::audio::AudioBackend for CountingBackend {
    fn name(&self) -> &'static str {
        "counting"
    }

    fn play(
        &mut self,
        _clip: std::sync::Arc<max_assets::WavClip>,
        _mode: crate::audio::PlayMode,
    ) -> Result<(), String> {
        *self.calls.lock().expect("lock") += 1;

        Ok(())
    }
}

fn context(games: Vec<GameInfo>, created: Option<GameInfo>) -> (UiContext, Rc<RefCell<MockLog>>) {
    let (client, log) = MockClient::new(games, created);
    let mut ctx = UiContext::new(Box::new(client), 512, 384);

    // Deterministic join list: the mock Horizon table is the only source (port 0
    // disables the live packet-28 beacon, so a host on the machine cannot leak in).
    ctx.discovery_port = 0;

    (ctx, log)
}

fn key(screen: &mut Screen, ctx: &mut UiContext, key: Key) -> Transition {
    screen.handle_input(ctx, InputEvent::Key(key))
}

/// A complete GNW click: the press arms the button, the release over it acts.
fn click(screen: &mut Screen, ctx: &mut UiContext, x: i32, y: i32) -> Transition {
    let _ = screen.handle_input(ctx, InputEvent::MouseClick(x, y));

    screen.handle_input(ctx, InputEvent::MouseRelease(x, y))
}

fn char(screen: &mut Screen, ctx: &mut UiContext, c: char) -> Transition {
    key(screen, ctx, Key::Char(c))
}

#[test]
fn multiplayer_menu_opens_the_hot_seat_setup() {
    let (mut ctx, _log) = context(Vec::new(), None);
    let mut screen = Screen::MainMenu;

    // Main menu → «Multiplayer Game» (`menu.cpp:2361`).
    char(&mut screen, &mut ctx, 'j');
    assert_eq!(screen, Screen::MultiplayerMenu);

    // The `Hot Seat Game` button (385,280) 200×29.
    let button = menu::MULTIPLAYER_BUTTONS[2];
    let transition = click(
        &mut screen,
        &mut ctx,
        button.rect.ulx + button.rect.width / 2,
        button.rect.uly + button.rect.height / 2,
    );

    assert_eq!(transition, Transition::None);
    match &screen {
        Screen::LocalSetup(form) => {
            assert!(form.hot_seat);
            assert_eq!(form.players_title(), "Hot Seat Menu");
            assert_eq!(form.setup.human_count(), 2);
            assert_eq!(form.screen, crate::setup::SetupScreen::Options);
        }
        other => panic!("ожидалась настройка hot-seat, получено {other:?}"),
    }

    // Esc from the first screen returns to `Multiplayer Menu`, not to the main one.
    key(&mut screen, &mut ctx, Key::Escape);
    assert_eq!(screen, Screen::MultiplayerMenu);

    // Original hotkey `Shift+O` (`GNW_KB_KEY_SHIFT_O`).
    char(&mut screen, &mut ctx, 'o');
    assert!(matches!(screen, Screen::LocalSetup(_)));

    // `Cancel` (`Shift+C`) returns to the main menu.
    key(&mut screen, &mut ctx, Key::Escape);
    key(&mut screen, &mut ctx, Key::Escape);
    assert_eq!(screen, Screen::MainMenu);
}

#[test]
fn planet_click_changes_world_and_keeps_numeric_fallback() {
    let (mut ctx, _log) = context(Vec::new(), None);
    let mut screen = Screen::CreateForm(CreateForm::default());

    // A click on the 13th planet (index 12) selects it.
    let cell = planet_cell_rect(ctx.width, ctx.height, 12);
    let transition = screen.handle_input(
        &mut ctx,
        InputEvent::MouseClick(cell.x + cell.width / 2, cell.y + cell.height / 2),
    );

    assert_eq!(transition, Transition::None);
    if let Screen::CreateForm(form) = &screen {
        assert_eq!(form.world, 12);
        assert_eq!(form.focus, CreateField::World);
    } else {
        panic!("ожидалась форма создания");
    }

    // Numeric fallback: Tab to the World field and digits still work.
    if let Screen::CreateForm(form) = &mut screen {
        form.focus = CreateField::Name;
        form.world = 0;
    }
    key(&mut screen, &mut ctx, Key::Tab);
    char(&mut screen, &mut ctx, '7');

    if let Screen::CreateForm(form) = &screen {
        assert_eq!(form.world, 7, "цифровой ввод — fallback");
    }

    // A click on the planet name (bottom of the cell) also selects it.
    let cell = planet_cell_rect(ctx.width, ctx.height, 23);
    screen.handle_input(
        &mut ctx,
        InputEvent::MouseClick(cell.x + 2, cell.y + cell.height - 2),
    );
    if let Screen::CreateForm(form) = &screen {
        assert_eq!(form.world, 23);
    }
}

#[test]
fn planet_grid_is_eight_by_three_and_inside_the_form() {
    assert_eq!(PLANET_COLUMNS * PLANET_ROWS, PLANET_COUNT as i32);

    for (width, height) in [(512, 384), (640, 480), (320, 240)] {
        let grid = planet_grid_rect(width, height);
        assert!(grid.width > 0 && grid.height > 0);

        for index in 0..PLANET_COUNT {
            let cell = planet_cell_rect(width, height, index);
            assert!(cell.x >= grid.x && cell.x + cell.width <= grid.x + grid.width);
            assert!(cell.y >= grid.y && cell.y + cell.height <= grid.y + grid.height);
            assert_eq!(planet_cell_at(width, height, cell.x, cell.y), Some(index));
        }

        assert_eq!(planet_cell_at(width, height, 0, 0), None);
    }
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn create_form_paints_planet_pictures_from_max_res() {
    if original_data::original_data_missing() {
        return;
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let max_res = root.join("origins/max-original/MAX.RES");
    let color_pal = root.join("origins/max-original/COLOR.PAL");
    let patches = root.join("tests/fixtures/assets/PATCHES.RES");

    assert!(
        max_res.is_file() && color_pal.is_file() && patches.is_file(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!max_res.is_file() || !color_pal.is_file() || !patches.is_file())
        )
    );

    let config = AppConfig {
        max_res,
        color_pal,
        patches_res: patches,
        ..Default::default()
    };
    let mut app = crate::App::new(config);
    app.init_assets().expect("ассеты игры загружаются");

    let form = CreateForm {
        world: 12,
        ..Default::default()
    };
    let mut buffer = RgbaBuffer::filled(640, 480, Rgba::rgb(1, 2, 3));
    let view = ScreenView {
        width: 640,
        height: 480,
        status: "planets",
        mouse: None,
        frame_cursor: false,
        focus: 0,
        app: Some(&app),
        missions: None,
    };
    Screen::CreateForm(form).render(&mut buffer, view);

    let cell = planet_cell_rect(640, 480, 12);
    let image = Rect::new(cell.x + 3, cell.y + 3, cell.width - 6, cell.height - 16);
    let mut colors = std::collections::BTreeSet::new();

    for y in image.y..image.y + image.height {
        for x in image.x..image.x + image.width {
            if let Some(pixel) = buffer.get(x, y) {
                colors.insert([pixel.r, pixel.g, pixel.b]);
            }
        }
    }

    assert!(
        colors.len() > 8,
        "картинка планеты должна давать больше 8 цветов, а не заливку: {colors:?}"
    );
}

#[test]
fn create_form_creates_a_game_and_enters_the_session_with_mock_client() {
    let created = game("created-1", "Duel");
    let (mut ctx, log) = context(Vec::new(), Some(created.clone()));
    // The Horizon creation form is no longer a menu destination: `Host Network Game`
    // opens the Multiplayer Setup Menu, whose `Start` builds `CreateGameParams` from
    // the party settings (see `networkmenu::NetworkMenuForm::create_params`). The form
    // itself stays a screen of its own and is driven directly here.
    let mut screen = Screen::CreateForm(CreateForm::default());

    for c in "Duel".chars() {
        char(&mut screen, &mut ctx, c);
    }

    // World 0 by default; check field switching and numeric input.
    key(&mut screen, &mut ctx, Key::Tab);
    char(&mut screen, &mut ctx, '1');
    char(&mut screen, &mut ctx, '2');
    if let Screen::CreateForm(form) = &screen {
        assert_eq!(form.world, 12);
    }

    let transition = key(&mut screen, &mut ctx, Key::Enter);

    assert_eq!(
        transition,
        Transition::StartSession(SessionRequest {
            game_id: "created-1".to_string(),
            password: None,
            endpoint: None,
        })
    );
    assert_eq!(
        screen,
        Screen::InSession {
            request: SessionRequest {
                game_id: "created-1".to_string(),
                password: None,
                endpoint: None,
            }
        }
    );

    let log = log.borrow();
    assert_eq!(log.create_calls, 1);
    assert!(
        ctx.status.contains("Created \"Duel\""),
        "статус подтверждает создание: {}",
        ctx.status
    );
    let params = log.last_params.as_ref().expect("параметры CreateGame");
    assert_eq!(params.name.as_deref(), Some("Duel"));
    assert_eq!(params.world, Some(12));
    assert_eq!(params.min_players, Some(2));
    assert_eq!(params.password, None);
}

#[test]
fn create_failure_keeps_the_form_and_reports_status() {
    let (client, _log) = MockClient::new(Vec::new(), None);
    let client = MockClient {
        create_error: Some("horizon down".to_string()),
        ..client
    };
    let mut ctx = UiContext::new(Box::new(client), 512, 384);
    let mut screen = Screen::CreateForm(CreateForm::default());

    let transition = key(&mut screen, &mut ctx, Key::Enter);

    assert_eq!(transition, Transition::None);
    assert!(matches!(screen, Screen::CreateForm(_)));
    assert!(ctx.status.contains("horizon down"));
}

#[test]
fn the_clan_button_opens_the_clan_select_screen_and_done_commits() {
    let (mut ctx, _log) = context(Vec::new(), None);
    let mut screen = Screen::NetworkMenu(Box::new(crate::networkmenu::NetworkMenuForm::host(
        "Commander",
        0,
        crate::networkmenu::default_party_settings(),
    )));

    let clan_button = crate::networkmenu::CLAN_BUTTON;

    click(
        &mut screen,
        &mut ctx,
        clan_button.ulx + clan_button.width / 2,
        clan_button.uly + clan_button.height / 2,
    );

    let Screen::ClanSelect { selection, .. } = &screen else {
        panic!("the clan button must open ClanSelectMenu");
    };
    assert_eq!(*selection, TeamClan::Random);

    // The fifth card is Musashi (`CLN1…CLN8` order).
    let card = crate::setup::CLAN_SLOTS[4];

    click(
        &mut screen,
        &mut ctx,
        card.ulx + card.width / 2,
        card.uly + card.height / 2,
    );

    let Screen::ClanSelect { selection, .. } = &screen else {
        panic!("a card click only moves the selection");
    };
    assert_eq!(*selection, TeamClan::Musashi);

    let done = crate::setup::CLAN_BUTTONS[3].0;

    click(
        &mut screen,
        &mut ctx,
        done.ulx + done.width / 2,
        done.uly + done.height / 2,
    );

    let Screen::NetworkMenu(form) = &screen else {
        panic!("Done must return to the Multiplayer Setup Menu");
    };
    assert_eq!(form.clan(), TeamClan::Musashi);
    assert_eq!(form.slots[0].clan, Some(5));

    // Cancel discards the new card click: `team_clan` stays as it was read.
    click(
        &mut screen,
        &mut ctx,
        clan_button.ulx + clan_button.width / 2,
        clan_button.uly + clan_button.height / 2,
    );
    let first = crate::setup::CLAN_SLOTS[0];

    click(
        &mut screen,
        &mut ctx,
        first.ulx + first.width / 2,
        first.uly + first.height / 2,
    );
    let cancel = crate::setup::CLAN_BUTTONS[1].0;

    click(
        &mut screen,
        &mut ctx,
        cancel.ulx + cancel.width / 2,
        cancel.uly + cancel.height / 2,
    );

    let Screen::NetworkMenu(form) = &screen else {
        panic!("Cancel must return to the Multiplayer Setup Menu");
    };
    assert_eq!(form.clan(), TeamClan::Musashi);
}

#[test]
fn join_lobby_lists_hosts_and_enters_the_session_with_keyboard() {
    let (mut ctx, log) = context(vec![game("g1", "Alpha"), game("g2", "Beta")], None);
    let mut screen = Screen::MainMenu;

    // MainMenu: «Multiplayer Game» opens `Multiplayer Menu` (`menu.cpp:2361`).
    // `J` is the direct hotkey; the focus order now carries the ported `Load Game`
    // entry too, so a single `Down` no longer reaches it.
    char(&mut screen, &mut ctx, 'j');
    assert_eq!(screen, Screen::MultiplayerMenu);

    // `Join Network Game` — the Multiplayer Setup Menu in join mode
    // (`NetworkMenu_MenuLoop(false)`): the host list of the packet-28 discovery.
    char(&mut screen, &mut ctx, 'j');

    let Screen::NetworkMenu(form) = &screen else {
        panic!("ожидался Multiplayer Setup Menu");
    };
    assert_eq!(form.mode, crate::networkmenu::NetworkMenuMode::Join);
    assert_eq!(form.hosts.len(), 2, "список хостов из ListGames");
    assert!(!form.shows_party(), "до входа в партию виден список хостов");
    assert_eq!(log.borrow().list_calls, 1);

    // A click on the second host row joins it (`EventTextWindow`).
    let row = crate::networkmenu::TEXT_WINDOW.uly + crate::networkmenu::HOST_ROW_HEIGHT + 2;

    click(
        &mut screen,
        &mut ctx,
        crate::networkmenu::TEXT_WINDOW.ulx + 10,
        row,
    );

    let Screen::NetworkMenu(form) = &screen else {
        panic!("ожидался Multiplayer Setup Menu");
    };
    assert!(form.shows_party(), "после входа — настройки партии и банки");
    assert!(form.ready_enabled(), "клиент готов к старту");

    let transition = key(&mut screen, &mut ctx, Key::Enter);

    assert_eq!(
        transition,
        Transition::StartSession(SessionRequest {
            game_id: "g2".to_string(),
            password: None,
            endpoint: None,
        })
    );
    // The guest stays on the Multiplayer Setup Menu while packet 34 is awaited:
    // the session sink shows the party screen with the lobby status (F4) and
    // switches to `InSession` on the first match frame.
    let Screen::NetworkMenu(form) = &screen else {
        panic!("во время ожидания 34 остаётся Multiplayer Setup Menu");
    };
    assert!(form.ready_sent, "35 отправлен");
    assert!(
        form.status.contains("waiting for the host"),
        "статус ожидания в лобби: {}",
        form.status
    );
}

#[test]
fn join_list_mouse_click_selects_a_row() {
    let games = vec![game("g1", "Alpha"), game("g2", "Beta")];
    let (mut ctx, _log) = context(games.clone(), None);
    let mut screen = Screen::JoinList { games, selected: 0 };

    let ui = build_join_list(
        ctx.width,
        ctx.height,
        &ctx.status,
        None,
        match &screen {
            Screen::JoinList { games, .. } => games,
            _ => unreachable!(),
        },
        0,
    );
    let list = ui.list_box(JOIN_LIST).expect("ListBox");
    let point = Point::new(list.rect.x + 4, list.rect.y + list.row_height + 2);

    screen.handle_input(&mut ctx, InputEvent::MouseClick(point.x, point.y));

    if let Screen::JoinList { selected, .. } = &screen {
        assert_eq!(*selected, 1);
    } else {
        panic!("ожидался список игр");
    }
}

#[test]
fn join_list_refresh_uses_list_games_again() {
    let (mut ctx, log) = context(vec![game("g1", "Alpha")], None);
    let mut screen = Screen::JoinList {
        games: vec![game("g1", "Alpha")],
        selected: 0,
    };

    key(&mut screen, &mut ctx, Key::Char('r'));

    assert_eq!(log.borrow().list_calls, 1);
    assert!(matches!(screen, Screen::JoinList { .. }));
}

#[test]
fn list_games_failure_still_opens_the_join_lobby() {
    let (client, _log) = MockClient::new(Vec::new(), None);
    let client = MockClient {
        list_error: Some("no horizon".to_string()),
        ..client
    };
    let mut ctx = UiContext::new(Box::new(client), 512, 384);
    let mut screen = Screen::MainMenu;

    // `J` — `Multiplayer Game` (the direct hotkey, see above).
    char(&mut screen, &mut ctx, 'j');
    char(&mut screen, &mut ctx, 'j');

    // A network error does not hide the lobby: the join screen opens with an empty
    // host list (the original's "Searching for hosts..." state) and the reason in the
    // status line.
    let Screen::NetworkMenu(form) = &screen else {
        panic!("ожидался Multiplayer Setup Menu");
    };
    assert!(form.hosts.is_empty());
    assert!(ctx.status.contains("no horizon"));
}

/// Item E: in a 640×480 frame the menu is drawn from `MAX.RES` resources, not
/// procedurally.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn native_frame_menus_are_drawn_from_max_res() {
    if original_data::original_data_missing() {
        return;
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let max_res = root.join("origins/max-original/MAX.RES");
    let color_pal = root.join("origins/max-original/COLOR.PAL");
    let patches = root.join("tests/fixtures/assets/PATCHES.RES");

    assert!(
        max_res.is_file() && color_pal.is_file() && patches.is_file(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!max_res.is_file() || !color_pal.is_file() || !patches.is_file())
        )
    );

    let mut app = crate::App::new(AppConfig {
        max_res,
        color_pal,
        patches_res: patches,
        ..Default::default()
    });
    app.init_assets().expect("ассеты игры");
    let menu = app
        .assets()
        .and_then(|assets| assets.menu.as_ref())
        .expect("MenuAssets из MAX.RES");

    let view = ScreenView {
        width: 640,
        height: 480,
        status: "status",
        mouse: Some(Point::new(390, 180)),
        frame_cursor: false,
        focus: 0,
        app: Some(&app),
        missions: None,
    };

    // Main menu: background — MAINPIC.
    let mut buffer = RgbaBuffer::new(640, 480);
    Screen::MainMenu.render(&mut buffer, view);
    assert_eq!(
        buffer.get(0, 0),
        menu.mainpic.rgb(0, 0).map(Rgba::from_rgb),
        "фон главного меню — MAINPIC"
    );

    // Creation form: background — PLANETSE, MNUBTN buttons at the bottom.
    let mut buffer = RgbaBuffer::new(640, 480);
    Screen::CreateForm(CreateForm::default()).render(&mut buffer, view);
    assert_eq!(
        buffer.get(600, 300),
        menu.planet_background().rgb(600, 300).map(Rgba::from_rgb),
        "фон формы — PLANETSE"
    );

    // Game list: background — MULTGAME.
    let mut buffer = RgbaBuffer::new(640, 480);
    Screen::JoinList {
        games: vec![game("g1", "Alpha")],
        selected: 0,
    }
    .render(&mut buffer, view);
    assert_eq!(
        buffer.get(10, 10),
        menu.join_background().rgb(10, 10).map(Rgba::from_rgb),
        "фон списка игр — MULTGAME"
    );
}

/// Item E: clicks on the main menu buttons hit the original
/// `menu.cpp` rectangles (not the procedural layout).
#[test]
fn main_menu_clicks_use_the_cpp_button_rectangles() {
    let (mut ctx, _log) = context(Vec::new(), None);
    ctx.width = 640;
    ctx.height = 480;
    let mut screen = Screen::MainMenu;

    let create = menu::main_menu_rect(menu::MainMenuAction::Create).expect("New Game");
    let transition = click(
        &mut screen,
        &mut ctx,
        create.ulx + create.width / 2,
        create.uly + create.height / 2,
    );

    assert_eq!(transition, Transition::None);
    assert_eq!(
        screen,
        Screen::NewGameMenu { tips: None },
        "New Game открывает подменю New Game Menu"
    );

    // The `Custom Game` button of the submenu opens the local match setup.
    let custom = newgame::new_game_rect(NewGameAction::Custom).expect("Custom Game");
    click(&mut screen, &mut ctx, custom.ulx + 4, custom.uly + 4);
    assert!(
        matches!(screen, Screen::LocalSetup(_)),
        "Custom Game открывает настройку локальной партии"
    );

    let mut screen = Screen::MainMenu;
    let exit = menu::main_menu_rect(menu::MainMenuAction::Quit).expect("Exit");
    assert_eq!(
        click(&mut screen, &mut ctx, exit.ulx + 4, exit.uly + 4),
        Transition::Quit
    );
}

/// Item F: a click in the 1280×960 window (scale 2) is converted to the 640×480 frame and
/// hits the same map cell as a click in the frame.
#[test]
fn window_click_at_2x_lands_in_the_same_map_cell() {
    use max_render::frame_scale::FrameScale;
    use max_render::layout;

    let scale = FrameScale::native(1280, 960);
    assert_eq!(scale.scale(), 2);

    let viewport = panels::map_viewport(&Viewport::new(640, 480));
    // A point in the map area: (180,18) + 3.5 cells by x and 2.5 by y.
    let frame_click = (
        layout::MAIN_MAP.ulx + 3 * 64 + 32,
        layout::MAIN_MAP.uly + 2 * 64 + 32,
    );
    let local = (
        frame_click.0 - layout::MAIN_MAP.ulx,
        frame_click.1 - layout::MAIN_MAP.uly,
    );
    let expected_grid = viewport.screen_to_grid(local.0, local.1);

    let window_click = scale.frame_to_window(frame_click.0, frame_click.1);
    let mapped = scale
        .window_to_frame(window_click.0 + 1, window_click.1 + 1)
        .expect("клик внутри кадра");
    let (map_x, map_y) = panels::screen_to_map(mapped.0, mapped.1).expect("точка на карте");
    let grid = viewport.screen_to_grid(map_x, map_y);

    assert_eq!(grid, expected_grid);
    assert_eq!(grid, (56, 55), "клетка под точкой (180+224, 18+160)");

    // A click on the black field of the 1000×700 window (letterbox) does not reach the frame.
    let letterboxed = FrameScale::native(1000, 700);
    assert_eq!(letterboxed.window_to_frame(10, 10), None);
}

#[test]
fn setup_help_button_opens_and_closes_the_help_window() {
    let (mut ctx, _log) = context(Vec::new(), None);
    let mut screen = Screen::MainMenu;

    key(&mut screen, &mut ctx, Key::Enter);
    assert_eq!(screen, Screen::NewGameMenu { tips: None });

    // `Custom Game` opens the local match setup (Options).
    let custom = newgame::new_game_rect(NewGameAction::Custom).expect("Custom Game");
    click(&mut screen, &mut ctx, custom.ulx + 4, custom.uly + 4);
    assert!(matches!(screen, Screen::LocalSetup(_)));

    // The `?` button (465,438 48×40) on the Options screen.
    let transition = screen.handle_input(&mut ctx, InputEvent::MouseClick(489, 458));
    let transition = match transition {
        Transition::None => screen.handle_input(&mut ctx, InputEvent::MouseRelease(489, 458)),
        other => other,
    };
    assert_eq!(transition, Transition::None);

    match &screen {
        Screen::Help {
            screen, help, mode, ..
        } => {
            // C++ `HelpMenu_Menu`: the `?` button enables help mode, the window
            // does not exist yet; an entry is chosen by clicking an element.
            assert!(help.is_none(), "режим помощи: окна ещё нет");
            assert_eq!(mode.section, HelpSection::Options);
            assert_eq!(mode.placement, HelpPlacement::Menu);
            assert!(matches!(
                screen.as_ref(),
                Screen::LocalSetup(form) if form.screen == crate::setup::SetupScreen::Options
            ));
        }
        other => panic!("ожидалось окно помощи, получено {other:?}"),
    }

    // A click on the `PLAY_MODE` element (426..632, 39..227) opens the entry.
    screen.handle_input(&mut ctx, InputEvent::MouseClick(529, 133));
    if let Screen::Help {
        help: Some(help), ..
    } = &screen
    {
        assert_eq!(help.section(), HelpSection::Options);
        assert_eq!(help.entry_name(), Some("PLAY_MODE"));
    } else {
        panic!("клик по элементу не открыл запись");
    }

    // `PageDown` scrolls the entry; `Esc` closes the window and returns to the
    // mode (C++ `HelpMenu::Run` returns to `HelpMenu_Menu`).
    let rows_before = match &screen {
        Screen::Help {
            help: Some(help), ..
        } => help.line_count(),
        _ => 0,
    };
    screen.handle_input(&mut ctx, InputEvent::Key(Key::PageDown));
    if let Screen::Help {
        help: Some(help), ..
    } = &screen
    {
        if rows_before > crate::helpmenu::ROWS_PER_PAGE {
            assert_eq!(help.row_index(), crate::helpmenu::ROWS_PER_PAGE);
        } else {
            assert_eq!(help.row_index(), 0);
        }
    }

    screen.handle_input(&mut ctx, InputEvent::Key(Key::Escape));
    assert!(
        matches!(&screen, Screen::Help { help: None, .. }),
        "Esc закрывает окно, режим остаётся"
    );

    // A second `Esc` disables the mode and returns the Options screen.
    screen.handle_input(&mut ctx, InputEvent::Key(Key::Escape));
    assert!(matches!(
        screen,
        Screen::LocalSetup(form) if form.screen == crate::setup::SetupScreen::Options
    ));
}

#[test]
fn research_menu_opens_for_a_powered_center_and_commits() {
    use max_core::enums::{ResearchTopic, UnitOrder, UnitType};
    use max_core::geo::Point;
    use max_core::team::TeamId;

    let (_ctx, _log) = context(Vec::new(), None);
    let mut app = App::new(AppConfig::default());
    let id = app
        .universe
        .spawn_unit(UnitType::ResearchCentre, TeamId::RED, Point::new(20, 20), 0)
        .expect("center");
    let mut unit = app.state_ref().unit(id).cloned().expect("unit");
    unit.orders = UnitOrder::PowerOn;
    unit.research_topic = ResearchTopic::Attack;
    app.universe.write_unit(id, unit);
    app.universe
        .update_research_progress(TeamId::RED, ResearchTopic::Attack, 1);
    app.hud_mut().select(Some(id));

    assert!(app.open_research_menu(), "меню открывается для центра");
    assert_eq!(app.research_menu().map(|menu| menu.active_centers), Some(1));

    // The `R` key does not open the menu again (already open).
    assert_eq!(
        handle_session_input(&mut app, InputEvent::Key(Key::Char('r'))),
        Transition::None
    );

    // `←`/`→` and `Done` through the same input path as the player.
    assert_eq!(
        handle_session_input(&mut app, InputEvent::Key(Key::Down)),
        Transition::None
    );
    handle_session_input(&mut app, InputEvent::Key(Key::Left));
    handle_session_input(&mut app, InputEvent::Key(Key::Right));
    assert_eq!(
        handle_session_input(&mut app, InputEvent::Key(Key::Enter)),
        Transition::None
    );
    assert!(app.research_menu().is_none());
    assert_eq!(
        app.state_ref().research_allocation(TeamId::RED)[ResearchTopic::Attack as usize],
        1
    );
}

#[test]
fn panel_help_opens_game_screen_help_and_escape_closes_it() {
    use max_core::enums::{UnitOrder, UnitType};
    use max_core::geo::Point;
    use max_core::team::TeamId;

    let mut app = App::new(AppConfig::default());
    let id = app
        .universe
        .spawn_unit(UnitType::Surveyor, TeamId::RED, Point::new(20, 20), 0)
        .expect("unit");
    let mut unit = app.state_ref().unit(id).cloned().expect("unit");
    unit.orders = UnitOrder::Await;
    app.universe.write_unit(id, unit);

    // `?`/the HELP_OF button enables help mode (`HelpMenu_Menu`): there is no window,
    // an entry is chosen by clicking an element.
    assert!(app.open_help(HelpSection::GameScreen));
    assert_eq!(
        app.help_mode().map(|mode| mode.section),
        Some(HelpSection::GameScreen)
    );
    assert!(app.help_screen().is_none());

    // A click on the `FILES` panel — the `FILES_BUTTON` entry (17..83, 4..20).
    assert_eq!(
        handle_session_input(&mut app, InputEvent::MouseClick(50, 12)),
        Transition::None
    );
    assert_eq!(
        app.help_screen().and_then(|help| help.entry_name()),
        Some("FILES_BUTTON")
    );

    // `Esc` closes the window and returns to the mode (C++ `HelpMenu::Run`).
    handle_session_input(&mut app, InputEvent::Key(Key::Escape));
    assert!(app.help_screen().is_none());
    assert!(app.help_mode().is_some());

    // A second `Esc` disables the mode.
    handle_session_input(&mut app, InputEvent::Key(Key::Escape));
    assert!(app.help_mode().is_none());
}

#[test]
fn all_screens_render_without_panics() {
    let app = crate::App::new(AppConfig::default().with_screen(320, 240));
    let mut buffer = RgbaBuffer::new(320, 240);

    let screens = [
        Screen::MainMenu,
        Screen::JoinList {
            games: vec![game("g1", "Alpha")],
            selected: 0,
        },
        Screen::CreateForm(CreateForm::default()),
        Screen::MultiplayerMenu,
        Screen::Help {
            screen: Box::new(Screen::LocalSetup(GameSetupForm::default())),
            help: Some(helpmenu::HelpScreen::new(
                HelpSection::Options,
                HelpPlacement::Menu,
            )),
            mode: helpmenu::HelpMode::new(HelpSection::Options, HelpPlacement::Menu),
        },
        Screen::InSession {
            request: SessionRequest {
                game_id: "g1".to_string(),
                password: None,
                endpoint: None,
            },
        },
    ];

    for screen in &screens {
        let view = ScreenView {
            width: 320,
            height: 240,
            status: "status",
            mouse: Some(Point::new(10, 10)),
            frame_cursor: false,
            focus: 0,
            app: Some(&app),
            missions: None,
        };
        screen.render(&mut buffer, view);

        assert_eq!(buffer.get(0, 0).map(|pixel| pixel.a), Some(255));
        assert!(
            buffer.pixels().chunks_exact(4).any(|pixel| pixel[3] != 0),
            "экран {screen:?} не нарисовал ни одного пикселя"
        );
    }

    // Without App (headless rendering before the network) the session still draws the status.
    let mut ctx2 = UiContext::new(Box::new(MockClient::new(Vec::new(), None).0), 64, 32);
    ctx2.status = "offline".to_string();
    let screen = Screen::InSession {
        request: SessionRequest {
            game_id: "g1".to_string(),
            password: None,
            endpoint: None,
        },
    };
    let mut small = RgbaBuffer::new(64, 32);
    screen.render(&mut small, ctx2.view(None));
    assert!(small.pixels().chunks_exact(4).all(|pixel| pixel[3] == 255));
}

#[test]
fn create_params_carry_password_and_opponents() {
    let form = CreateForm {
        name: "  Password game  ".to_string(),
        world: 7,
        timer: 90,
        endturn: 15,
        opponent: 3,
        password: "sesame".to_string(),
        focus: CreateField::Name,
    };

    let params = form.create_params();
    assert_eq!(params.name.as_deref(), Some("Password game"));
    assert_eq!(params.world, Some(7));
    assert_eq!(params.min_players, Some(4));
    assert_eq!(params.password.as_deref(), Some("sesame"));
    assert_eq!(form.password_value().as_deref(), Some("sesame"));
}

/// `main.cpp:39-46`: the client starts on the intro when the movie is readable and
/// falls back to the main menu when there is no data (the startup path never shows
/// the `Introduction` placeholder).
#[test]
fn startup_screen_needs_a_readable_intro_movie() {
    assert_eq!(startup_screen(None, None), Screen::MainMenu);
    assert_eq!(
        startup_screen(
            Some(std::path::PathBuf::from("no-such-dir/maxint.mve")),
            None
        ),
        Screen::MainMenu
    );
}

/// M6.2: a click on a menu button calls `AudioPlayer::play_once(KBUY0)`.
///
/// The clip is put into the cache (`preload`), so the test needs neither game
/// data nor an audio device — exactly the UI hook is checked.
#[test]
fn menu_button_click_triggers_menu_sound() {
    let calls = std::sync::Arc::new(std::sync::Mutex::new(0usize));
    let (mut ctx, _log) = context(Vec::new(), None);
    ctx.audio = AudioPlayer::with_backend(Box::new(CountingBackend {
        calls: std::sync::Arc::clone(&calls),
    }));
    ctx.audio.preload(
        MENU_CLICK,
        max_assets::WavClip {
            sample_rate: 22050,
            channels: 1,
            samples: vec![1, 2, 3],
        },
    );

    let ui = build_main_menu(ctx.width, ctx.height, &ctx.status, ctx.mouse, ctx.focus);
    let create = ui.widgets[MAIN_CREATE].rect().center();
    let mut screen = Screen::MainMenu;

    let transition = click(&mut screen, &mut ctx, create.x, create.y);

    assert_eq!(transition, Transition::None);
    assert_eq!(
        screen,
        Screen::NewGameMenu { tips: None },
        "клик по New Game открывает подменю"
    );
    assert_eq!(*calls.lock().expect("lock"), 1, "клик должен озвучиваться");
    assert_eq!(ctx.audio.plays(), 1);
}

// ---------------------------------------------------------------------------
// Live P2P host/join from the Multiplayer Setup Menu
// ---------------------------------------------------------------------------

use std::net::{Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::net::{run_network, DirectEndpoint, NetworkOptions};
use crate::networkmenu::{LobbyAttachment, NetworkMenuMode, TeamSlotKind, TEXT_WINDOW};

/// A file that always exists in the checkout: the discovery/lobby tests need only
/// a stable handshake hash, not the real game data.
fn hash_config() -> AppConfig {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut config = AppConfig::default();

    config.max_res = manifest.join("Cargo.toml");
    config.patches_res = manifest.join("README.md");
    config
}

/// A free (ENet, discovery) UDP port pair. The ports are probed by binding both,
/// so the pair is available when [`LiveHostLobby::start`] takes it.
fn free_udp_port_pair() -> (u16, u16) {
    let offset = u16::try_from((std::process::id() % 2_000) * 10).unwrap_or(0);
    let base = 34_000u16.saturating_add(offset);
    for port in base..base.saturating_add(200) {
        let enet = UdpSocket::bind((Ipv4Addr::LOCALHOST, port));
        let discovery = UdpSocket::bind((Ipv4Addr::LOCALHOST, port + 1));

        if let (Ok(enet), Ok(discovery)) = (enet, discovery) {
            drop(enet);
            drop(discovery);

            return (port, port + 1);
        }
    }
    panic!("no free UDP port pair for the live lobby test");
}

fn network_context(config: AppConfig, port: u16, discovery: u16, name: &str) -> UiContext {
    let (client, _) = MockClient::new(Vec::new(), None);
    let mut ctx = UiContext::new(Box::new(client), 640, 480);

    ctx.config = config;
    ctx.host_address = "127.0.0.1".to_string();
    ctx.host_port = port;
    ctx.discovery_port = discovery;
    ctx.player_name = name.to_string();
    ctx.preferences.player_name = name.to_string();

    ctx
}

/// `MainMenu` → `Multiplayer Menu` → `Host Network Game` (`menu.cpp:2450`).
fn open_host_screen(ctx: &mut UiContext) -> Screen {
    let mut screen = Screen::MainMenu;

    // `J` opens the `Multiplayer Menu` without depending on the focus order (the
    // ported `Load Game` entry sits between `New Game` and `Multiplayer Game`).
    char(&mut screen, ctx, 'j');
    char(&mut screen, ctx, 'h');

    screen
}

/// `MainMenu` → `Multiplayer Menu` → `Join Network Game` (`menu.cpp:2461`).
fn open_join_screen(ctx: &mut UiContext) -> Screen {
    let mut screen = Screen::MainMenu;

    char(&mut screen, ctx, 'j');
    char(&mut screen, ctx, 'j');

    screen
}

/// Opening the host screen binds the live P2P host lobby and starts the packet-28
/// beacon (`Remote_Lobby` creates the transport before `NetworkMenu_MenuLoop`).
///
/// `Start` is `Remote_SetupConnection`, not the lobby creation, so the solo host
/// keeps the listening lobby and a disabled `Start` until a guest is READY.
#[test]
fn opening_the_host_screen_binds_a_live_p2p_lobby() {
    let (port, discovery) = free_udp_port_pair();
    let mut ctx = network_context(hash_config(), port, discovery, "Commander");
    let mut screen = open_host_screen(&mut ctx);

    let host = ctx.live_host.as_ref().expect("a live host lobby");
    assert_eq!(host.endpoint().port, port);
    assert!(
        host.discovery_error().is_none(),
        "the discovery beacon must bind: {:?}",
        host.discovery_error()
    );

    let Screen::NetworkMenu(form) = &screen else {
        panic!("the host stays on the party screen");
    };
    assert_eq!(form.attachment, LobbyAttachment::Live);
    assert_eq!(form.slot_kind(0), TeamSlotKind::Player);
    assert_eq!(form.slots[0].name, "Commander");
    // One player: `IsAllowedToStartGame` keeps `Start` disabled until a guest is
    // seated and READY (or a computer jar is added).
    assert!(!form.start_enabled());
    assert!(ctx.status.contains("Hosting"));

    // `Enter` on the solo host is a refusal, not a lobby creation.
    let transition = key(&mut screen, &mut ctx, Key::Enter);

    assert_eq!(transition, Transition::None);
    assert!(ctx.live_host.is_some(), "the lobby stays open for guests");
    let Screen::NetworkMenu(form) = &screen else {
        panic!("the host stays on the party screen");
    };
    assert!(form.status.contains("ready player"), "{}", form.status);
}

/// The free jars of the live host are the computer seats: a click fills the jar
/// with a computer opponent (`CH_CMP_D`), the start gate opens with the host and
/// one computer, a second click empties the jar again.
#[test]
fn free_jars_of_the_live_host_become_computer_seats() {
    let (port, discovery) = free_udp_port_pair();
    let mut ctx = network_context(hash_config(), port, discovery, "Commander");
    let mut screen = open_host_screen(&mut ctx);
    let jar = crate::networkmenu::JARS[1];

    click(
        &mut screen,
        &mut ctx,
        jar.ulx + jar.width / 2,
        jar.uly + jar.height / 2,
    );

    let Screen::NetworkMenu(form) = &screen else {
        panic!("the host stays on the party screen");
    };
    assert_eq!(form.slot_kind(1), TeamSlotKind::Computer);
    assert_eq!(form.slots[1].name, crate::host::COMPUTER_NAME);
    assert!(
        form.start_enabled(),
        "the host and a computer satisfy IsAllowedToStartGame"
    );
    assert!(ctx
        .live_host
        .as_ref()
        .expect("live host")
        .is_allowed_to_start());

    // A second click removes the computer seat.
    click(
        &mut screen,
        &mut ctx,
        jar.ulx + jar.width / 2,
        jar.uly + jar.height / 2,
    );

    let Screen::NetworkMenu(form) = &screen else {
        panic!("the host stays on the party screen");
    };
    assert_eq!(form.slot_kind(1), TeamSlotKind::Closed);
    assert!(!form.start_enabled());
}

/// `Map` (control 10) of the live host applies the new world to the lobby block
/// before `Start` (`EventMapButton` → `UpdateSaveSettings` → packet 37).
#[test]
fn the_live_host_map_button_updates_the_party_world() {
    let (port, discovery) = free_udp_port_pair();
    let mut ctx = network_context(hash_config(), port, discovery, "Commander");
    let mut screen = open_host_screen(&mut ctx);
    let before = ctx
        .live_host
        .as_ref()
        .expect("live host")
        .settings()
        .ini_world_index;
    let button = crate::networkmenu::MAP_BUTTON;

    click(
        &mut screen,
        &mut ctx,
        button.ulx + button.width / 2,
        button.uly + button.height / 2,
    );

    let after = ctx
        .live_host
        .as_ref()
        .expect("live host")
        .settings()
        .ini_world_index;
    assert_eq!(after, (before + 1) % 24, "the next world is advertised");
    let Screen::NetworkMenu(form) = &screen else {
        panic!("the host stays on the party screen");
    };
    assert_eq!(form.settings.ini_world_index, after);
}

/// `Options` (control 19) opens the party `GameConfigMenu` over the host lobby
/// (`NetworkMenu::EventOptions`); `Done` writes the block back to the screen and
/// to the live lobby (the packet-37 broadcast).
#[test]
fn network_options_apply_the_party_block_to_the_live_host() {
    let (port, discovery) = free_udp_port_pair();
    let mut ctx = network_context(hash_config(), port, discovery, "Commander");
    let mut screen = open_host_screen(&mut ctx);
    let button = crate::networkmenu::OPTIONS_BUTTON;

    click(
        &mut screen,
        &mut ctx,
        button.ulx + button.width / 2,
        button.uly + button.height / 2,
    );

    let Screen::NetworkOptions { options, .. } = &screen else {
        panic!("Options must open the GameConfigMenu over the lobby");
    };
    assert_eq!(options.mode, crate::networkmenu::NetworkOptionsMode::Custom);
    assert_eq!(
        options.settings.ini_timer,
        ctx.live_host
            .as_ref()
            .expect("live host")
            .settings()
            .ini_timer
    );

    // `Turn Limit: 120` — `CONFIG_ITEMS[17]` (227,135)-(307,150).
    click(&mut screen, &mut ctx, 267, 142);

    let Screen::NetworkOptions { options, .. } = &screen else {
        panic!("the timer row keeps the options screen open");
    };
    assert_eq!(options.settings.ini_timer, 120);

    // `Done` (`CONFIG_ITEMS[50]`, (514,438)-(623,478)).
    click(&mut screen, &mut ctx, 568, 458);

    let Screen::NetworkMenu(form) = &screen else {
        panic!("Done returns to the Multiplayer Setup Menu");
    };
    assert_eq!(form.settings.ini_timer, 120);
    assert_eq!(
        ctx.live_host
            .as_ref()
            .expect("live host")
            .settings()
            .ini_timer,
        120,
        "the packet-37 block of the live lobby"
    );
    assert!(form.status.contains("Options"), "{}", form.status);
}

/// The live lobby answers a packet-28 query with its packet-44 announce, and the
/// join screen lists the host from that live discovery round (no Horizon).
#[test]
fn the_join_list_lists_the_live_host_from_packet_28() {
    let (port, discovery) = free_udp_port_pair();
    let mut host_ctx = network_context(hash_config(), port, discovery, "Commander");
    let _ = open_host_screen(&mut host_ctx);

    // The lobby already listens: opening the host screen bound it (`Remote_Lobby`).
    let expected = host_ctx
        .live_host
        .as_ref()
        .expect("live host")
        .settings()
        .clone();

    // The host lobby pumps on a worker thread while the join screen runs its
    // blocking discovery round on this thread.
    let mut host = host_ctx.live_host.take().expect("live host");
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let worker = std::thread::spawn(move || {
        while !stop_thread.load(Ordering::Relaxed) {
            host.pump();
        }

        host
    });

    // The beacon itself: a raw packet-28 round against the discovery port.
    let discovered = max_net::discovery::discover_on(
        discovery,
        &[Ipv4Addr::LOCALHOST],
        Duration::from_millis(500),
    )
    .expect("discovery round");

    assert_eq!(discovered.len(), 1, "{discovered:?}");
    assert_eq!(discovered[0].host_name, "Commander");
    assert_eq!(discovered[0].port, port);
    assert_eq!(discovered[0].players, 1);

    let mut join_ctx = network_context(hash_config(), 0, discovery, "Guest");
    let mut join_screen = open_join_screen(&mut join_ctx);

    let Screen::NetworkMenu(form) = &join_screen else {
        panic!("Join Network Game must open the Multiplayer Setup Menu");
    };
    assert_eq!(form.mode, NetworkMenuMode::Join);
    assert_eq!(form.hosts.len(), 1, "the join list came from packet 28");
    assert_eq!(form.hosts[0].name, "Commander");
    assert_eq!(form.hosts[0].players, 1);
    assert_eq!(
        form.hosts[0]
            .endpoint
            .as_ref()
            .map(|endpoint| endpoint.port),
        Some(port)
    );

    // A click on the row runs 28 → 44 → 29 → 30 and shows the host's party: the
    // guest is seated in the free jar and `Ready` is enabled.
    click(
        &mut join_screen,
        &mut join_ctx,
        TEXT_WINDOW.ulx + 10,
        TEXT_WINDOW.uly + 2,
    );

    let Screen::NetworkMenu(form) = &join_screen else {
        panic!("the click must synchronise the lobby");
    };
    assert!(form.shows_party(), "the party view replaced the host list");
    assert!(form.ready_enabled(), "the guest is ready to enter");
    assert_eq!(form.player_team, Some(1), "the host holds jar 0");
    assert_eq!(form.slot_kind(0), TeamSlotKind::Remote);
    assert_eq!(form.slots[0].name, "Commander");
    assert_eq!(form.slots[1].name, "Guest");
    assert_eq!(form.settings, expected, "packet-30 settings of the host");
    assert_eq!(
        form.request
            .as_ref()
            .and_then(|request| request.endpoint.as_ref()),
        Some(&DirectEndpoint {
            host: Ipv4Addr::LOCALHOST.to_string(),
            port,
        })
    );

    stop.store(true, Ordering::Relaxed);
    host_ctx.live_host = Some(worker.join().expect("host worker"));
}

/// Both READY → the host's `Start` passes the oracle gate and the ordinary
/// network loop runs with the UI: one turn, zero desyncs, equal shared digests.
#[test]
fn both_ready_and_start_enter_the_ordinary_network_loop_from_the_screen() {
    let (port, discovery) = free_udp_port_pair();
    let mut host_ctx = network_context(hash_config(), port, discovery, "Commander");
    let mut host_screen = open_host_screen(&mut host_ctx);

    let mut host = host_ctx.live_host.take().expect("live host");
    let guest_config = hash_config();
    let guest_endpoint = DirectEndpoint {
        host: Ipv4Addr::LOCALHOST.to_string(),
        port,
    };
    let guest = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .build()
            .expect("guest runtime");
        let mut app = crate::App::new(guest_config);
        let options = NetworkOptions {
            endpoint: Some(guest_endpoint),
            max_turns: 1,
            lobby_timeout: Duration::from_secs(30),
            ..NetworkOptions::default()
        };

        runtime.block_on(run_network(&mut app, &options))
    });

    // Pump the host until the guest is seated and READY (its packet 35). The guest
    // thread blocks in `run_lobby` on packet 34 meanwhile.
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    loop {
        host.pump();

        if host.lobby_status().ready_players >= 2 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the guest did not become READY within 15 s (players={})",
            host.lobby_status().ready_players
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    host_ctx.live_host = Some(host);

    // The UI's own START gate (`IsAllowedToStartGame`) and the entry into the
    // match, exactly as the frame loop drives them.
    if let Screen::NetworkMenu(form) = &mut host_screen {
        host_ctx
            .live_host
            .as_ref()
            .expect("live host")
            .sync_form(form);
    }
    let Screen::NetworkMenu(form) = &host_screen else {
        panic!("host screen");
    };
    assert!(form.start_enabled(), "two READY players enable Start");
    assert!(form.is_allowed_to_start_game());

    let transition = key(&mut host_screen, &mut host_ctx, Key::Enter);

    assert_eq!(transition, Transition::None);
    let game = host_ctx.host_game.take().expect("lobby reached packet 34");
    assert_eq!(game.lobby().team_nodes, [10, 11, 0, 0]);
    // The host stays on the Multiplayer Setup Menu after `Start`: the session
    // sink replaces the screen with `InSession` on the first match frame
    // (`sinks.rs::begin_match_frame`), exactly like the guest. The start-phase
    // screens (`CargoMenu`, the landing map) are then rendered from their 1:1
    // picture instead of the native in-game HD frame.
    let Screen::NetworkMenu(form) = &host_screen else {
        panic!("the host must stay on the Multiplayer Setup Menu until the first match frame");
    };
    assert!(form.shows_party(), "the host keeps the party screen");

    // The host's own match (H3) — the same generic loop, one turn.
    let host_report = game.run_to_turn_limit(1, None).expect("host game loop");

    let guest_report = guest.join().expect("guest thread").expect("guest run");

    assert_eq!(host_report.desyncs, 0);
    assert_eq!(guest_report.desyncs, 0);
    assert!(
        host_report.shared.agrees(&guest_report.shared),
        "host and guest must share the final state digest: host {} guest {}",
        host_report.shared.to_line(),
        guest_report.shared.to_line()
    );
    assert!(host_report.turns_finished >= 1);
    assert!(guest_report.turns_finished >= 1);
}

/// `Load Hot Seat Game` opens the `LOADPIC` window in load-only hot-seat mode
/// (`menu.cpp:2407`, `saveloadmenu.cpp:310`).
#[test]
fn multiplayer_load_hot_seat_opens_the_save_load_window() {
    let (mut ctx, _log) = context(Vec::new(), None);
    let mut screen = Screen::MainMenu;

    char(&mut screen, &mut ctx, 'j');
    assert_eq!(screen, Screen::MultiplayerMenu);

    // `Shift+L` (`menu.cpp:2377`).
    char(&mut screen, &mut ctx, 'l');
    let Screen::SaveLoad { menu, .. } = &screen else {
        panic!("Load Hot Seat Game must open SaveLoad, got {screen:?}");
    };
    assert_eq!(menu.mode, crate::saveload::SaveLoadMode::Load);
    assert_eq!(menu.category, MissionCategory::HotSeat);
    assert_eq!(menu.mode.title(), "Load Menu");

    // `Cancel` (`MNUBTN4U`, r_value 1000) returns to the Multiplayer Menu.
    key(&mut screen, &mut ctx, Key::Escape);
    assert_eq!(screen, Screen::MultiplayerMenu);
}

/// A chosen in-use slot returns the V70 path for the driver to load
/// (`Transition::LoadSave`, `GAME_STATE_10_LOAD_GAME`).
#[test]
fn save_load_screen_returns_the_chosen_slot_path() {
    let (mut ctx, _log) = context(Vec::new(), None);
    let mut menu = crate::saveload::SaveLoadMenu::new(
        crate::saveload::SaveLoadMode::Load,
        MissionCategory::HotSeat,
        std::path::PathBuf::from("."),
    );
    menu.slots[0].in_use = true;
    menu.slots[0].path = std::path::PathBuf::from("save1.hot");
    menu.selected = Some(0);

    let mut screen = Screen::SaveLoad {
        menu: Box::new(menu),
        origin: Box::new(Screen::MultiplayerMenu),
        purpose: SaveLoadPurpose::LoadGame(Box::new(LocalSetup {
            hot_seat: true,
            ..LocalSetup::default()
        })),
    };

    let transition = key(&mut screen, &mut ctx, Key::Enter);

    assert_eq!(
        transition,
        Transition::LoadSave {
            path: std::path::PathBuf::from("save1.hot"),
            setup: Box::new(LocalSetup {
                hot_seat: true,
                ..LocalSetup::default()
            }),
        }
    );
}
