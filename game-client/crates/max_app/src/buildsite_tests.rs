use super::*;
use max_core::enums::unit_flags;
use max_core::enums::Surface;
use max_core::geo::{MAP_HEIGHT, MAP_WIDTH};

fn land_state() -> (
    max_core::universe::GameUniverse<max_core::universe::LocalDispatcher>,
    UnitId,
) {
    let mut state = max_core::universe::GameUniverse::default();

    for y in 0..MAP_HEIGHT {
        for x in 0..MAP_WIDTH {
            *state
                .map_mut()
                .surface
                .tiles_mut()
                .get_mut(y as usize * MAP_WIDTH as usize + x as usize)
                .unwrap() = Surface::LAND;
        }
    }

    state.team_mut(TeamId::RED).expect("RED slot").team_type = max_core::team::TeamKind::Player;
    let id = state
        .spawn_unit(
            UnitType::Constructor,
            TeamId::RED,
            Point::new(30, 20),
            unit_flags::MOBILE_LAND_UNIT,
        )
        .expect("constructor spawned");

    (state, id)
}

#[test]
fn anchor_is_pinned_to_the_builder_and_covers_the_cursor() {
    let builder = Point::new(30, 20);

    // Cursor on the builder's cell — the anchor does not move.
    assert_eq!(
        production::site_anchor_for_cursor(builder, builder, Point::new(29, 19)),
        Point::new(29, 19),
        "равенство по обеим осям сохраняет прежний якорь (как C++)"
    );

    // Cursor to the right/below — the anchor = the builder's cell.
    assert_eq!(
        production::site_anchor_for_cursor(builder, Point::new(31, 21), Point::new(0, 0)),
        builder
    );

    // Cursor to the left/above — the anchor one cell left/up.
    assert_eq!(
        production::site_anchor_for_cursor(builder, Point::new(29, 19), Point::new(0, 0)),
        Point::new(29, 19)
    );

    // The 2×2 always covers the builder for any cursor from these four.
    for cursor in [(30, 20), (31, 20), (30, 21), (31, 21), (29, 19)] {
        let anchor = production::site_anchor_for_cursor(
            builder,
            Point::new(cursor.0, cursor.1),
            Point::new(29, 19),
        );

        assert!(
            production::site_covers(
                UnitType::TrainingHall,
                anchor,
                Point::new(cursor.0, cursor.1)
            ),
            "курсор {cursor:?} должен попадать в 2×2 с якорем {anchor:?}"
        );
        assert!(
            production::site_covers(UnitType::TrainingHall, anchor, builder),
            "клетка строителя всегда внутри площадки"
        );
    }
}

#[test]
fn initial_site_uses_issue_build_order_candidates() {
    let (state, builder) = land_state();
    let grid = state.snapshot().unit(builder).unwrap().grid;

    let site = StateRef::from(&state)
        .initial_build_site(TeamId::RED, UnitType::TrainingHall, grid, &[builder])
        .expect("площадка рядом со строителем");

    assert_eq!(site, grid, "первый кандидат C++ — клетка строителя");
    assert!(production::site_covers(UnitType::TrainingHall, site, grid));
}

#[test]
fn cursor_selects_the_cell_the_player_points_at() {
    let (mut state, builder) = land_state();
    let grid = state.snapshot().unit(builder).unwrap().grid;
    let anchor = StateRef::from(&state)
        .initial_build_site(TeamId::RED, UnitType::TrainingHall, grid, &[builder])
        .expect("площадка");

    let mut select = BuildSiteSelect::new(
        builder,
        TeamId::RED,
        UnitType::Constructor,
        UnitType::TrainingHall,
        1,
        grid,
        anchor,
    );

    // Cursor on the builder's cell — valid, `CURSOR_MAP2`.
    assert!(select.valid(StateRef::from(&state)));
    assert_eq!(select.cursor_id(StateRef::from(&state)), CursorId::Map2);
    assert_eq!(select.anchor, grid);

    // Cursor to the left — the anchor moves left together with the ghost.
    select.update_cursor(StateRef::from(&state), Point::new(grid.x - 1, grid.y));
    assert_eq!(select.anchor, Point::new(grid.x - 1, grid.y));
    assert!(select.valid(StateRef::from(&state)));

    // Water under the site — invalid, `CURSOR_UNIT_NO_GO`.
    for dy in 0..2 {
        for dx in 0..2 {
            *state
                .map_mut()
                .surface
                .tiles_mut()
                .get_mut(
                    (i32::from(grid.y) + dy) as usize * MAP_WIDTH as usize
                        + (i32::from(grid.x) + dx) as usize,
                )
                .unwrap() = Surface::WATER;
        }
    }
    assert!(!select.valid(StateRef::from(&state)));
    assert_eq!(select.cursor_id(StateRef::from(&state)), CursorId::UnitNoGo);
}

/// `GameManager_GetBuilderUnitCursor` (`game_manager.cpp:5904-5912`): the temporary
/// tape is moved only when `UnitsManager_MoveUnitAndParent` accepts the anchor. On
/// water the ghost stays on the last placeable cell, so no preview can appear there.
#[test]
fn the_ghost_stays_on_the_last_placeable_anchor_over_water() {
    let (mut state, builder) = land_state();
    let grid = state.snapshot().unit(builder).unwrap().grid;
    let anchor = StateRef::from(&state)
        .initial_build_site(TeamId::RED, UnitType::TrainingHall, grid, &[builder])
        .expect("a site next to the constructor");
    let mut select = BuildSiteSelect::new(
        builder,
        TeamId::RED,
        UnitType::Constructor,
        UnitType::TrainingHall,
        1,
        grid,
        anchor,
    );

    // A free land anchor left of the builder: the ghost follows the cursor there.
    let free = Point::new(grid.x - 1, grid.y);
    select.update_cursor(StateRef::from(&state), free);
    assert_eq!(select.anchor, free, "a placeable anchor moves the ghost");

    // Water on another quadrant's north-west cell (the builder's own cell stays
    // land): that 2×2 is not placeable, so the ghost must keep the last valid cell.
    let water = Point::new(free.x, free.y - 1);
    *state
        .map_mut()
        .surface
        .tiles_mut()
        .get_mut(i32::from(water.y) as usize * MAP_WIDTH as usize + i32::from(water.x) as usize)
        .unwrap() = Surface::WATER;

    select.update_cursor(StateRef::from(&state), water);
    assert_eq!(
        select.anchor, free,
        "the ghost must not move onto the water cell"
    );
    assert!(
        !select.valid(StateRef::from(&state)),
        "the hovered cell is not a valid site"
    );
}

/// The same gate for an occupied cell: a stationary building on the anchor blocks
/// the site (`Access_IsAccessible`, `SAME_CLASS_BLOCKS`), so the ghost stays away.
#[test]
fn the_ghost_stays_off_a_cell_occupied_by_a_building() {
    let (mut state, builder) = land_state();
    let grid = state.snapshot().unit(builder).unwrap().grid;
    let anchor = StateRef::from(&state)
        .initial_build_site(TeamId::RED, UnitType::TrainingHall, grid, &[builder])
        .expect("a site next to the constructor");
    let mut select = BuildSiteSelect::new(
        builder,
        TeamId::RED,
        UnitType::Constructor,
        UnitType::TrainingHall,
        1,
        grid,
        anchor,
    );

    // A building on the cell left of the builder blocks that 2×2 anchor; the ghost
    // keeps the builder's own cell (the last valid anchor).
    let occupied = Point::new(grid.x - 1, grid.y);
    state
        .spawn_unit(UnitType::PowerGenerator, TeamId::RED, occupied, 0)
        .expect("the blocking building");

    select.update_cursor(StateRef::from(&state), occupied);
    assert_eq!(
        select.anchor, anchor,
        "the ghost must not move onto an occupied cell"
    );
    assert!(!select.valid(StateRef::from(&state)));
}

#[test]
fn select_site_order_freezes_the_builder_and_drops_its_route() {
    let (mut state, builder) = land_state();
    let start = state.snapshot().unit(builder).unwrap().grid;

    // A walking constructor: `ORDER_MOVE`/`IN_PROGRESS` with a ground route.
    {
        use max_core::geo::PathStep;
        use max_core::unit::{GroundPath, UnitPath};

        let unit = state.unit_mut(builder).expect("constructor");
        unit.orders = UnitOrder::Move;
        unit.state = UnitOrderState::InProgress;
        unit.path = Some(UnitPath::Ground(GroundPath {
            end_x: start.x + 4,
            end_y: start.y,
            step_index: 0,
            steps: vec![PathStep::new(1, 0); 4],
        }));
    }
    let walking = state.snapshot().unit(builder).unwrap().clone();
    assert_eq!(walking.orders, UnitOrder::Move);
    assert!(walking.path.is_some(), "the constructor is walking");

    // `MobileBuildMenu::Build`: `ORDER_BUILD`/`SELECT_SITE` + `unit->path = nullptr`
    // (`buildmenu.cpp:915-921`).
    let order = select_site_order(StateRef::from(&state), builder, 1).expect("order packet");
    state.apply_now(order);

    let unit = state.snapshot().unit(builder).unwrap().clone();
    assert_eq!(
        unit.orders,
        UnitOrder::Build,
        "Done issues ORDER_BUILD immediately"
    );
    assert_eq!(
        unit.state,
        UnitOrderState::SelectSite,
        "the constructor is in the site selection state, not moving"
    );
    assert!(
        unit.path.is_none(),
        "the route is dropped, the builder stops"
    );
    assert_eq!(
        (unit.prior_orders, unit.prior_state),
        (UnitOrder::Move, UnitOrderState::InProgress),
        "the prior order is kept for a cancel (GameManager_SelectBuildSite)"
    );

    // `SELECT_SITE` only animates (`units_manager.cpp:2881`): ticks do not move the
    // constructor, even though the route was not consumed.
    let grid = unit.grid;
    for _ in 0..32 {
        state.tick();
    }
    assert_eq!(
        state.snapshot().unit(builder).unwrap().grid,
        grid,
        "the constructor stays where Build froze it"
    );
}

#[test]
fn the_ghost_uses_the_same_pixel_as_the_placed_site() {
    let (mut state, builder) = land_state();
    let builder_grid = Point::new(30, 20);
    let anchor = Point::new(29, 19);

    {
        let unit = state.unit_mut(builder).expect("constructor");
        unit.grid = builder_grid;
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::BuildInProgress;
    }

    let site = state
        .deploy_construction_site(builder, UnitType::TrainingHall, anchor)
        .expect("the site is placed on the chosen anchor");
    let tape = state.snapshot().unit(site.tape).expect("tape").clone();
    assert_eq!(tape.grid, anchor, "the site occupies the chosen 2×2 anchor");

    // The placed tape's sprite anchor — the reference the ghost must match.
    let placed = crate::render::unit_anchor_world(&tape, crate::visual_target(&tape));

    let mut ghost = UnitInfo::new(UnitType::LargeTape, TeamId::RED, UnitId::NO_ID);
    ghost.flags = max_core::access::unit_type_flags(UnitType::LargeTape);
    let drawn = ghost_anchor_world(&mut ghost, anchor);

    assert_eq!(
        drawn, placed,
        "the ghost must stand on the exact pixel of the site that replaces it \
         (a BUILDING is anchored at grid*64+63, not at the anchor cell's centre)"
    );
    assert_eq!(
        drawn,
        (i32::from(anchor.x) * 64 + 63, i32::from(anchor.y) * 64 + 63),
        "the 2×2 site anchor: UnitInfo::SetPosition (+31 on both axes)"
    );
}

#[test]
fn the_anchor_is_always_one_of_the_four_cells_around_the_builder() {
    let (state, builder) = land_state();
    let builder_grid = state.snapshot().unit(builder).unwrap().grid;
    let anchor = StateRef::from(&state)
        .initial_build_site(
            TeamId::RED,
            UnitType::TrainingHall,
            builder_grid,
            &[builder],
        )
        .expect("a site next to the constructor");

    let mut select = BuildSiteSelect::new(
        builder,
        TeamId::RED,
        UnitType::Constructor,
        UnitType::TrainingHall,
        1,
        builder_grid,
        anchor,
    );

    // Every cursor cell selects the 2×2 corner of its quadrant; on the builder's line
    // the previous axis value is kept (`GameManager_GetBuilderUnitCursor`). The cursor
    // must stay inside the 2×2 for the cell to be valid (the hit test in C++), hence
    // the adjacent cells.
    let cases = [
        (
            Point::new(builder_grid.x + 1, builder_grid.y + 1),
            Point::new(builder_grid.x, builder_grid.y),
        ),
        (
            Point::new(builder_grid.x - 1, builder_grid.y + 1),
            Point::new(builder_grid.x - 1, builder_grid.y),
        ),
        (
            Point::new(builder_grid.x - 1, builder_grid.y - 1),
            Point::new(builder_grid.x - 1, builder_grid.y - 1),
        ),
    ];

    for (cursor, expected) in cases {
        select.update_cursor(StateRef::from(&state), cursor);

        assert_eq!(select.anchor, expected, "cursor {cursor:?}");
        assert!(
            production::site_covers(UnitType::TrainingHall, select.anchor, builder_grid),
            "the 2×2 {expected:?} must cover the constructor's cell {builder_grid:?}"
        );
        assert!(
            select.valid(StateRef::from(&state)),
            "free land under the site is valid for cursor {cursor:?}"
        );
    }
}

#[test]
fn an_anchor_away_from_the_builder_is_never_accepted() {
    let (state, builder) = land_state();
    let builder_grid = state.snapshot().unit(builder).unwrap().grid;
    // An anchor three cells away from the builder — `GetBuilderUnitCursor` never
    // produces it. It must not let the player build remotely: the cursor is not inside
    // the anchor's 2×2 root around the builder.
    let far = Point::new(builder_grid.x + 3, builder_grid.y);
    let select = BuildSiteSelect::new(
        builder,
        TeamId::RED,
        UnitType::Constructor,
        UnitType::TrainingHall,
        1,
        builder_grid,
        far,
    );

    assert!(
        !select.is_valid_at(StateRef::from(&state), far, far),
        "a site that does not cover the builder is invalid"
    );
    assert_eq!(
        select.cursor_id(StateRef::from(&state)),
        CursorId::UnitNoGo,
        "C++ CURSOR_UNIT_NO_GO"
    );
}

#[test]
fn builder_does_not_center_on_a_tape_that_does_not_cover_him() {
    let (mut state, builder) = land_state();
    let builder_grid = state.snapshot().unit(builder).unwrap().grid;
    let far = Point::new(builder_grid.x + 3, builder_grid.y + 3);
    let unit = state.unit_mut(builder).unwrap();
    unit.orders = UnitOrder::Build;
    unit.state = UnitOrderState::BuildInProgress;

    let _ = state.deploy_construction_site(builder, UnitType::TrainingHall, far);

    let unit = state.snapshot().unit(builder).unwrap();
    assert_eq!(
        tape_center_offset(StateRef::from(&state), unit),
        (0, 0),
        "сдвиг к центру только для ленты, накрывающей строителя"
    );
}

/// A stale tape of the same builder (a completed site whose utilities survived)
/// must not take the builder's sprite: `Access_GetConstructionUtility` looks the
/// tape up on the **builder's cell**, so the offset follows the site that covers
/// the builder, not the first tape that names him as a parent.
#[test]
fn tape_center_offset_skips_a_stale_tape_of_the_same_builder() {
    let (mut state, builder) = land_state();
    let anchor = Point::new(29, 19);
    state.unit_mut(builder).unwrap().grid = Point::new(30, 20);
    state.unit_mut(builder).unwrap().orders = UnitOrder::Build;
    state.unit_mut(builder).unwrap().state = UnitOrderState::BuildInProgress;

    // The real site, then a stale tape of the same builder (a completed site
    // whose utilities survived): a parent-only search returns the stale tape and
    // used to zero the offset. The stale tape is spawned directly — a second
    // deployment for the same builder is refused by the one-site guard.
    let stale = Point::new(anchor.x + 4, anchor.y + 4);
    let _ = state.deploy_construction_site(builder, UnitType::TrainingHall, anchor);
    let stale_tape = state
        .spawn_unit(UnitType::LargeTape, TeamId::RED, stale, 0)
        .expect("stale tape");
    state.unit_mut(stale_tape).expect("stale tape").parent_unit = Some(builder);

    let unit = state.snapshot().unit(builder).unwrap();
    assert_eq!(
        tape_center_offset(StateRef::from(&state), unit),
        (-32, -32),
        "the offset follows the tape that covers the builder, not the stale one"
    );
}

#[test]
fn tape_center_offset_moves_the_builder_to_the_tape_center() {
    let (mut state, builder) = land_state();
    // The builder is in the bottom-right corner of the 2×2, the anchor one cell left/up:
    // the entry goes to NW (−32, −32) — to the tape center.
    let anchor = Point::new(29, 19);
    state.unit_mut(builder).unwrap().grid = Point::new(30, 20);
    state.unit_mut(builder).unwrap().orders = UnitOrder::Build;
    state.unit_mut(builder).unwrap().state = UnitOrderState::BuildInProgress;
    state.unit_mut(builder).unwrap().moved = 0;
    // C++ on finishing the positioning turns NW(7) by a step → N(0).
    state.unit_mut(builder).unwrap().angle = 0;

    let tape = state
        .deploy_construction_site(builder, UnitType::TrainingHall, anchor)
        .expect("площадка поставлена");
    assert_eq!(
        state.snapshot().unit(tape.tape).unwrap().parent_unit,
        Some(builder)
    );

    let unit = state.snapshot().unit(builder).unwrap();
    assert_eq!(tape_center_offset(StateRef::from(&state), unit), (-32, -32));

    let (center_x, center_y) = site_center_world(UnitType::TrainingHall, anchor);
    let (unit_center_x, unit_center_y) = (
        i32::from(unit.grid.x) * 64 + 32 + tape_center_offset(StateRef::from(&state), unit).0,
        i32::from(unit.grid.y) * 64 + 32 + tape_center_offset(StateRef::from(&state), unit).1,
    );
    assert_eq!(
        (unit_center_x, unit_center_y),
        (center_x, center_y),
        "спрайт строителя встаёт ровно в центр ленты 2×2"
    );

    // While positioning is in progress the shift grows by 8 px per tick along the
    // builder's angle. The angle is already turned toward the tape (`Paths_UpdateAngle`), NW = 7.
    state.unit_mut(builder).unwrap().orders = UnitOrder::AwaitTapePositioning;
    state.unit_mut(builder).unwrap().state = UnitOrderState::TapePositioningEnter;
    state.unit_mut(builder).unwrap().angle = 7;
    for moved in 0..=4u8 {
        state.unit_mut(builder).unwrap().moved = moved;
        let unit = state.snapshot().unit(builder).unwrap();
        let offset = tape_center_offset(StateRef::from(&state), unit);
        assert_eq!(offset, (-8 * i32::from(moved), -8 * i32::from(moved)));
    }
}

#[test]
fn tape_center_offset_follows_the_unit_angle_not_a_fixed_diagonal() {
    let (mut state, builder) = land_state();
    let anchor = Point::new(29, 19);
    state.unit_mut(builder).unwrap().grid = Point::new(30, 20);
    state.unit_mut(builder).unwrap().orders = UnitOrder::AwaitTapePositioning;
    state.unit_mut(builder).unwrap().state = UnitOrderState::TapePositioningEnter;
    state.unit_mut(builder).unwrap().moved = 1;

    state
        .deploy_construction_site(builder, UnitType::TrainingHall, anchor)
        .expect("площадка поставлена");

    // The builder is west of the center, facing east — the shift is exactly (1,0)*8.
    state.unit_mut(builder).unwrap().angle = 2;
    let unit = state.snapshot().unit(builder).unwrap();
    assert_eq!(tape_center_offset(StateRef::from(&state), unit), (8, 0));

    // Diagonal case: facing NW — the (1,1) diagonal.
    state.unit_mut(builder).unwrap().angle = 7;
    let unit = state.snapshot().unit(builder).unwrap();
    assert_eq!(tape_center_offset(StateRef::from(&state), unit), (-8, -8));

    // The other directions — exactly `DIRECTION_OFFSETS[angle] * 8`.
    for angle in 0..8u8 {
        state.unit_mut(builder).unwrap().angle = angle;
        let unit = state.snapshot().unit(builder).unwrap();
        let offset = tape_center_offset(StateRef::from(&state), unit);
        let step = DIRECTION_OFFSETS[usize::from(angle)];

        assert_eq!(
            offset,
            (i32::from(step.x) * 8, i32::from(step.y) * 8),
            "угол {angle}: сдвиг по DIRECTION_OFFSETS"
        );
    }
}

#[test]
fn target_unit_angle_points_from_each_corner_to_the_tape_center() {
    let (mut state, builder) = land_state();
    let anchor = Point::new(29, 19);
    state.unit_mut(builder).unwrap().grid = Point::new(30, 20);
    state
        .deploy_construction_site(builder, UnitType::TrainingHall, anchor)
        .expect("площадка поставлена");

    // `GetTargetUnitAngle`/`TAPE_POSITIONING_ENTER`: the four corners of the 2×2 give
    // four diagonals (SE/NE/SW/NW); the builder's grid does not change.
    let cases = [
        (Point::new(29, 19), 3, (1, 1)),   // NW corner of the tape → SE
        (Point::new(30, 19), 5, (-1, 1)),  // NE corner → SW
        (Point::new(29, 20), 1, (1, -1)),  // SW corner → NE
        (Point::new(30, 20), 7, (-1, -1)), // SE corner → NW
    ];

    for (grid, angle, step) in cases {
        let mut unit = state.snapshot().unit(builder).unwrap().clone();
        unit.grid = grid;
        unit.state = UnitOrderState::TapePositioningEnter;

        assert_eq!(
            StateRef::from(&state).target_unit_angle(&unit, unit.target_grid),
            angle,
            "клетка {grid:?}: C++ GetTargetUnitAngle"
        );

        // `DIRECTION_OFFSETS[angle] * 32` from the cell center — the tape center.
        let offset = (step.0 * 32, step.1 * 32);
        let (center_x, center_y) = site_center_world(UnitType::TrainingHall, anchor);

        assert_eq!(
            (
                i32::from(grid.x) * 64 + 32 + offset.0,
                i32::from(grid.y) * 64 + 32 + offset.1
            ),
            (center_x, center_y),
            "клетка {grid:?}: диагональ ведёт ровно в центр ленты"
        );
    }
}

#[test]
fn tape_center_offset_keeps_the_builder_on_the_tape_while_waiting() {
    let (mut state, builder) = land_state();
    let anchor = Point::new(29, 19);
    state.unit_mut(builder).unwrap().grid = Point::new(30, 20);
    state
        .deploy_construction_site(builder, UnitType::TrainingHall, anchor)
        .expect("площадка поставлена");

    // `ORDER_AWAIT_TAPE_POSITIONING`/`DEINIT` (`PositionInTape`): the builder
    // is still in the tape center — the entry shift (the builder is in the SE corner of the 2×2,
    // the anchor is the NW corner, so the entry is NW: −32,−32).
    let mut unit = state.snapshot().unit(builder).unwrap().clone();
    unit.orders = UnitOrder::AwaitTapePositioning;
    unit.state = UnitOrderState::TapePositioningDeinit;
    unit.moved = 0;
    assert_eq!(
        tape_center_offset(StateRef::from(&state), &unit),
        (-32, -32)
    );

    // `ORDER_BUILD`/`BUILD_IN_PROGRESS`: the working pose in the tape center.
    unit.orders = UnitOrder::Build;
    unit.state = UnitOrderState::BuildInProgress;
    assert_eq!(
        tape_center_offset(StateRef::from(&state), &unit),
        (-32, -32)
    );

    // `ORDER_BUILD`/`UNIT_READY`: the building is finished, the builder waits for a player
    // order — C++ does not move its `x`/`y`, so the sprite stays in the center.
    unit.state = UnitOrderState::UnitReady;
    assert_eq!(
        tape_center_offset(StateRef::from(&state), &unit),
        (-32, -32),
        "после достройки строитель остаётся в центре ленты"
    );

    // `ORDER_ACTIVATE`/`IN_TRANSITION` — the player's order to start leaving: C++ has not
    // moved `x`/`y` yet, so the frame between the click and the processing tick stays
    // in the center (the shift is removed only in `TAPE_POSITIONING_LEAVE`).
    unit.orders = UnitOrder::Activate;
    unit.state = UnitOrderState::InTransition;
    assert_eq!(
        tape_center_offset(StateRef::from(&state), &unit),
        (-32, -32),
        "кадр после клика игрока не «прыгает» в угол площадки"
    );

    // `ORDER_ACTIVATE`/`BUILD_IN_PROGRESS` — the state **after** leaving:
    // `PositionInTape` recomputed the cell, the sprite is again in the center of its cell.
    unit.state = UnitOrderState::BuildInProgress;
    assert_eq!(tape_center_offset(StateRef::from(&state), &unit), (0, 0));

    // `TAPE_POSITIONING_LEAVE`: the same 32 px plus 8 px per tick toward
    // `move_to` (C++ `move_to_grid_*`): the target is west-north — NW.
    state.set_order_data(
        builder,
        max_core::game::OrderData {
            move_to: Point::new(28, 19),
            fire_on: Point::ZERO,
        },
    );
    unit.state = UnitOrderState::TapePositioningLeave;
    unit.orders = UnitOrder::AwaitTapePositioning;
    for moved in 0..=4u8 {
        unit.moved = moved;
        let step = i32::from(moved);
        assert_eq!(
            tape_center_offset(StateRef::from(&state), &unit),
            (-32 - 8 * step, -32 - 8 * step),
            "шаг {moved}: съезд с ленты к выбранной клетке"
        );
    }

    // After four steps the pixel is exactly in the anchor cell center (28,19):
    // `PositionInTape` recomputes `grid_x = x / 64` into the same cell.
    unit.moved = 4;
    let (center_x, center_y) = site_center_world(UnitType::TrainingHall, anchor);
    assert_eq!(
        (
            i32::from(unit.grid.x) * 64 + 32 + tape_center_offset(StateRef::from(&state), &unit).0,
            i32::from(unit.grid.y) * 64 + 32 + tape_center_offset(StateRef::from(&state), &unit).1,
        ),
        (center_x - 32, center_y - 32),
        "съезд NW на 64 px уводит спрайт на клетку северо-западнее центра ленты"
    );
}

/// The drive-off direction is measured from the **tape-centre pixel**, not from
/// the builder's corner cell (`unitinfo.cpp:4147`): a constructor in the
/// bottom-right corner leaving toward the cell south of the site turns `SE`,
/// not `SW`.
#[test]
fn tape_center_offset_leaves_from_the_tape_centre_not_the_corner_cell() {
    let (mut state, builder) = land_state();
    let anchor = Point::new(29, 19);
    state.unit_mut(builder).unwrap().grid = Point::new(30, 20);
    state
        .deploy_construction_site(builder, UnitType::TrainingHall, anchor)
        .expect("площадка поставлена");

    let mut unit = state.snapshot().unit(builder).unwrap().clone();
    unit.orders = UnitOrder::AwaitTapePositioning;
    unit.state = UnitOrderState::TapePositioningLeave;
    // The ring cell south of the 2×2: relative to the anchor it is (+1, +2).
    state.set_order_data(
        builder,
        max_core::game::OrderData {
            move_to: Point::new(30, 21),
            fire_on: Point::ZERO,
        },
    );

    // Direction SE (`+1,+1`) from the tape centre: the constructor keeps its
    // bottom-right cell, unlike the old corner-relative SW (`−1,+1`).
    for moved in 0..=4u8 {
        unit.moved = moved;
        let step = i32::from(moved);
        assert_eq!(
            tape_center_offset(StateRef::from(&state), &unit),
            (-32 + 8 * step, -32 + 8 * step),
            "шаг {moved}: C++ GetTargetUnitAngle от центра ленты, а не от клетки"
        );
    }
}

#[test]
fn position_in_tape_turns_to_the_tape_before_the_four_slide_ticks() {
    let (mut state, builder) = land_state();
    let anchor = Point::new(29, 19);
    state.unit_mut(builder).unwrap().grid = Point::new(30, 20);
    state
        .deploy_construction_site(builder, UnitType::TrainingHall, anchor)
        .expect("площадка поставлена");

    let mut unit = state.snapshot().unit(builder).unwrap().clone();
    unit.orders = UnitOrder::AwaitTapePositioning;
    unit.state = UnitOrderState::TapePositioningInit;
    unit.prior_orders = UnitOrder::Build;
    unit.prior_state = UnitOrderState::BuildInProgress;
    unit.moved = 0;
    unit.angle = 0; // faces north, the tape — north-west
    let move_to = unit.target_grid;

    // Tick 1: INIT → ENTER and the first (only) turn step 0 → NW(7).
    // C++: `if (moved || !Paths_UpdateAngle(...))` — while the turn is not
    // finished, `moved` does not grow and the sprite does not move.
    state.position_in_tape(&mut unit, move_to);
    assert_eq!(unit.state, UnitOrderState::TapePositioningEnter);
    assert_eq!(unit.angle, 7, "строитель довернулся к ленте (NW)");
    assert_eq!(unit.moved, 0, "до доворота сдвига нет");
    state.write_unit(builder, unit.clone());
    assert_eq!(tape_center_offset(StateRef::from(&state), &unit), (0, 0));

    // Tick 2: the angle is already the target — the first sliding step (−8,−8).
    state.position_in_tape(&mut unit, move_to);
    assert_eq!(unit.moved, 1);
    state.write_unit(builder, unit.clone());
    assert_eq!(tape_center_offset(StateRef::from(&state), &unit), (-8, -8));

    // Ticks 3–5: three more steps of 8 px — exactly to the tape center.
    for step in 2..=4u8 {
        state.position_in_tape(&mut unit, move_to);
        assert_eq!(unit.moved, step);
        state.write_unit(builder, unit.clone());
        assert_eq!(
            tape_center_offset(StateRef::from(&state), &unit),
            (-8 * i32::from(step), -8 * i32::from(step)),
            "шаг {step}: скольжение по диагонали NW"
        );
    }

    let (center_x, center_y) = site_center_world(UnitType::TrainingHall, anchor);
    let offset = tape_center_offset(StateRef::from(&state), &unit);
    assert_eq!(
        (
            i32::from(unit.grid.x) * 64 + 32 + offset.0,
            i32::from(unit.grid.y) * 64 + 32 + offset.1
        ),
        (center_x, center_y),
        "четыре шага по 8 px ставят спрайт в центр ленты"
    );

    // Tick 6: `moved >= 4` — `RestoreOrders` into ORDER_BUILD and a turn by a step
    // (`Paths_UpdateAngle(this, (angle + 1) & 7)`): NW(7) → N(0).
    state.position_in_tape(&mut unit, move_to);
    assert_eq!(unit.orders, UnitOrder::Build);
    assert_eq!(unit.state, UnitOrderState::BuildInProgress);
    assert_eq!(unit.angle, 0, "C++ доворачивает на (angle + 1) & 7");
    assert_eq!(unit.moved, 0);
    state.write_unit(builder, unit.clone());
    assert_eq!(
        tape_center_offset(StateRef::from(&state), &unit),
        (-32, -32),
        "рабочая поза остаётся в центре ленты"
    );
}
