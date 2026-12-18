//! Site click behaviour of the interactive building lifecycle.
//!
//! Split from `build_lifecycle_interactive` under HR-2.2; behaviour-neutral.

use super::*;

/// A click on a site cell (even if the cones/slab lie there) must give
/// **the builder** — `Access_GetTeamUnit` (`access.cpp:1804`): `SELECTABLE`
/// in both passes and `unit = unit->GetParent()` for the tape.
#[test]
fn clicking_the_site_decal_returns_the_builder() {
    use max_core::enums::unit_flags;

    let mut app = App::new(AppConfig::default().with_screen(512, 384));
    app.universe_mut().set_player_team(max_core::TeamId::RED);
    app.universe_mut().teams_mut()[0].team_type = TeamKind::Player;
    app.universe_mut().team_units_table_mut()[0] = max_core::TeamUnits::with_clan(TeamClan::Random);

    let site = Point::new(40, 40);
    let team = max_core::TeamId::RED;
    // The builder in the bottom-right cell of the 2×2 site (as after `PositionInTape`).
    let builder = app
        .universe_mut()
        .spawn_unit(UnitType::Constructor, team, Point::new(41, 41), 0)
        .expect("constructor");
    // The site is laid first; the completed building is then placed on it (the
    // deploy tail refuses a site over an existing building).
    let site_units = app
        .universe_mut()
        .deploy_construction_site(builder, UnitType::TrainingHall, site)
        .expect("стройплощадка");
    let building = app
        .universe_mut()
        .spawn_unit(UnitType::TrainingHall, team, site, 0)
        .expect("training hall");

    {
        let mut unit = app.state_ref().unit(builder).expect("builder").clone();
        unit.parent_unit = Some(building);
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::UnitReady;
        app.universe_mut().write_unit(builder, unit);
    }
    {
        let mut unit = app.state_ref().unit(building).expect("building").clone();
        unit.parent_unit = Some(builder);
        unit.orders = UnitOrder::Idle;
        unit.state = UnitOrderState::BuildingReady;
        app.universe_mut().write_unit(building, unit);
    }

    app.viewport_mut().center_on_grid(site.x, site.y);

    // The cones/slab are not `SELECTABLE` — C++ does not take their click; the tape is `SELECTABLE`,
    // but returns the builder parent.
    for decal in [site_units.cones, site_units.slab, Some(site_units.tape)] {
        let decal = decal.expect("декаль на площадке");
        let unit = app.state_ref().unit(decal).expect("decal");
        assert!(
            matches!(
                unit.unit_type,
                UnitType::LargeTape
                    | UnitType::LargeCones
                    | UnitType::LargeSlab
                    | UnitType::SmallTape
                    | UnitType::SmallCones
                    | UnitType::SmallSlab
            ),
            "декаль площадки: {:?}",
            unit.unit_type
        );
        let cell = unit.grid;
        let (x, y) = cell_screen(&app, cell);
        // Screen point of the decal cell center in a 512×384 frame (without chrome).
        let (x, y) = (
            x - max_render::layout::MAIN_MAP.ulx,
            y - max_render::layout::MAIN_MAP.uly,
        );
        let picked = max_app::hud::unit_at_screen(app.state_ref(), app.viewport(), team, x, y);

        assert_eq!(
            picked,
            Some(builder),
            "клик по декали {:?} в {cell:?} обязан вернуть строителя",
            unit.unit_type
        );
    }

    // The ring around the site is empty (the player clicks there to take the
    // builder away: `CURSOR_UNIT_GO`, `IsUnitNextToPosition`).
    let (x, y) = cell_screen(&app, Point::new(38, 40));
    let (x, y) = (
        x - max_render::layout::MAIN_MAP.ulx,
        y - max_render::layout::MAIN_MAP.uly,
    );
    assert_eq!(
        max_app::hud::unit_at_screen(app.state_ref(), app.viewport(), team, x, y),
        None,
        "в кольце маркеров юнитов нет"
    );

    // Decal flags: `GROUND_COVER` is present on all three, `SELECTABLE` — only on the tape.
    assert_ne!(
        app.state_ref().unit(site_units.tape).unwrap().flags & unit_flags::SELECTABLE,
        0,
        "лента `SELECTABLE`, как в C++ (`Access_GetTeamUnit` → `unit->GetParent()`)"
    );
    for decal in [site_units.cones, site_units.slab].into_iter().flatten() {
        assert_eq!(
            app.state_ref().unit(decal).unwrap().flags & unit_flags::SELECTABLE,
            0,
            "конусы/плита не `SELECTABLE`: клик достаётся строителю через ленту"
        );
    }

    let _ = building;
}

/// `CURSOR_UNIT_GO` click zone — `GameManager_IsUnitNextToPosition`
/// (`game_manager.cpp:3208`): 4×4 around a 2×2 building, bounds inclusive.
#[test]
fn builder_exit_click_zone_is_a_four_by_four_block_around_the_site() {
    use max_core::enums::unit_flags;

    let mut state = max_core::universe::GameUniverse::default();
    state
        .team_mut(max_core::TeamId::RED)
        .expect("RED slot")
        .team_type = TeamKind::Player;
    *state
        .team_units_mut(max_core::TeamId::RED)
        .expect("RED economy") = max_core::TeamUnits::with_clan(TeamClan::Random);
    let team = max_core::TeamId::RED;
    let building = state
        .spawn_unit(UnitType::TrainingHall, team, Point::new(40, 40), 0)
        .expect("building");
    let building_unit = state.snapshot().unit(building).expect("building").clone();

    assert_ne!(building_unit.flags & unit_flags::BUILDING, 0);

    for cell in [
        Point::new(39, 39),
        Point::new(42, 42),
        Point::new(40, 40),
        Point::new(41, 41),
        Point::new(39, 42),
        Point::new(42, 39),
    ] {
        assert!(
            max_app::hud::builder_exit_zone_contains(&building_unit, cell),
            "клетка {cell:?} входит в 4×4 вокруг 2×2"
        );
    }

    for cell in [
        Point::new(38, 40),
        Point::new(43, 40),
        Point::new(40, 38),
        Point::new(40, 43),
    ] {
        assert!(
            !max_app::hud::builder_exit_zone_contains(&building_unit, cell),
            "клетка {cell:?} уже за пределами 4×4"
        );
    }
}

/// `GameManager_GetBuilderUnitCursor` (`game_manager.cpp:5832-5843`): a completed
/// builder's click is `CURSOR_UNIT_GO` — and so an exit order — only on a cell of
/// the 4×4 zone that is **accessible** for the builder type. The 2×2 building
/// itself blocks those four cells (`Access_IsAccessible`, `access.cpp:107-220`);
/// the ring cells are free, an occupied ring cell is not. Clicking a footprint
/// cell used to issue an exit order C++ never gives: the constructor drove to a
/// cell it could not leave and the building stayed `Idle`/`BuildingReady`.
#[test]
fn exit_click_requires_an_accessible_cell() {
    use max_core::universe::{GameUniverse, StateRef};

    let mut state = GameUniverse::default();
    state
        .team_mut(max_core::TeamId::RED)
        .expect("RED slot")
        .team_type = TeamKind::Player;
    *state
        .team_units_mut(max_core::TeamId::RED)
        .expect("RED economy") = max_core::TeamUnits::with_clan(TeamClan::Random);
    let team = max_core::TeamId::RED;
    let building = state
        .spawn_unit(UnitType::TrainingHall, team, Point::new(40, 40), 0)
        .expect("building");
    let builder = state
        .spawn_unit(UnitType::Constructor, team, Point::new(40, 40), 0)
        .expect("builder");

    // A completed site: building `Idle`/`BuildingReady`, builder `Build`/`UnitReady`.
    let mut building_unit = state.snapshot().unit(building).expect("building").clone();
    building_unit.orders = UnitOrder::Idle;
    building_unit.state = UnitOrderState::BuildingReady;
    building_unit.parent_unit = Some(builder);
    state.write_unit(building, building_unit);
    let mut builder_unit = state.snapshot().unit(builder).expect("builder").clone();
    builder_unit.orders = UnitOrder::Build;
    builder_unit.state = UnitOrderState::UnitReady;
    builder_unit.parent_unit = Some(building);
    state.write_unit(builder, builder_unit);

    let ring = [
        Point::new(39, 39),
        Point::new(40, 39),
        Point::new(42, 39),
        Point::new(42, 40),
        Point::new(42, 42),
        Point::new(41, 42),
        Point::new(39, 42),
        Point::new(39, 41),
    ];
    for cell in ring {
        assert!(
            max_app::hud::build_builder_exit_click_order(StateRef::from(&state), builder, cell)
                .is_some(),
            "кольцо {cell:?}: C++ CURSOR_UNIT_GO → ORDER_ACTIVATE"
        );
    }

    for cell in [
        Point::new(40, 40),
        Point::new(41, 40),
        Point::new(40, 41),
        Point::new(41, 41),
    ] {
        assert!(
            max_app::hud::build_builder_exit_click_order(StateRef::from(&state), builder, cell)
                .is_none(),
            "клетка {cell:?} под зданием непроходима для конструктора: CURSOR_UNIT_NO_GO"
        );
    }

    assert!(
        max_app::hud::build_builder_exit_click_order(
            StateRef::from(&state),
            builder,
            Point::new(50, 50)
        )
        .is_none(),
        "клик вне 4×4 вокруг здания — не приказ выхода"
    );

    // A friendly unit on a ring cell makes that cell inaccessible too
    // (`Access_IsAccessible` `SameClassBlocks`).
    let blocker = state
        .spawn_unit(UnitType::Tank, team, Point::new(39, 39), 0)
        .expect("tank");
    assert!(state.snapshot().unit(blocker).is_some());
    assert!(
        max_app::hud::build_builder_exit_click_order(
            StateRef::from(&state),
            builder,
            Point::new(39, 39)
        )
        .is_none(),
        "занятая клетка кольца — CURSOR_UNIT_NO_GO"
    );
}
