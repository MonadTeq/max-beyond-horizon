//! `RepairShopMenu` — the slot list that lets the player choose **which**
//! stored unit leaves a transport or a repair-shop building.
//!
//! Manual-run defect: `activate` released the first stored unit automatically,
//! with no way to pick another one. Oracle: `UnitsManager_Popup_InitRepairShops`
//! (`units_manager.cpp:1022-1033`) → `RepairShopMenu_Menu` → the per-slot
//! `RepairShopSlot_OnClick_Activate` (`repairshopmenu.cpp:737-745`) →
//! `RepairShopMenu::Activate` (`:661-690`).
//!
//! The whole chain goes through the player's path: the command menu item, the
//! slot list, the slot button, the selection of the stored unit and the map
//! click that gives the container `ORDER_ACTIVATE`.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::LocalSetup;
use max_app::pregame::{PreGameFlow, PreGameStage};
use max_app::unitmenu::{self, ItemId};
use max_app::{handle_session_input, App, AppConfig, InputEvent};
use max_assets::image::BigImage;
use max_core::enums::{UnitOrder, UnitType};
use max_core::geo::{Point, DIRECTION_OFFSETS};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::unit_values::{ATTRIB_AMMO, ATTRIB_HITS};
use max_render::buffer::Rgba;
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

/// A match through the real start phases: mobilization → landing → `InGame`.
fn game_app() -> Option<App> {
    let world_dir = repo_path("origins/max-original");

    if !world_dir.join("SNOW_1.WRL").is_file() || !world_dir.join("MAX.RES").is_file() {
        eprintln!("repair_shop_menu: нет данных — нет данных игры рядом с репозиторием");
        return None;
    }

    let mut flow = PreGameFlow::start(
        max_app::setup::GameSetupForm::default(),
        single_human(),
        &world_dir,
    );
    assert!(matches!(flow.stage, PreGameStage::Mobilize(_)));
    flow.commit_mobilization();
    assert!(matches!(flow.stage, PreGameStage::Landing(_)));
    flow.commit_landing();

    let config = flow.setup.new_game_config();
    let surface =
        max_app::landing::LandingScreen::load_surface(0, &world_dir).expect("WRL-поверхность");

    let mut app = App::new(
        AppConfig::default()
            .with_data_dir(repo_path("origins/max-original"))
            .with_assets_dir(repo_path("tests/fixtures/assets")),
    );
    if app.init_assets().is_err() {
        eprintln!("repair_shop_menu: нет данных — ассеты игры недоступны");
        return None;
    }

    app.new_game_on_surface(&config, &surface);
    app.tick();

    Some(app)
}

/// A free land cell and a free land neighbour next to the RED mine.
fn free_land_pair(app: &App) -> (Point, Point) {
    let land = max_core::enums::Surface::LAND.bits();
    let free = |grid: Point| {
        app.state_ref().units_at(grid).is_empty()
            && app.state_ref().map().surface_at(grid.x, grid.y).bits() & land != 0
    };

    for radius in 1..10 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let grid = Point::new(22 + dx, 22 + dy);

                if !free(grid) {
                    continue;
                }

                for step in DIRECTION_OFFSETS {
                    let neighbour = Point::new(grid.x + step.x, grid.y + step.y);

                    if free(neighbour) {
                        return (grid, neighbour);
                    }
                }
            }
        }
    }

    (Point::new(23, 23), Point::new(24, 23))
}

/// Screen point of the cell center (640×480 frame with chrome).
fn screen_point(app: &App, grid: Point) -> (i32, i32) {
    let (x, y) = max_app::hud::tile_center(&app.map_viewport(), grid);

    (x + MAIN_MAP.ulx, y + MAIN_MAP.uly)
}

fn click(app: &mut App, point: (i32, i32)) {
    let _ = handle_session_input(app, InputEvent::MouseClick(point.0, point.1));
    let _ = handle_session_input(app, InputEvent::MouseRelease(point.0, point.1));
}

/// Adds a RED unit to a cell.
fn spawn_at(app: &mut App, unit_type: UnitType, grid: Point) -> UnitId {
    let flags = max_core::access::unit_type_flags(unit_type);
    app.universe_mut()
        .spawn_unit(unit_type, TeamId::RED, grid, flags)
        .expect("юнит появился")
}

/// The hold state `UnitInfo::ProcessLoading` leaves behind: the passenger is
/// `ORDER_IDLE`/`STORE`, its parent is the carrier, and `storage` counts it.
fn store_passenger(app: &mut App, carrier: UnitId, passenger: UnitId) {
    {
        let cargo = app.universe_mut().unit_mut(passenger).expect("пассажир");
        cargo.orders = UnitOrder::Idle;
        cargo.state = max_core::enums::UnitOrderState::Store;
        cargo.parent_unit = Some(carrier);
    }
    let bays = app
        .state_ref()
        .unit_ids_in_order()
        .iter()
        .filter(|id| {
            app.state_ref().unit(**id).is_some_and(|unit| {
                unit.parent_unit == Some(carrier) && unit.orders == UnitOrder::Idle
            })
        })
        .count() as i16;
    app.universe_mut()
        .unit_mut(carrier)
        .expect("транспорт")
        .storage = bays;
}

/// A free 2×2 land area (a building footprint), searched around the RED mine.
fn free_2x2(app: &App) -> Point {
    let land = max_core::enums::Surface::LAND.bits();
    let free = |cell: Point| {
        app.state_ref().units_at(cell).is_empty()
            && app.state_ref().map().surface_at(cell.x, cell.y).bits() & land != 0
    };

    for radius in 1..12 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let grid = Point::new(22 + dx, 22 + dy);

                if (0..2).all(|y| (0..2).all(|x| free(Point::new(grid.x + x, grid.y + y)))) {
                    return grid;
                }
            }
        }
    }

    Point::new(30, 30)
}

/// Opens the command menu of the container and presses `activate`; the slot
/// list of the hold opens.
fn open_slot_list(app: &mut App, container: UnitId) {
    app.hud_mut().select(Some(container));
    assert!(app.open_unit_menu(), "меню контейнера открывается");

    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Activate))
        .expect("activate у контейнера");
    assert!(
        app.unit_menu().expect("меню").items[index].enabled,
        "activate открывает RepairShopMenu"
    );

    let rect = app.unit_menu().expect("меню").button_rect(index);
    click(app, (rect.ulx + 1, rect.uly + 1));

    assert!(app.unit_menu().is_none(), "меню команд закрылось");
    assert!(
        app.repair_shop().is_some(),
        "`RepairShopMenu_Menu` — экран списка хранимых юнитов"
    );
}

/// The defect itself: with two stored units the second slot releases exactly
/// the unit that was loaded **first** (the list head is the most recent one),
/// not "the first one" blindly.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_slot_button_releases_the_chosen_stored_unit() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let (carrier_grid, drop) = free_land_pair(&app);
    let carrier = spawn_at(&mut app, UnitType::ArmouredPersonnelCarrier, carrier_grid);
    let loaded_first = spawn_at(
        &mut app,
        UnitType::Infantry,
        Point::new(drop.x + 2, drop.y + 2),
    );
    let loaded_second = spawn_at(
        &mut app,
        UnitType::Infantry,
        Point::new(drop.x + 3, drop.y + 2),
    );

    store_passenger(&mut app, carrier, loaded_first);
    store_passenger(&mut app, carrier, loaded_second);

    app.viewport_mut()
        .center_on_grid(carrier_grid.x, carrier_grid.y);

    open_slot_list(&mut app, carrier);

    let order = {
        let menu = app.repair_shop().expect("список слотов");
        assert_eq!(menu.shop, carrier);
        assert_eq!(menu.units.len(), 2, "оба юнита в списке");

        // `Access_IsHeldByUnit` order: the list is `PushFront`-ed, so the unit
        // loaded last is slot 0 and the first loaded one is slot 1.
        assert_eq!(menu.units[0], loaded_second);
        assert_eq!(menu.units[1], loaded_first);
        menu.activate_rect(1)
    };

    // `RepairShopSlot_OnClick_Activate` for the **second** slot.
    click(&mut app, (order.ulx + 1, order.uly + 1));

    assert!(
        app.repair_shop().is_none(),
        "выбор слота закрывает экран (`Deinit` в начале `Activate`)"
    );
    assert_eq!(
        app.hud().selected,
        Some(loaded_first),
        "выбран именно тот юнит, чей слот нажали"
    );
    assert_eq!(
        app.hud().hint.as_deref(),
        Some(unitmenu::SELECT_DROP_SQUARE),
        "`_(755b)` — укажите клетку высадки"
    );

    // A click on a free neighbour gives the carrier `ORDER_ACTIVATE`.
    let point = screen_point(&app, drop);
    click(&mut app, point);

    assert_eq!(
        app.state_ref().unit(carrier).expect("транспорт").orders,
        UnitOrder::Activate,
        "приказ выгрузки получил транспорт"
    );
    assert_eq!(
        app.state_ref()
            .unit(carrier)
            .expect("транспорт")
            .parent_unit,
        Some(loaded_first),
        "выгружается выбранный юнит"
    );

    let mut unloaded = false;
    for _ in 0..16 {
        app.tick();
        unloaded |= app
            .state_ref()
            .unit(loaded_first)
            .is_some_and(|unit| unit.orders == UnitOrder::Await);
        if unloaded {
            break;
        }
    }

    assert!(unloaded, "выбранный юнит покинул трюм");
    assert_eq!(app.state_ref().unit(loaded_first).expect("юнит").grid, drop);
    assert_eq!(
        app.state_ref().unit(carrier).expect("транспорт").storage,
        1,
        "вторая единица груза осталась в трюме"
    );
    assert_eq!(
        app.state_ref()
            .unit(loaded_second)
            .expect("второй юнит")
            .parent_unit,
        Some(carrier),
        "другой хранимый юнит не тронут"
    );
}

/// The screen is modal: a click on the map does not give an order, `Done`/`Esc`
/// closes it and keeps the container selected (`GameManager_EnableMainMenu`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_slot_list_is_modal_and_done_keeps_the_selection() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let (carrier_grid, _drop) = free_land_pair(&app);
    let carrier = spawn_at(&mut app, UnitType::ArmouredPersonnelCarrier, carrier_grid);
    let cargo = spawn_at(
        &mut app,
        UnitType::Infantry,
        Point::new(carrier_grid.x + 3, carrier_grid.y),
    );
    store_passenger(&mut app, carrier, cargo);

    app.viewport_mut()
        .center_on_grid(carrier_grid.x, carrier_grid.y);

    open_slot_list(&mut app, carrier);

    // A click on the map (outside the screen buttons) — no order, the screen stays.
    let (x, y) = screen_point(&app, Point::new(carrier_grid.x + 1, carrier_grid.y + 1));
    click(&mut app, (x, y));

    assert!(
        app.repair_shop().is_some(),
        "клик по карте не закрывает экран"
    );
    assert!(app.hud().pending.is_empty(), "приказов нет");
    assert_eq!(
        app.state_ref().unit(carrier).expect("транспорт").orders,
        UnitOrder::Await
    );

    // `RepairShopMenu_OnClick_Done`: the screen closes, the selection stays.
    let done = max_app::repairshopmenu::DONE_RECT;
    click(&mut app, (done.ulx + 1, done.uly + 1));

    assert!(app.repair_shop().is_none());
    assert_eq!(app.hud().selected, Some(carrier));
    assert!(app.hud().pending.is_empty());
}

/// `BARRACKS`/`DEPOT`/`HANGAR`/`DOCK` use the same slot list
/// (`UnitsManager_Popup_InitRepairShops`), and a `HANGAR` has four slots.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hangar_lists_its_stored_aircraft_in_four_slots() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    // A 2×2 building needs a free area.
    let grid = free_2x2(&app);
    let hangar = spawn_at(&mut app, UnitType::Hangar, grid);
    let fighter = spawn_at(
        &mut app,
        UnitType::Fighter,
        Point::new(grid.x + 3, grid.y + 3),
    );
    let bomber = spawn_at(
        &mut app,
        UnitType::Bomber,
        Point::new(grid.x + 4, grid.y + 3),
    );

    store_passenger(&mut app, hangar, fighter);
    store_passenger(&mut app, hangar, bomber);

    app.viewport_mut().center_on_grid(grid.x, grid.y);

    open_slot_list(&mut app, hangar);

    let menu = app.repair_shop().expect("список слотов ангара");
    assert!(menu.is_hangar);
    assert_eq!(
        menu.slots_per_screen,
        max_app::repairshopmenu::HANGAR_SLOTS_PER_SCREEN
    );
    assert_eq!(menu.units.len(), 2);
    // The second slot (index 1) is the first loaded aircraft (Bomber).
    assert_eq!(menu.units[1], bomber);

    let rect = menu.activate_rect(1);
    click(&mut app, (rect.ulx + 1, rect.uly + 1));

    assert!(app.repair_shop().is_none());
    assert_eq!(
        app.hud().selected,
        Some(bomber),
        "выбран самолёт из нажатого слота"
    );
}

/// Manual-run defect 3: the slots showed only the unit name instead of its picture.
///
/// `RepairShopSlot::Draw` (`repairshopmenu.cpp:243-245`) fills the slot picture
/// area with the armory portrait `A_*` (`Unit::GetArmoryPortrait`). The port draws
/// big images with their own palette (`DEPOTFRM`/`HANGRFRM` do the same), so the
/// pixels below the name text must be exactly the decoded `A_*` picture.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn slots_draw_the_armory_portrait_of_the_stored_unit() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let (carrier_grid, _drop) = free_land_pair(&app);
    let carrier = spawn_at(&mut app, UnitType::ArmouredPersonnelCarrier, carrier_grid);
    let passenger = spawn_at(
        &mut app,
        UnitType::Infantry,
        Point::new(carrier_grid.x + 3, carrier_grid.y + 2),
    );
    store_passenger(&mut app, carrier, passenger);

    app.viewport_mut()
        .center_on_grid(carrier_grid.x, carrier_grid.y);
    open_slot_list(&mut app, carrier);

    let rect = app.repair_shop().expect("список слотов").slot_image_rect(0);

    let frame = app.render_frame();
    let assets = app.assets().expect("assets games");
    let bytes = assets.max_res.read("A_INFANT").expect("A_INFANT в MAX.RES");
    let portrait = BigImage::decode(bytes).expect("A_INFANT декодируется");
    assert_eq!((portrait.width, portrait.height), (128, 128));

    // Below the name label (`Text_TextBox(..., 10, 3, w-20, ...)`), the slot's
    // statistics/`Activate` start at `+140`: rows `40..128` are pure picture.
    let mut compared = 0;

    for y in 40..128u32 {
        for x in 0..128u32 {
            let index = portrait.pixel(x, y).expect("pixel portrait");
            let expected = Rgba::from_rgb(portrait.color(index));
            let actual = frame
                .get(rect.ulx + x as i32, rect.uly + y as i32)
                .expect("pixel frame");

            assert_eq!(
                actual, expected,
                "слот 0: пиксель ({x},{y}) — портрет юнита, а не текст"
            );
            compared += 1;
        }
    }

    assert_eq!(compared, 128 * 88);
}

/// A free 2×2 water area (a DOCK footprint), searched around the landing site.
fn free_water_2x2(app: &App) -> Point {
    let water = max_core::enums::Surface::WATER.bits();
    let free = |cell: Point| {
        app.state_ref().units_at(cell).is_empty()
            && app.state_ref().map().surface_at(cell.x, cell.y).bits() & water != 0
    };

    for radius in 1..20 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let grid = Point::new(30 + dx, 22 + dy);

                if (0..2).all(|y| (0..2).all(|x| free(Point::new(grid.x + x, grid.y + y)))) {
                    return grid;
                }
            }
        }
    }

    Point::new(37, 22)
}

/// `RepairShopMenu::RepairShopMenu` (`repairshopmenu.cpp:412-415`): every slot of
/// a `DOCK` carries the `E_DOCK` 128×128 frame, so an empty slot shows it.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn dock_slots_draw_the_e_dock_frame() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let dock_grid = free_water_2x2(&app);
    let dock = spawn_at(&mut app, UnitType::Dock, dock_grid);
    app.viewport_mut().center_on_grid(dock_grid.x, dock_grid.y);
    open_slot_list(&mut app, dock);

    let menu = app.repair_shop().expect("список слотов дока");
    assert!(menu.is_dock, "экран дока помечен для E_DOCK");
    let rect = menu.slot_image_rect(0);

    let frame = app.render_frame();
    let assets = app.assets().expect("assets games");
    let bytes = assets.max_res.read("E_DOCK").expect("E_DOCK в MAX.RES");
    let e_dock = BigImage::decode(bytes).expect("E_DOCK декодируется");
    assert_eq!((e_dock.width, e_dock.height), (128, 128));

    assert_eq!(menu.visible_unit(0), None, "слот пуст");

    for y in 0..128u32 {
        for x in 0..128u32 {
            let index = e_dock.pixel(x, y).expect("pixel E_DOCK");
            let expected = Rgba::from_rgb(e_dock.color(index));
            let actual = frame
                .get(rect.ulx + x as i32, rect.uly + y as i32)
                .expect("pixel frame");

            assert_eq!(
                actual, expected,
                "пустой слот дока: пиксель ({x},{y}) — рамка E_DOCK"
            );
        }
    }
}

/// Adds a `MaterialStorage` next to the shop so that the complex holds raw
/// materials (`Complex::GetCargoInfo` sums the member buildings) and stocks it.
fn stock_complex(app: &mut App, shop: UnitId, raw: i32) -> max_core::team::ComplexId {
    let (grid_x, grid_y, size) = {
        let unit = app.state_ref().unit(shop).expect("shop");

        (unit.grid.x, unit.grid.y, if unit.is_quad() { 2 } else { 1 })
    };
    let storage = spawn_at(
        app,
        UnitType::MaterialStorage,
        Point::new(grid_x + size, grid_y),
    );
    let complex = app
        .state_ref()
        .unit(shop)
        .and_then(|unit| unit.complex)
        .expect("the shop joins a complex");
    assert_eq!(
        app.state_ref().unit(storage).and_then(|unit| unit.complex),
        Some(complex),
        "the storage building joins the shop complex"
    );

    if raw > 0 {
        app.universe_mut()
            .complex_transfer(TeamId::RED, complex, raw, 0, 0);
    }

    complex
}

fn complex_raw(app: &App, complex: max_core::team::ComplexId) -> i32 {
    app.state_ref().get_cargo_info(TeamId::RED, complex).0.raw
}

/// The repair-shop buttons of a `HANGAR` through the player's path: a click on
/// `Repair`/`Reload`/`Upgrade` issues the oracle's order (`RepairShopMenu::Repair`
/// et al., `repairshopmenu.cpp:693-733`) and the local match applies it at once.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_hangar_buttons_repair_reload_and_upgrade_a_stored_aircraft() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let grid = free_2x2(&app);
    let hangar = spawn_at(&mut app, UnitType::Hangar, grid);
    let complex = stock_complex(&mut app, hangar, 40);
    let fighter = spawn_at(
        &mut app,
        UnitType::Fighter,
        Point::new(grid.x + 4, grid.y + 4),
    );

    store_passenger(&mut app, hangar, fighter);

    let (base_hits, ammo_limit, version_before) = {
        let unit = app.state_ref().unit(fighter).expect("fighter");

        (
            unit.base_values.get_attribute(ATTRIB_HITS),
            unit.base_values.get_attribute(ATTRIB_AMMO) as u8,
            unit.base_values.version,
        )
    };
    let team_armor = app.state_ref().team_units()[TeamId::RED.0 as usize]
        .current_unit_values(UnitType::Fighter as u16)
        .armor;
    {
        let unit = app.universe_mut().unit_mut(fighter).expect("fighter");

        unit.hits = 2;
        unit.ammo = 0;
        // A better own armor makes the merged upgrade row unique (`UpgradeInt`).
        unit.base_values.armor = team_armor + 5;
    }
    // A purchased team upgrade: the fighter row is behind the team on hits.
    app.universe_mut()
        .team_units_mut(TeamId::RED)
        .expect("RED economy")
        .current_unit_values_mut(UnitType::Fighter as u16)
        .hits += 10;

    app.viewport_mut().center_on_grid(grid.x, grid.y);
    open_slot_list(&mut app, hangar);

    let (repair, reload, upgrade) = {
        let menu = app.repair_shop().expect("slot list");

        assert!(menu.is_shop, "a hangar owns the shop buttons");
        assert_eq!(menu.units, vec![fighter]);
        (
            menu.repair_rect(0),
            menu.reload_rect(0),
            menu.upgrade_rect(0),
        )
    };

    let raw_before = complex_raw(&app, complex);
    click(&mut app, (repair.ulx + 1, repair.uly + 1));
    assert_eq!(
        i32::from(app.state_ref().unit(fighter).expect("fighter").hits),
        base_hits,
        "Repair restores the damage level"
    );
    assert!(
        complex_raw(&app, complex) < raw_before,
        "the complex pays the repair cost"
    );
    assert!(
        app.repair_shop().is_some(),
        "Repair keeps the slot list open"
    );

    let raw_before = complex_raw(&app, complex);
    click(&mut app, (reload.ulx + 1, reload.uly + 1));
    assert_eq!(
        app.state_ref().unit(fighter).expect("fighter").ammo,
        ammo_limit,
        "Reload refills the ammo"
    );
    assert!(complex_raw(&app, complex) < raw_before);

    let raw_before = complex_raw(&app, complex);
    click(&mut app, (upgrade.ulx + 1, upgrade.uly + 1));
    let upgraded = app.state_ref().unit(fighter).expect("fighter");
    assert_eq!(
        upgraded.base_values.get_attribute(ATTRIB_HITS),
        base_hits + 10,
        "Upgrade merges the better team value"
    );
    assert_eq!(
        upgraded.base_values.version,
        version_before + 1,
        "the unique own value row gets the next mark"
    );
    assert!(
        complex_raw(&app, complex) < raw_before,
        "the complex pays the upgrade cost"
    );
    assert!(
        app.repair_shop().is_some(),
        "Upgrade keeps the slot list open"
    );
}

/// `Repair All` (`repairshopmenu.cpp:875-894`): every viable stored unit receives
/// its own `ORDER_REPAIR`, in the list order.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn repair_all_orders_every_viable_stored_unit() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let grid = free_2x2(&app);
    let hangar = spawn_at(&mut app, UnitType::Hangar, grid);
    stock_complex(&mut app, hangar, 40);

    let mut fighters = Vec::new();
    for (index, unit_type) in [UnitType::Fighter, UnitType::Bomber]
        .into_iter()
        .enumerate()
    {
        let fighter = spawn_at(
            &mut app,
            unit_type,
            Point::new(grid.x + 4, grid.y + 4 + index as i16),
        );
        store_passenger(&mut app, hangar, fighter);
        app.universe_mut().unit_mut(fighter).expect("aircraft").hits = 1;
        fighters.push(fighter);
    }

    app.viewport_mut().center_on_grid(grid.x, grid.y);
    open_slot_list(&mut app, hangar);

    let rect = max_app::repairshopmenu::REPAIR_ALL_RECT;
    click(&mut app, (rect.ulx + 1, rect.uly + 1));

    for fighter in fighters {
        let unit = app.state_ref().unit(fighter).expect("aircraft");
        assert_eq!(
            i32::from(unit.hits),
            unit.base_values.get_attribute(ATTRIB_HITS),
            "Repair All repairs every stored unit"
        );
    }
}
