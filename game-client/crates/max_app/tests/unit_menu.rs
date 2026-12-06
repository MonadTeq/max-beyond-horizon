//! Selected unit command menu (C++ `GameManager_PopupButtons`): the trigger
//! by a repeated click, the item composition by type, modality, `Esc` and calls
//! of the existing handlers.
//!
//! The tests use real frames (`Assets`/`.WRL`), require the game data next to the
//! repository — like `move_input.rs` and `tests/app.rs`.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::LocalSetup;
use max_app::pregame::{PreGameFlow, PreGameStage};
use max_app::setup::GameSetupForm;
use max_app::ui::Key;
use max_app::unitmenu::{self, ItemId};
use max_app::{handle_session_input, App, AppConfig, InputEvent, Transition};
use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_render::layout::MAIN_MAP;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// One human RED team, the rest — AI/empty.
fn single_human() -> LocalSetup {
    let mut setup = LocalSetup::default();
    setup.world = 0;
    setup.team_types = [
        TeamKind::Player,
        TeamKind::Computer,
        TeamKind::None,
        TeamKind::None,
    ];
    setup
}

fn app_with_assets() -> Option<App> {
    let max_res = repo_path("origins/max-original/MAX.RES");
    let color_pal = repo_path("origins/max-original/COLOR.PAL");
    let patches = repo_path("tests/fixtures/assets/PATCHES.RES");

    if !max_res.is_file() || !color_pal.is_file() || !patches.is_file() {
        eprintln!("unit_menu: нет данных — нет данных игры рядом с репозиторием");
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(repo_path("origins/max-original"))
        .with_assets_dir(repo_path("tests/fixtures/assets"));
    let mut app = App::new(config);
    app.init_assets().expect("ассеты игры");

    Some(app)
}

/// A match through the real start phases: mobilization → landing → `InGame`.
fn game_app() -> Option<App> {
    let world_dir = repo_path("origins/max-original");

    if !world_dir.join("SNOW_1.WRL").is_file() {
        eprintln!("unit_menu: нет данных — нет SNOW_1.WRL");
        return None;
    }

    let mut flow = PreGameFlow::start(GameSetupForm::default(), single_human(), &world_dir);
    assert!(matches!(flow.stage, PreGameStage::Mobilize(_)));
    flow.commit_mobilization();
    assert!(matches!(flow.stage, PreGameStage::Landing(_)));
    flow.commit_landing();

    let config = flow.setup.new_game_config();
    let surface =
        max_app::landing::LandingScreen::load_surface(0, &world_dir).expect("WRL-поверхность");

    let mut app = app_with_assets()?;
    app.new_game_on_surface(&config, &surface);
    app.tick();

    Some(app)
}

/// A free cell next to the RED mine.
fn free_grid(app: &App) -> Point {
    for radius in 1..6 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let grid = Point::new(22 + dx, 22 + dy);

                if app.state_ref().units_at(grid).is_empty()
                    && app.state_ref().map().surface_at(grid.x, grid.y).bits()
                        & max_core::enums::Surface::LAND.bits()
                        != 0
                {
                    return grid;
                }
            }
        }
    }

    Point::new(23, 23)
}

/// Adds a RED unit to a free cell and puts the camera on it.
fn spawn(app: &mut App, unit_type: UnitType) -> UnitId {
    let grid = free_grid(app);
    let flags = max_core::access::unit_type_flags(unit_type);
    let id = app
        .universe_mut()
        .spawn_unit(unit_type, TeamId::RED, grid, flags)
        .expect("юнит появился");

    app.viewport_mut().center_on_grid(grid.x, grid.y);
    id
}

/// A RED unit in a cell with a free 2×2 around it (for a building order:
/// the site is bound to the builder, `UnitsManager_IssueBuildOrder`).
fn spawn_with_free_2x2(app: &mut App, unit_type: UnitType) -> UnitId {
    let land = max_core::enums::Surface::LAND.bits();
    let free = |app: &App, cell: Point| {
        app.state_ref().units_at(cell).is_empty()
            && app.state_ref().map().surface_at(cell.x, cell.y).bits() & land != 0
    };
    let mut spot = Point::new(30, 30);

    'search: for radius in 1..12 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let grid = Point::new(22 + dx, 22 + dy);
                let clear =
                    (0..2).all(|y| (0..2).all(|x| free(app, Point::new(grid.x + x, grid.y + y))));

                if clear {
                    spot = grid;
                    break 'search;
                }
            }
        }
    }

    let flags = max_core::access::unit_type_flags(unit_type);
    let id = app
        .universe_mut()
        .spawn_unit(unit_type, TeamId::RED, spot, flags)
        .expect("юнит появился");

    app.viewport_mut().center_on_grid(spot.x, spot.y);
    id
}

/// Screen point of the cell center (640×480 frame with chrome).
fn screen_point(app: &App, grid: Point) -> (i32, i32) {
    let (x, y) = max_app::hud::tile_center(&app.map_viewport(), grid);

    (x + MAIN_MAP.ulx, y + MAIN_MAP.uly)
}

fn click(app: &mut App, point: (i32, i32)) -> Transition {
    let _ = handle_session_input(app, InputEvent::MouseClick(point.0, point.1));

    handle_session_input(app, InputEvent::MouseRelease(point.0, point.1))
}

fn key(app: &mut App, key: Key) -> Transition {
    handle_session_input(app, InputEvent::Key(key))
}

/// Double click on the unit (selection + repeated click = menu) through input.
///
/// The selection is cleared beforehand: after a menu item the unit remains selected, and
/// a single click on it would open the menu again (as in C++).
fn open_menu(app: &mut App, id: UnitId) {
    app.close_unit_menu();
    app.hud_mut().select(None);
    app.hud_mut().cursor_mode = 0;
    app.hud_mut().enter_mode = false;

    let grid = app.state_ref().unit(id).expect("юнит").grid;
    let point = screen_point(app, grid);
    let _ = click(app, point);
    assert_eq!(app.hud().selected, Some(id), "первый клик выделяет юнита");

    let _ = click(app, point);
    assert!(app.unit_menu().is_some(), "повторный клик открывает меню");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn repeat_click_on_selected_unit_opens_menu() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let id = spawn(&mut app, UnitType::Tank);
    let grid = app.state_ref().unit(id).expect("танк").grid;
    let point = screen_point(&app, grid);

    // The first click — selection only (like C++ `GameManager_ClickUnit` with unit1 != unit2).
    let _ = click(&mut app, point);
    assert_eq!(app.hud().selected, Some(id));
    assert!(app.unit_menu().is_none(), "первый клик меню не открывает");

    // The second click on the same unit — the command menu.
    let _ = click(&mut app, point);
    let menu = app.unit_menu().expect("меню открыто повторным кликом");
    assert_eq!(menu.unit, id);
    assert!(!menu.items.is_empty());
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn menu_items_follow_unit_type() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    // Tank: `attack` (not ported) → `enter` → `sentry` → `Done`.
    let tank = spawn(&mut app, UnitType::Tank);
    open_menu(&mut app, tank);

    let menu = app.unit_menu().expect("меню танка");
    let ids: Vec<ItemId> = menu.items.iter().map(|item| item.id).collect();

    assert!(ids.contains(&ItemId::Sentry), "танк умеет sentry");
    assert!(ids.contains(&ItemId::Enter));
    assert!(ids.contains(&ItemId::Done));
    assert!(!ids.contains(&ItemId::Build), "танк не строит");
    assert!(!ids.contains(&ItemId::Load));

    let _ = key(&mut app, Key::Escape);

    // Builder: `Build` as the first item.
    let builder = spawn(&mut app, UnitType::Constructor);
    open_menu(&mut app, builder);
    let menu = app.unit_menu().expect("меню строителя");
    assert_eq!(menu.items[0].id, ItemId::Build);
    assert!(menu.items[0].enabled);
    let _ = key(&mut app, Key::Escape);

    // Transport: `load` (cursor mode 7) and `activate`; the latter is registered
    // unconditionally (`UnitsManager_Popup_InitRepairShops`,
    // `units_manager.cpp:1022-1033`) and opens the `RepairShopMenu` slot list.
    let transport = spawn(&mut app, UnitType::ArmouredPersonnelCarrier);
    open_menu(&mut app, transport);
    let menu = app.unit_menu().expect("меню транспорта");
    let load = menu
        .index_of(ItemId::Load)
        .map(|index| &menu.items[index])
        .expect("load у транспорта");
    assert!(load.enabled, "погрузка — тумблер курсорного режима 7");
    let activate = menu
        .index_of(ItemId::Activate)
        .map(|index| &menu.items[index])
        .expect("activate у транспорта");
    assert!(
        activate.enabled,
        "activate у транспорта всегда зарегистрирован, как в C++"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn escape_closes_menu_and_does_not_leave_session() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let tank = spawn(&mut app, UnitType::Tank);
    open_menu(&mut app, tank);

    let transition = key(&mut app, Key::Escape);
    assert_eq!(
        transition,
        Transition::None,
        "первый Esc закрывает только меню"
    );
    assert!(app.unit_menu().is_none());
    assert_eq!(app.hud().selected, Some(tank), "выделение сохраняется");

    // A second Esc — the usual session behavior (clear the selection).
    let _ = key(&mut app, Key::Escape);
    assert_eq!(app.hud().selected, None);
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn menu_is_modal_for_the_map() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let tank = spawn(&mut app, UnitType::Tank);
    let other = spawn(&mut app, UnitType::Scout);
    open_menu(&mut app, tank);

    // A click on another own unit: the menu closes, the selection does not change,
    // no orders appeared (C++: the popup is modal for the map).
    let point = screen_point(&app, app.state_ref().unit(other).expect("scout").grid);
    let _ = click(&mut app, point);

    assert!(app.unit_menu().is_none(), "клик вне меню закрывает его");
    assert_eq!(app.hud().selected, Some(tank), "карта приказ не получила");
    assert!(app.hud().pending.is_empty(), "приказов нет");

    // And a repeated click on the tank opens the menu again (does not re-select).
    open_menu(&mut app, tank);
    assert!(app.unit_menu().is_some());
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hotkey_and_click_activate_sentry() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let tank = spawn(&mut app, UnitType::Tank);
    open_menu(&mut app, tank);

    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Sentry))
        .expect("sentry в меню");
    let rect = app.unit_menu().expect("меню").button_rect(index);

    // A click on the item button — like a real mouse.
    let _ = click(
        &mut app,
        (rect.ulx + rect.width / 2, rect.uly + rect.height / 2),
    );

    assert!(app.unit_menu().is_none(), "пункт закрывает меню");
    let unit = app.state_ref().unit(tank).expect("танк");
    assert_eq!(unit.orders, UnitOrder::Sentry);
    assert_eq!(unit.state, UnitOrderState::ExecutingOrder);

    // Reopening: the `sentry` item is pressed (`state[i]` in C++).
    open_menu(&mut app, tank);
    let menu = app.unit_menu().expect("меню");
    let sentry = &menu.items[menu.index_of(ItemId::Sentry).expect("sentry")];
    assert!(sentry.pressed, "sentry уже включён — нажатый вид");

    // The '8' hotkey clears sentry (`ORDER_AWAIT`).
    let _ = key(&mut app, Key::Char('8'));
    assert_eq!(
        app.state_ref().unit(tank).expect("танк").orders,
        UnitOrder::Await
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn build_item_opens_build_menu() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let builder = spawn(&mut app, UnitType::Constructor);
    open_menu(&mut app, builder);

    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Build))
        .expect("Build в меню");
    let rect = app.unit_menu().expect("меню").button_rect(index);
    let _ = click(&mut app, (rect.ulx + 1, rect.uly + 1));

    assert!(app.unit_menu().is_none(), "меню закрылось");
    assert!(app.build_menu().is_some(), "Build открыл BuildMenu");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn disabled_item_does_not_act() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    // The `enabled` guard of `activate_unit_menu_item` (C++: a button without a
    // handler). The oracle registers no item in that state any more (every
    // repair shop opens the `RepairShopMenu`), so the guard is covered by
    // disabling an item by hand.
    let depot = spawn(&mut app, UnitType::Depot);
    app.hud_mut().select(Some(depot));
    assert!(app.open_unit_menu(), "меню депо открывается");

    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Activate))
        .expect("activate в меню");
    {
        let menu = app.unit_menu_mut().expect("меню");
        menu.items[index].enabled = false;
        menu.items[index].note = "disabled for the test";
    }
    let rect = app.unit_menu().expect("меню").button_rect(index);
    let _ = click(&mut app, (rect.ulx + 1, rect.uly + 1));

    assert!(
        app.unit_menu().is_some(),
        "отключённый пункт не закрывает меню и не срабатывает"
    );
    assert!(app.repair_shop().is_none(), "экран не открылся");
    assert!(app.hud().pending.is_empty());
}

/// A repair-shop **building** (`DEPOT`) opens the same slot list; the item is
/// live (`UnitsManager_Popup_InitRepairShops`) and an empty hold gives an empty
/// list (the oracle opens `RepairShopMenu` regardless of the slot count).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn depot_activate_opens_the_repair_shop_list() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let depot = spawn(&mut app, UnitType::Depot);
    open_menu(&mut app, depot);

    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Activate))
        .expect("activate в меню депо");
    assert!(app.unit_menu().expect("меню").items[index].enabled);

    let rect = app.unit_menu().expect("меню").button_rect(index);
    let _ = click(&mut app, (rect.ulx + 1, rect.uly + 1));

    assert!(app.unit_menu().is_none(), "меню команд закрылось");
    let menu = app.repair_shop().expect("RepairShopMenu депо");
    assert_eq!(menu.shop, depot);
    assert!(menu.units.is_empty(), "пустой склад — пустой список слотов");
    assert_eq!(
        menu.slots_per_screen,
        max_app::repairshopmenu::SLOTS_PER_SCREEN
    );

    // `Done`/`Esc` close the screen without an order.
    let _ = key(&mut app, Key::Escape);
    assert!(app.repair_shop().is_none());
    assert!(app.hud().pending.is_empty());
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn builder_stop_cancels_the_build_and_build_returns() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let builder = spawn_with_free_2x2(&mut app, UnitType::Constructor);

    // Building order: command menu → Build → `BuildMenu` → Done (like a player).
    open_menu(&mut app, builder);
    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Build))
        .expect("Build в меню");
    let rect = app.unit_menu().expect("меню").button_rect(index);
    let _ = click(&mut app, (rect.ulx + 1, rect.uly + 1));
    assert!(app.build_menu().is_some(), "BuildMenu открылся");

    let ordered = app.build_menu_select(0)
        && app
            .commit_build_menu(max_app::SessionChannel::Local)
            .is_some();
    assert!(ordered, "заказ постройки применён");
    // A building for a mobile builder (`MobileBuildMenu::Build`): `Done` freezes
    // the builder with `ORDER_BUILD`/`ORDER_STATE_SELECT_SITE` and opens the site
    // selection; the site cell goes with the confirmation (`GameManager_PathBuild`).
    assert!(
        app.build_site().is_some(),
        "после Done открыт режим выбора места"
    );
    assert!(
        app.confirm_build_site(max_app::SessionChannel::Local)
            .is_some(),
        "клетка строителя подтверждена"
    );
    app.flush_orders();
    assert_eq!(
        app.state_ref().unit(builder).expect("строитель").orders,
        UnitOrder::Build,
        "строитель в приказе Build"
    );

    // During construction the menu has only `stop` (like C++).
    open_menu(&mut app, builder);
    assert!(
        app.unit_menu()
            .and_then(|menu| menu.index_of(ItemId::Build))
            .is_none(),
        "во время стройки пункт Build заменён на stop"
    );
    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::StopBuild))
        .expect("stop во время стройки");
    assert!(
        app.unit_menu().expect("меню").items[index].enabled,
        "stop включён — иначе строитель навсегда остаётся без действий"
    );
    // The repeated click that opened the menu drew the builder status message.
    let hint = app.hud().hint.clone().unwrap_or_default();
    assert!(
        hint.contains("Currently building:"),
        "перед stop показана подсказка о стройке: {hint:?}"
    );
    let rect = app.unit_menu().expect("меню").button_rect(index);
    let _ = click(&mut app, (rect.ulx + 1, rect.uly + 1));
    app.flush_orders();
    // `GameManager_SelectBuildSite` clears the message box before it starts the
    // cancel, so the hint does not survive the click.
    assert!(
        app.hud().hint.is_none(),
        "stop: подсказка о стройке снята вместе с площадкой, осталось {:?}",
        app.hud().hint
    );
    // `CancelBuilding` is executed by the order processor on the next tick
    // (`UnitsManager_ProcessOrderBuild` → `ORDER_STATE_BUILD_CANCEL`). The CONSTRCT
    // branch (`unitinfo.cpp:4280-4286`) starts the tape drive-back first.
    app.tick();
    {
        let unit = app.state_ref().unit(builder).expect("строитель");
        assert_eq!(
            (unit.orders, unit.state),
            (
                UnitOrder::AwaitTapePositioning,
                UnitOrderState::TapePositioningDeinit
            ),
            "CancelBuilding → ORDER_AWAIT_TAPE_POSITIONING/DEINIT"
        );
    }

    // DEINIT → LEAVE (4 × 8 px) → RestoreOrders.
    for _ in 0..10 {
        if app.state_ref().unit(builder).expect("строитель").orders == UnitOrder::Await {
            break;
        }
        app.tick();
    }

    let unit = app.state_ref().unit(builder).expect("строитель");
    assert_eq!(
        unit.orders,
        UnitOrder::Await,
        "CancelBuilding вернул строителя в Await после съезда"
    );
    assert!(unit.build_list.is_empty(), "очередь постройки очищена");
    assert_eq!(unit.build_time, 0, "срок постройки сброшен");
    assert!(
        app.hud().hint.is_none(),
        "после съезда (DEINIT/LEAVE) подсказки о стройке нет"
    );

    // The builder can build again: `Build` returned to the menu and is enabled.
    open_menu(&mut app, builder);
    let build = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Build))
        .map(|index| app.unit_menu().expect("меню").items[index].clone())
        .expect("Build снова в меню");
    assert!(build.enabled, "Build снова включён");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn frame_shows_menu_over_map() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let tank = spawn(&mut app, UnitType::Tank);
    let before = app.render_frame();
    open_menu(&mut app, tank);

    let rect = app.unit_menu().expect("меню").rect;
    let after = app.render_frame();
    let mut changed = 0;

    for y in rect.uly..rect.lry() {
        for x in rect.ulx..rect.lrx() {
            if before.get(x, y) != after.get(x, y) {
                changed += 1;
            }
        }
    }

    assert!(
        changed > rect.width * rect.height / 4,
        "меню занимает заметную часть своего прямоугольника (изменилось {changed} пикселей)"
    );
}

#[test]
fn unit_menu_actions_are_orders_on_the_wire() {
    // Menu orders go the same way as the others (packet 08): we check
    // the C++ processor levels (`Remote_Init`).
    use max_core::enums::{UnitOrder, UnitOrderState};
    use max_core::input::PayloadLevel;

    assert_eq!(
        PayloadLevel::for_order(UnitOrder::Sentry),
        PayloadLevel::P1,
        "sentry — процессор P1"
    );
    assert_eq!(
        PayloadLevel::for_order(UnitOrder::Await),
        PayloadLevel::P3,
        "stop/done — ORDER_AWAIT, P3"
    );
    assert_eq!(
        PayloadLevel::for_order(UnitOrder::Upgrade),
        PayloadLevel::P2,
        "upgrade — P2 (родитель = сам юнит)"
    );
    assert_eq!(
        PayloadLevel::for_order(UnitOrder::Repair),
        PayloadLevel::P2,
        "repair — P2 (родитель = цель)"
    );
    assert_eq!(PayloadLevel::for_order(UnitOrder::Reload), PayloadLevel::P2);
    assert_eq!(
        PayloadLevel::for_order(UnitOrder::MoveToUnit),
        PayloadLevel::P3,
        "enter — MOVE_TO_UNIT, P3"
    );
    assert_eq!(
        PayloadLevel::for_order(UnitOrder::LayMine),
        PayloadLevel::P1
    );
    assert_eq!(
        PayloadLevel::for_order(UnitOrder::Transfer),
        PayloadLevel::P3,
        "x-fer: ORDER_TRANSFER — пакет 08/P3 (parent_unit, transfer_cargo)"
    );
    let _ = UnitOrderState::Init;
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn cursor_mode_repairs_own_unit() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let repair = spawn(&mut app, UnitType::RepairUnit);
    app.universe_mut().unit_mut(repair).expect("repair").storage = 2;
    let tank = spawn(&mut app, UnitType::Tank);

    open_menu(&mut app, repair);
    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Repair))
        .expect("repair в меню");
    let rect = app.unit_menu().expect("меню").button_rect(index);
    let _ = click(&mut app, (rect.ulx + 1, rect.uly + 1));

    assert_eq!(app.hud().cursor_mode, unitmenu::CURSOR_REPAIR);

    // A click on an own tank — the `ORDER_REPAIR` order with the tank as parent.
    let point = screen_point(&app, app.state_ref().unit(tank).expect("танк").grid);
    let _ = click(&mut app, point);

    let unit = app.state_ref().unit(repair).expect("repair");
    assert_eq!(unit.orders, UnitOrder::Repair);
    assert_eq!(unit.parent_unit, Some(tank));
    // C++ does not reset `unit->cursor` after a click — the mode remains until
    // the player turns it off with a menu item (or changes the selection).
    assert_eq!(app.hud().cursor_mode, unitmenu::CURSOR_REPAIR);

    // The menu item turns the mode off (C++ `cursor = 0`): the unit is still selected,
    // so a single click on it opens the menu again.
    let repair_grid = app.state_ref().unit(repair).expect("repair").grid;
    let point = screen_point(&app, repair_grid);
    let _ = click(&mut app, point);
    assert!(app.unit_menu().is_some(), "меню открылось повторным кликом");

    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Repair))
        .expect("repair в меню");
    let rect = app.unit_menu().expect("меню").button_rect(index);
    let _ = click(&mut app, (rect.ulx + 1, rect.uly + 1));
    assert_eq!(app.hud().cursor_mode, 0, "повторный пункт выключает режим");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn enter_mode_moves_to_unit() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let tank = spawn(&mut app, UnitType::Tank);
    let transport = spawn(&mut app, UnitType::ArmouredPersonnelCarrier);

    open_menu(&mut app, tank);
    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Enter))
        .expect("enter в меню");
    let rect = app.unit_menu().expect("меню").button_rect(index);
    let _ = click(&mut app, (rect.ulx + 1, rect.uly + 1));

    assert!(app.hud().enter_mode, "enter включил режим посадки");

    let transport_grid = app.state_ref().unit(transport).expect("транспорт").grid;
    let point = screen_point(&app, transport_grid);
    let _ = click(&mut app, point);

    let unit = app.state_ref().unit(tank).expect("танк");
    assert_eq!(unit.orders, UnitOrder::MoveToUnit);
    assert_eq!(app.state_ref().order_data(tank).move_to, transport_grid);
    assert!(
        !app.hud().enter_mode,
        "C++ сбрасывает enter_mode после клика"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn done_item_deselects_and_keeps_game_running() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let tank = spawn(&mut app, UnitType::Tank);
    open_menu(&mut app, tank);

    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Done))
        .expect("Done в меню");
    let rect = app.unit_menu().expect("меню").button_rect(index);
    let transition = click(&mut app, (rect.ulx + 1, rect.uly + 1));

    assert_eq!(transition, Transition::None);
    assert!(app.unit_menu().is_none(), "пункт закрывает меню");
    assert_eq!(
        app.hud().selected,
        None,
        "C++ `UnitsManager_PerformAction` снимает выделение (`auto_select`)"
    );
}
