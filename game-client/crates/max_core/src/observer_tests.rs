//! Property rows: PR-A-001 (docs/qa/property-registry.md).
//! Unit tests of the private projection helpers of [`crate::observer`].
//!
//! The acceptance properties of the `PlayerView` (gate G3 "no hidden units in the
//! projection", gate G5 "`Full` only under the dev flag") are asserted through the
//! public API in `max_core/tests/observer.rs`; here the split itself is pinned:
//! which unit lands in which list, when hits/order are carried, and which resource
//! cells a team sees.

use crate::enums::{UnitOrder, UnitOrderState};
use crate::geo::Point;
use crate::map::{ResourceKind, ResourceMapEntry};
use crate::observer::{economy_view, unit_views, ViewMap};
use crate::team::{TeamId, TeamKind};
use crate::unit::UnitId;
use crate::universe::GameUniverse;
use crate::{UnitType, UnitTypeClassify};

fn world() -> GameUniverse {
    GameUniverse::with_setup(
        crate::map::Map::new(),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    )
}

/// The visibility field value that makes a resource cell visible to `team` only.
fn visibility_of(team: u8) -> u8 {
    crate::map::team_visibility_bit(team)
}

#[test]
fn the_projection_lists_only_units_not_effects_or_decorations() {
    let mut universe = world();
    let own_tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("own tank");
    let own_rubble = universe
        .spawn_unit(UnitType::SmallRubble, TeamId::RED, Point::new(11, 10), 0)
        .expect("own rubble");
    let own_tape = universe
        .spawn_unit(UnitType::LargeTape, TeamId::RED, Point::new(12, 10), 0)
        .expect("own tape");
    let own_prop = universe
        .spawn_unit(UnitType::MasterBuilder, TeamId::RED, Point::new(13, 10), 0)
        .expect("own plot prop");

    let enemy_tank = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(40, 40), 0)
        .expect("enemy tank");
    let enemy_rubble = universe
        .spawn_unit(UnitType::LargeRubble, TeamId::GREEN, Point::new(41, 40), 0)
        .expect("enemy rubble");
    let enemy_slab = universe
        .spawn_unit(UnitType::SmallSlab, TeamId::GREEN, Point::new(42, 40), 0)
        .expect("enemy slab");

    let (own_units, others) = unit_views(universe.snapshot(), TeamId::RED, true);

    assert_eq!(
        own_units.iter().map(|unit| unit.id).collect::<Vec<_>>(),
        vec![own_tank.0],
        "the own list is the real units only: rubble, tape and plot props are non-units"
    );
    assert_eq!(
        others.iter().map(|unit| unit.id).collect::<Vec<_>>(),
        vec![enemy_tank.0],
        "the enemy list is the real units only: rubble and slabs are non-units"
    );
    assert!(
        own_units.iter().all(|unit| unit.unit_type.is_unit()),
        "every projected own object is an ObjectKind::Unit"
    );
    assert!(
        others.iter().all(|unit| unit.unit_type.is_unit()),
        "every projected enemy object is an ObjectKind::Unit"
    );
    assert!(own_units.iter().all(|unit| unit.id != own_rubble.0));
    assert!(own_units.iter().all(|unit| unit.id != own_tape.0));
    assert!(own_units.iter().all(|unit| unit.id != own_prop.0));
    assert!(others.iter().all(|unit| unit.id != enemy_rubble.0));
    assert!(others.iter().all(|unit| unit.id != enemy_slab.0));
}

#[test]
fn a_hidden_enemy_is_in_neither_list_of_the_fog_projection() {
    let mut universe = world();
    let own = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("own tank");
    let hidden = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(40, 40), 0)
        .expect("enemy tank");

    {
        let unit = universe.unit_mut(hidden).expect("enemy unit");
        unit.visible_to_team = [false; 5];
    }

    let state = universe.snapshot();
    let (own_units, others) = unit_views(state, TeamId::RED, false);

    assert_eq!(own_units.len(), 1);
    assert_eq!(own_units[0].id, own.0);
    assert!(others.is_empty(), "a hidden enemy must not be projected");

    let (_, all) = unit_views(state, TeamId::RED, true);
    assert_eq!(all.len(), 1, "the dev mode sees the hidden enemy");
    assert_eq!(all[0].id, hidden.0);
}

#[test]
fn a_visible_but_unspotted_enemy_carries_no_hits() {
    let mut universe = world();
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(40, 40), 0)
        .expect("enemy tank");

    {
        let unit = universe.unit_mut(enemy).expect("enemy unit");
        unit.visible_to_team = [false; 5];
        unit.visible_to_team[TeamId::RED.0 as usize] = true;
        unit.spotted_by_team = [false; 5];
        unit.hits = 9;
        unit.orders = UnitOrder::Sentry;
    }

    let (_, others) = unit_views(universe.snapshot(), TeamId::RED, false);
    assert_eq!(others.len(), 1);
    assert!(!others[0].spotted);
    assert_eq!(others[0].hits, None);
    assert_eq!(others[0].orders, None);

    // Spotted: the game then shows the hit bar and the order icon.
    universe
        .unit_mut(enemy)
        .expect("enemy unit")
        .spotted_by_team[TeamId::RED.0 as usize] = true;

    let (_, others) = unit_views(universe.snapshot(), TeamId::RED, false);
    assert!(others[0].spotted);
    assert_eq!(others[0].hits, Some(9));
    assert_eq!(others[0].orders, Some(UnitOrder::Sentry));
}

#[test]
fn the_own_units_follow_the_canonical_order_and_keep_their_order_state() {
    let mut universe = world();
    let first = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("tank");
    let second = universe
        .spawn_unit(UnitType::Scout, TeamId::RED, Point::new(12, 10), 0)
        .expect("scout");
    universe.set_order(first, UnitOrder::Move, UnitOrderState::InProgress);

    let state = universe.snapshot();
    let canonical: Vec<u16> = state
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| state.unit(*id).is_some_and(|unit| unit.team == TeamId::RED))
        .map(|id| id.0)
        .collect();

    let (own_units, _) = unit_views(state, TeamId::RED, false);

    assert_eq!(own_units.len(), 2);
    assert_eq!(
        own_units.iter().map(|unit| unit.id).collect::<Vec<_>>(),
        canonical,
        "the projection keeps the canonical unit order of the state"
    );

    let moved = own_units
        .iter()
        .find(|unit| unit.id == first.0)
        .expect("the ordered tank");
    assert_eq!(moved.orders, UnitOrder::Move);
    assert_eq!(moved.state, UnitOrderState::InProgress);
    assert!(own_units.iter().any(|unit| unit.id == second.0));
}

#[test]
fn resources_are_projected_only_where_the_team_has_explored() {
    let mut universe = world();
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("tank");

    // One cell visible to RED only, one to GREEN only.
    universe.map_mut().resources.set(
        5,
        5,
        ResourceMapEntry::new(4, Some(ResourceKind::Raw), visibility_of(TeamId::RED.0)),
    );
    universe.map_mut().resources.set(
        6,
        6,
        ResourceMapEntry::new(2, Some(ResourceKind::Fuel), visibility_of(TeamId::GREEN.0)),
    );

    let state = universe.snapshot();
    let red = ViewMap::build(state, TeamId::RED, false);
    assert_eq!(red.resources.len(), 1);
    assert_eq!(red.resources[0].kind, ResourceKind::Raw);
    assert_eq!(red.resources[0].amount, 4);

    let full = ViewMap::build(state, TeamId::RED, true);
    assert_eq!(full.resources.len(), 2, "the dev mode sees both cells");
}

#[test]
fn the_economy_projection_carries_only_the_observers_team() {
    let mut universe = world();
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("tank");
    universe
        .team_units_mut(TeamId::RED)
        .expect("RED economy")
        .set_gold(321);
    universe
        .team_units_mut(TeamId::GREEN)
        .expect("GREEN economy")
        .set_gold(654);

    let state = universe.snapshot();

    assert_eq!(economy_view(state, TeamId::RED).gold, 321);
    assert_eq!(economy_view(state, TeamId::GREEN).gold, 654);
}

/// Cycle 5: the upgrade screen needs the team's own base/current attributes (packet 10
/// cannot be built without them), and the projection must expose only the observer's own
/// table — never another team's research.
#[test]
fn the_economy_projection_carries_the_observers_own_unit_values() {
    let mut universe = world();
    let tank = UnitType::Tank as usize;

    {
        let units = universe.team_units_mut(TeamId::RED).expect("RED economy");
        units.current_values[tank].attack = units.current_values[tank].attack.saturating_add(5);
    }

    let red = economy_view(universe.snapshot(), TeamId::RED);
    let green = economy_view(universe.snapshot(), TeamId::GREEN);
    let attack = crate::ATTRIB_ATTACK;

    assert_eq!(red.base_values.len(), crate::UNIT_COUNT);
    assert_eq!(red.current_values.len(), crate::UNIT_COUNT);
    assert_eq!(
        red.current_values[tank].get_attribute(attack),
        red.base_values[tank].get_attribute(attack) + 5
    );
    assert_ne!(
        green.current_values[tank].get_attribute(attack),
        red.current_values[tank].get_attribute(attack),
        "another team's table is not projected into the observer's economy"
    );
}

#[test]
fn the_projection_is_a_read_only_borrow() {
    // `unit_views` takes `StateRef`, a `Copy` borrow of the state: the projection
    // cannot write, and taking it does not advance the facade version.
    let mut universe = world();
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("tank");

    let before = universe.snapshot().snapshot_bytes();
    let _ = unit_views(universe.snapshot(), TeamId::RED, false);
    let _ = order_id_list(&universe);
    let after = universe.snapshot().snapshot_bytes();

    assert_eq!(before, after);
}

fn order_id_list(universe: &GameUniverse) -> Vec<UnitId> {
    universe.snapshot().unit_ids_in_order()
}
