//! `find_search_destination` — the ring choice and the map bounds
//! (`QA-4AI-SURVEY-CORNER`).

use super::*;
use crate::ai::task_manager::TaskManager;
use crate::enums::Surface;
use crate::game::GameState;
use crate::map::{Map, ResourceMapEntry};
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

fn state() -> GameState {
    GameState::with_setup(
        land_map(),
        [
            TeamKind::Computer,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    )
}

/// Marks every resource cell as surveyed by RED, then clears `unknown`.
fn survey_everything_except(state: &mut GameState, unknown: &[Point]) {
    let seen = state.map.resources.get(0, 0).with_team_visible(0);

    for y in 0..crate::geo::MAP_HEIGHT {
        for x in 0..crate::geo::MAP_WIDTH {
            state.map.resources.set(x, y, seen);
        }
    }

    for site in unknown {
        state
            .map
            .resources
            .set(site.x, site.y, ResourceMapEntry::NONE);
    }
}

fn surveyor_at(state: &mut GameState, site: Point) -> UnitInfo {
    let id = state
        .spawn_unit(UnitType::Surveyor, TeamId::RED, site, 0)
        .expect("surveyor");

    state.unit(id).expect("surveyor").clone()
}

fn destination(state: &mut GameState, unit: &UnitInfo, point: Point) -> Option<Point> {
    let mut task_manager = TaskManager::new();
    let ctx = TaskCtx::new(&mut task_manager, state);

    find_search_destination(&ctx, TeamId::RED, SearchClass::Survey, point, unit, 1)
}

/// The surveyor stood on the top border at `(2, 0)`; the top-left cell `(0, 0)`
/// and `(2, 2)` were the only unsurveyed cells of the nearest ring. The old
/// top-left-first walk picked `(0, 0)` — the map corner — and the unit kept
/// walking the border; the task-point side picks `(2, 2)`.
#[test]
fn the_survey_ring_prefers_the_task_point_side_over_the_corner() {
    let mut state = state();
    let unit = surveyor_at(&mut state, Point::new(2, 0));
    survey_everything_except(&mut state, &[Point::new(0, 0), Point::new(2, 2)]);

    let chosen = destination(&mut state, &unit, Point::new(57, 40));

    assert_eq!(
        chosen,
        Some(Point::new(2, 2)),
        "the corner (0,0) is not the task-point side of the ring"
    );
}

/// Every returned site is on the map, also for a surveyor standing in a corner
/// and for a task point in the opposite corner.
#[test]
fn the_survey_destination_stays_inside_the_map() {
    let mut state = state();
    let unit = surveyor_at(&mut state, Point::new(0, 0));
    survey_everything_except(&mut state, &[Point::new(MAP_WIDTH - 1, MAP_HEIGHT - 1)]);

    let chosen = destination(&mut state, &unit, Point::new(MAP_WIDTH - 1, MAP_HEIGHT - 1))
        .expect("a destination");

    assert!(
        is_inside_map(chosen),
        "the search destination {chosen:?} must be inside the map"
    );
    assert_eq!(
        chosen,
        Point::new(MAP_WIDTH - 1, MAP_HEIGHT - 1),
        "the only unsurveyed cell is the destination"
    );
}
