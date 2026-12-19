//! `FindDefenseSite` regression tests: the mine ring outranks the factory ring
//! and a standing turret's fire range steers the next site away.

use super::*;

use crate::enums::{Surface, TeamClan};
use crate::game::GameState;
use crate::map::Map;
use crate::team::TeamKind;

fn land_map() -> Map {
    let mut map = Map::new();

    for y in 0..crate::geo::MAP_HEIGHT {
        for x in 0..crate::geo::MAP_WIDTH {
            map.surface.set(x, y, Surface::LAND);
        }
    }

    map
}

fn computer_state() -> GameState {
    let mut state = GameState::with_setup(
        land_map(),
        [
            TeamKind::Computer,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    for team in 0..2 {
        state.teams[team].team_type = TeamKind::Computer;
        state.teams[team].team_clan = TeamClan::Musashi;
    }

    crate::ai::ai_init(&mut state);
    state.ai.settings.opponent = crate::enums::Opponent::Expert as u8;

    state
}

fn manager_task(state: &mut GameState, site: Point) -> u32 {
    state.ai_append_task(
        TeamId::RED,
        None,
        TASK_PRIORITY_MANAGE_BUILDINGS,
        TaskKind::manage_buildings(site),
    )
}

fn with_manager<R>(
    state: &mut GameState,
    task_id: u32,
    f: impl FnOnce(&mut TaskKind, &mut TaskCtx<'_>, TaskHeader) -> R,
) -> R {
    state.with_task_manager(|task_manager, world| {
        let header = task_manager.task(task_id).expect("manager task").header();
        let mut kind = task_manager
            .task(task_id)
            .expect("manager task")
            .kind
            .clone();

        let result = {
            let mut ctx = TaskCtx::new(task_manager, world);
            f(&mut kind, &mut ctx, header)
        };

        task_manager.task_mut(task_id).expect("manager task").kind = kind;

        result
    })
}

fn ring_distance(site: Point, corner: Point, size: i16) -> i32 {
    let dx = (i32::from(corner.x) - i32::from(site.x))
        .max(i32::from(site.x) - i32::from(corner.x + size - 1))
        .max(0);
    let dy = (i32::from(corner.y) - i32::from(site.y))
        .max(i32::from(site.y) - i32::from(corner.y + size - 1))
        .max(0);

    dx.max(dy)
}

#[test]
fn find_defense_site_rings_the_mine_before_the_factory() {
    let mut state = computer_state();
    let mine_corner = Point::new(30, 30);
    let factory_corner = Point::new(10, 10);
    let mine = state
        .spawn_unit(UnitType::MiningStation, TeamId::RED, mine_corner, 0)
        .expect("mine");
    let factory = state
        .spawn_unit(UnitType::LightVehiclePlant, TeamId::RED, factory_corner, 0)
        .expect("factory");
    let first_turret_cell = Point::new(30, 36);
    let first_turret = state
        .spawn_unit(UnitType::GunTurret, TeamId::RED, first_turret_cell, 0)
        .expect("first turret");
    let manager = manager_task(&mut state, Point::new(20, 20));
    let range = crate::base_unit_values(UnitType::GunTurret)
        .get_attribute(crate::unit_values::ATTRIB_RANGE);

    let chosen = with_manager(&mut state, manager, |kind, ctx, header| {
        if let TaskKind::ManageBuildings { units, .. } = kind {
            units.push(mine);
            units.push(factory);
            units.push(first_turret);
        }

        find_defense_site(
            kind,
            ctx,
            header.team,
            UnitType::GunTurret,
            None,
            TASK_PRIORITY_BUILDING_DEFENSE,
            5,
        )
    })
    .expect("a defense site");

    assert!(
        (1..=2).contains(&ring_distance(chosen, mine_corner, 2)),
        "the mine ring outranks the factory ring: {chosen:?}"
    );
    assert!(
        ring_distance(chosen, factory_corner, 2) > 2,
        "the chosen cell is not on the factory ring"
    );

    let dx = i32::from(chosen.x) - i32::from(first_turret_cell.x);
    let dy = i32::from(chosen.y) - i32::from(first_turret_cell.y);
    assert!(
        dx * dx + dy * dy > range * range,
        "a site inside the standing turret's range must not be chosen"
    );
}
